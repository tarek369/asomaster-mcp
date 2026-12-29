//! What the last keyword suggestions looked at (read-only).

use serde_json::{json, Value};

use super::schema as s;
use super::{Tool, READ};
use crate::error::BridgeError;
use crate::ipc::Bridge;

const NAME: &str = "get_keyword_find";

pub fn tools() -> Vec<Tool> {
    vec![Tool::custom(
        NAME,
        "Last keyword suggestions",
        "Every phrase the last suggest_keywords run looked at, added ones first (leftOut null). source: store (the store suggests it while people type), rivals (at least two rival developers use it) or ai (the AI's own idea). fit: do the apps the store shows do this app's job (AI verdict: same / close / different). volume and difficulty are ESTIMATES (0-100) from the search in `country`. leftOut says why a phrase was not added: other_kind (searchers want another kind of app), brand (they want one app, see detail), low_demand, out_of_reach (almost no chance of the top 10 yet), same_words (repeats the phrase in detail), not_measured (the store did not answer) or list_full (good, but others scored higher). Add one anyway with add_keywords. null = never run.",
        s::object(vec![("projectId", s::project_id())], &["projectId"]),
        READ,
    )]
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    if name != NAME {
        return None;
    }
    Some(bridge.call(NAME, json!({ "projectId": args["projectId"] })).await)
}
