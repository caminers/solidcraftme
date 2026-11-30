//! Linux /proc observations are point-in-time diagnostics, not enforcement proof.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitPair {
    #[serde(deserialize_with = "nullable_limit")]
    pub soft: Option<u64>,
    #[serde(deserialize_with = "nullable_limit")]
    pub hard: Option<u64>,
}
fn nullable_limit<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Option::<u64>::deserialize(d)
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitObservation {
    pub status: String,
    pub sampled_at_ms: u64,
    pub cpu_seconds: LimitPair,
    pub file_bytes: LimitPair,
    pub virtual_bytes: LimitPair,
}
fn parse_line(data: &str, name: &str, unit: &str) -> Result<LimitPair, String> {
    let matches: Vec<_> = data
        .lines()
        .filter_map(|line| line.strip_prefix(name).filter(|tail| tail.starts_with(' ')))
        .collect();
    if matches.len() != 1 {
        return Err("LIMIT_OBSERVATION_FORMAT".into());
    }
    let fields: Vec<_> = matches[0].split_whitespace().collect();
    if fields.len() != 3 || fields[2] != unit {
        return Err("LIMIT_OBSERVATION_FORMAT".into());
    }
    let parse = |s: &str| {
        if s == "unlimited" {
            Ok(None)
        } else {
            s.parse::<u64>()
                .map(Some)
                .map_err(|_| "LIMIT_OBSERVATION_FORMAT".to_string())
        }
    };
    let pair = LimitPair {
        soft: parse(fields[0])?,
        hard: parse(fields[1])?,
    };
    if let Some(hard) = pair.hard
        && pair.soft.is_none_or(|soft| soft > hard)
    {
        return Err("LIMIT_OBSERVATION_FORMAT".into());
    }
    Ok(pair)
}
pub fn parse(data: &str, now: u64) -> Result<LimitObservation, String> {
    if data.len() > 65_536 {
        return Err("LIMIT_OBSERVATION_LIMIT".into());
    }
    Ok(LimitObservation {
        status: "requested_limits_observed_at_sample".into(),
        sampled_at_ms: now,
        cpu_seconds: parse_line(data, "Max cpu time", "seconds")?,
        file_bytes: parse_line(data, "Max file size", "bytes")?,
        virtual_bytes: parse_line(data, "Max address space", "bytes")?,
    })
}
impl LimitObservation {
    /// Report only if every supplied hard and soft cap is no greater than requested.
    pub fn meets(&self, cpu: Option<u64>, file: Option<u64>, memory: Option<u64>) -> bool {
        let check = |pair: &LimitPair, request: Option<u64>| {
            request.is_none_or(|r| {
                pair.soft.is_some_and(|v| v <= r) && pair.hard.is_some_and(|v| v <= r)
            })
        };
        let ordered =
            |pair: &LimitPair| pair.hard.is_none_or(|h| pair.soft.is_some_and(|s| s <= h));
        (cpu.is_some() || file.is_some() || memory.is_some())
            && ordered(&self.cpu_seconds)
            && ordered(&self.file_bytes)
            && ordered(&self.virtual_bytes)
            && check(&self.cpu_seconds, cpu)
            && check(&self.file_bytes, file)
            && check(&self.virtual_bytes, memory)
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    const DATA: &str = "Limit                     Soft Limit           Hard Limit           Units\nMax cpu time              20                   30                   seconds\nMax file size             100                  200                  bytes\nMax address space         unlimited            unlimited            bytes\n";
    #[test]
    fn parses_limits_and_requires_all_requested_caps() {
        let o = parse(DATA, 1).unwrap();
        assert!(o.meets(Some(30), Some(200), None));
        assert!(!o.meets(Some(29), None, None));
        assert!(!o.meets(None, None, Some(1024)));
        assert!(!o.meets(None, None, None));
        assert!(
            parse(
                &DATA.replace(
                    "30                   seconds",
                    "bad                  seconds"
                ),
                1
            )
            .is_err()
        );
        assert!(
            parse(
                &DATA.replace("20                   30", "40                   30"),
                1
            )
            .is_err()
        );
        assert!(parse(&(DATA.to_owned() + "Max cpu time 1 1 seconds\n"), 1).is_err());
    }
}
