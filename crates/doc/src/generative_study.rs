//! Typed study persistence; external results and job state remain outside the design.
pub fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<gendesign_contracts::Study>, D::Error> {
    use serde::Deserialize;
    let study = Option::<gendesign_contracts::Study>::deserialize(d)?;
    if let Some(s) = &study {
        s.validate().map_err(serde::de::Error::custom)?;
    }
    Ok(study)
}
