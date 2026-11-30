//! Shape checks for unauthenticated worker-path or sealed-ELF launch records.
use serde_json::Value;

/// Validates the data's form, not its origin, execution, or authenticity.
pub fn validate(value: &Value) -> Result<(), String> {
    let object = value.as_object().ok_or("WORKER_OBSERVATION_INVALID")?;
    if object.get("authenticated") != Some(&Value::Bool(false)) {
        return Err("WORKER_OBSERVATION_INVALID".into());
    }
    match object.get("status").and_then(Value::as_str) {
        Some("observed_prelaunch_path")
            if object.len() == 4
                && object
                    .get("bytes")
                    .and_then(Value::as_u64)
                    .is_some_and(|n| n <= 64 * 1024 * 1024)
                && object
                    .get("sha256")
                    .and_then(Value::as_str)
                    .is_some_and(crate::valid_digest) =>
        {
            Ok(())
        }
        Some("sealed_elf_snapshot")
            if object.len() == 6
                && image_fields(object)
                && object.get("execution_binding").and_then(Value::as_str)
                    == Some("linux_sealed_memfd")
                && object.get("launcher").is_some_and(|launcher| {
                    launcher.is_null()
                        || launcher
                            .as_object()
                            .is_some_and(|image| image.len() == 2 && image_fields(image))
                }) =>
        {
            Ok(())
        }
        Some("unavailable") if object.len() == 2 => Ok(()),
        _ => Err("WORKER_OBSERVATION_INVALID".into()),
    }
}

fn image_fields(object: &serde_json::Map<String, Value>) -> bool {
    object
        .get("bytes")
        .and_then(Value::as_u64)
        .is_some_and(|n| (64..=64 * 1024 * 1024).contains(&n))
        && object
            .get("sha256")
            .and_then(Value::as_str)
            .is_some_and(crate::valid_digest)
}

#[cfg(test)]
mod tests {
    use super::validate;
    use serde_json::json;
    #[test]
    fn rejects_false_claims_and_malformed_observations() {
        let good = json!({"status":"observed_prelaunch_path","sha256":"a".repeat(64),"bytes":42,"authenticated":false});
        assert!(validate(&good).is_ok());
        let sealed = json!({"status":"sealed_elf_snapshot","sha256":"a".repeat(64),"bytes":64,"authenticated":false,"execution_binding":"linux_sealed_memfd","launcher":null});
        assert!(validate(&sealed).is_ok());
        let mut chain = sealed.clone();
        chain["launcher"] = json!({"sha256":"b".repeat(64),"bytes":128});
        assert!(validate(&chain).is_ok());
        for (field, value) in [
            ("authenticated", json!(true)),
            ("bytes", json!(63)),
            ("execution_binding", json!("path")),
            (
                "launcher",
                json!({"sha256":"b".repeat(64),"bytes":128,"extra":true}),
            ),
        ] {
            let mut bad = sealed.clone();
            bad[field] = value;
            assert!(validate(&bad).is_err());
        }
        assert!(validate(&json!({"status":"unavailable","authenticated":false})).is_ok());
        for invalid in [
            json!(null),
            json!({"status":"unavailable","authenticated":true}),
            json!({"status":"unavailable","authenticated":false,"sha256":"a".repeat(64)}),
            json!({"status":"observed_prelaunch_path","sha256":"A".repeat(64),"bytes":42,"authenticated":false}),
            json!({"status":"observed_prelaunch_path","sha256":"a".repeat(64),"bytes":67108865,"authenticated":false}),
        ] {
            assert!(validate(&invalid).is_err());
        }
    }
}
