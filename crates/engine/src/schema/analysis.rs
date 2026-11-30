//! Typed contracts for versioned numerical analysis commands.
use schemars::JsonSchema;
use serde::Deserialize;
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub request_path: String,
    pub input_path: String,
    pub profile_path: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub run_id: Option<String>,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub expected_generation: u64,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Path {
    pub path: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub path: String,
    pub case_name: String,
    pub quantity: String,
    pub record_index: u64,
}
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Poll {
    pub ticket: String,
}
#[derive(JsonSchema)]
pub struct Ticket {
    pub ticket: String,
    pub pending: bool,
}
#[derive(JsonSchema)]
pub struct PollReply {
    pub ticket: String,
    pub pending: bool,
    pub superseded: Option<bool>,
    pub result: Option<serde_json::Value>,
}
