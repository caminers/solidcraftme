//! Experimental, portable field storage contract. A validated field is not a qualified analysis.
use crate::{MAX_ARTIFACT, VERSION, digest, valid_digest};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Values are little-endian IEEE 754 binary64, record-major, without headers or padding.
/// The mesh and ordering artifacts define the exact entity and integration-point order.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldManifest {
    pub schema_version: u32,
    pub mesh_sha256: String,
    pub ordering_sha256: String,
    pub case_id: String,
    pub quantity: Quantity,
    pub location: Location,
    pub record_count: u64,
    pub chunks: Vec<FieldChunk>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    /// Part-frame x, y, z in metres.
    Displacement,
    /// Part-frame x, y, z in newtons; nonzero values are support reactions.
    Reaction,
    /// Part-frame xx, yy, zz, xy, yz, zx in pascals, tensor shear.
    Stress,
    /// Part-frame xx, yy, zz, xy, yz, zx, dimensionless engineering shear.
    Strain,
}
impl Quantity {
    fn components(&self) -> u64 {
        match self {
            Self::Displacement | Self::Reaction => 3,
            Self::Stress | Self::Strain => 6,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    Node,
    IntegrationPoint,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldChunk {
    pub start_record: u64,
    pub record_count: u64,
    pub sha256: String,
    pub bytes: u64,
}

impl FieldManifest {
    /// Checks shape and artifact identities, without asserting geometry or solver correctness.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != VERSION {
            return Err("FIELD_SCHEMA_UNSUPPORTED".into());
        }
        if !valid_digest(&self.mesh_sha256) || !valid_digest(&self.ordering_sha256) {
            return Err("FIELD_REFERENCE_INVALID".into());
        }
        if self.case_id.is_empty()
            || self.case_id.len() > 128
            || self.case_id.chars().any(char::is_control)
        {
            return Err("FIELD_CASE_INVALID".into());
        }
        match (&self.quantity, &self.location) {
            (Quantity::Displacement | Quantity::Reaction, Location::Node)
            | (Quantity::Stress | Quantity::Strain, Location::IntegrationPoint) => {}
            _ => return Err("FIELD_LOCATION_UNSUPPORTED".into()),
        }
        if self.record_count == 0 || self.chunks.is_empty() || self.chunks.len() > 100_000 {
            return Err("FIELD_SIZE_INVALID".into());
        }
        let mut next = 0_u64;
        for c in &self.chunks {
            let bytes = c
                .record_count
                .checked_mul(self.quantity.components())
                .and_then(|n| n.checked_mul(8))
                .ok_or("FIELD_SIZE_INVALID")?;
            if c.start_record != next
                || c.record_count == 0
                || bytes != c.bytes
                || bytes > MAX_ARTIFACT as u64
                || !valid_digest(&c.sha256)
            {
                return Err("FIELD_CHUNK_INVALID".into());
            }
            next = next
                .checked_add(c.record_count)
                .ok_or("FIELD_SIZE_INVALID")?;
        }
        if next != self.record_count {
            return Err("FIELD_COVERAGE_INVALID".into());
        }
        Ok(())
    }

    /// Verify exact chunk bytes, digest and finite values before consuming or publishing.
    pub fn verify_chunk(&self, index: usize, bytes: &[u8]) -> Result<(), String> {
        self.validate()?;
        let c = self.chunks.get(index).ok_or("FIELD_CHUNK_INVALID")?;
        if bytes.len() as u64 != c.bytes || digest(bytes) != c.sha256 {
            return Err("FIELD_CHUNK_CORRUPT".into());
        }
        for v in bytes.as_chunks::<8>().0 {
            if !f64::from_le_bytes(*v).is_finite() {
                return Err("FIELD_NONFINITE".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn bytes(v: &[f64]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    fn fixture() -> (FieldManifest, Vec<u8>, Vec<u8>) {
        let a = bytes(&[1., 2., 3., 4., 5., 6.]);
        let b = bytes(&[7., 8., 9.]);
        let m = FieldManifest {
            schema_version: 1,
            mesh_sha256: digest(b"mesh"),
            ordering_sha256: digest(b"ordering"),
            case_id: "case-1".into(),
            quantity: Quantity::Displacement,
            location: Location::Node,
            record_count: 3,
            chunks: vec![
                FieldChunk {
                    start_record: 0,
                    record_count: 2,
                    sha256: digest(&a),
                    bytes: a.len() as u64,
                },
                FieldChunk {
                    start_record: 2,
                    record_count: 1,
                    sha256: digest(&b),
                    bytes: b.len() as u64,
                },
            ],
        };
        (m, a, b)
    }
    #[test]
    fn verifies_chunks_and_rejects_corruption_gaps_and_nonfinite() {
        let (mut m, a, b) = fixture();
        assert!(m.verify_chunk(0, &a).is_ok());
        assert!(m.verify_chunk(1, &b).is_ok());
        assert!(m.verify_chunk(0, &b).is_err());
        m.chunks[1].start_record = 1;
        assert!(m.validate().is_err());
        m.chunks[1].start_record = 2;
        let bad = bytes(&[f64::NAN, 0., 0.]);
        m.chunks[1].sha256 = digest(&bad);
        assert_eq!(m.verify_chunk(1, &bad).unwrap_err(), "FIELD_NONFINITE");
    }
    #[test]
    fn refuses_wrong_location_and_incomplete_or_oversized_chunks() {
        let (mut m, _, _) = fixture();
        m.quantity = Quantity::Reaction;
        assert!(m.validate().is_ok());
        m.location = Location::IntegrationPoint;
        assert!(m.validate().is_err());
        m.location = Location::Node;
        m.record_count = 4;
        assert!(m.validate().is_err());
        m.record_count = 3;
        m.chunks[0].bytes = (MAX_ARTIFACT + 1) as u64;
        assert!(m.validate().is_err());
    }
}
