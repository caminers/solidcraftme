//! Strict optional saved reference; all numerical evidence stays in the service/bundle.
pub fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<gendesign_contracts::analysis_selection::AnalysisSelection>, D::Error> {
    use serde::Deserialize;
    let value = Option::<gendesign_contracts::analysis_selection::AnalysisSelection>::deserialize(d)?;
    if let Some(value) = &value {
        value.validate().map_err(serde::de::Error::custom)?;
    }
    Ok(value)
}
