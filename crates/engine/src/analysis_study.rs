//! Native asynchronous numerical run state. Saved references live in the document.
use gendesign_contracts::analysis_selection::AnalysisSelection;
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone)]
pub struct Pending {
    pub serial: u64,
    pub project: String,
    pub study: String,
    pub operation: &'static str,
    pub expected: Option<AnalysisSelection>,
    pub context: Value,
}
#[derive(Default)]
pub struct Runtime {
    pub serial: u64,
    pub pending: BTreeMap<String, Pending>,
    pub status: Option<Value>,
    pub inspection: Option<Value>,
    pub outcomes: std::collections::VecDeque<Value>,
}
