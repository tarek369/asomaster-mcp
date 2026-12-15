//! Keyword tags and bookmarks in the board and keyword detail summaries:
//! tag names only (colours are for the app's UI), `bookmarked` only when set.

use serde_json::{json, Value};

use super::arr;

pub const MARKS_LEGEND: &str = "tags = the owner's tag names on the keyword (appTags lists the app's tags with keyword counts); bookmarked = the owner starred it. Change both with edit_keyword (addTags / removeTags / bookmarked).";

/// Copy a row's (or keyword detail's) tags and bookmark into `out`.
pub fn add_marks(src: &Value, out: &mut Value) {
    let names: Vec<Value> = arr(&src["tags"])
        .iter()
        .filter_map(|t| t["name"].as_str().map(|n| json!(n)))
        .collect();
    if !names.is_empty() {
        out["tags"] = Value::Array(names);
    }
    if src["bookmarked"] == json!(true) {
        out["bookmarked"] = json!(true);
    }
}

/// The app's tags (`Board.tags`) as `{ name, keywords }`; `None` when it has none.
pub fn app_tags(board: &Value) -> Option<Value> {
    let tags: Vec<Value> = arr(&board["tags"])
        .iter()
        .map(|t| json!({ "name": t["name"], "keywords": t["keywords"] }))
        .collect();
    (!tags.is_empty()).then_some(Value::Array(tags))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_a_set_bookmark_pass_through() {
        let src = json!({"tags": [{"id": "1", "name": "brand", "color": "rose"}], "bookmarked": true});
        let mut out = json!({});
        add_marks(&src, &mut out);
        assert_eq!(out, json!({"tags": ["brand"], "bookmarked": true}));
    }

    #[test]
    fn nothing_is_added_without_tags_or_bookmark() {
        let mut out = json!({});
        add_marks(&json!({"tags": [], "bookmarked": false}), &mut out);
        add_marks(&json!({}), &mut out);
        assert_eq!(out, json!({}));
        assert!(app_tags(&json!({"tags": []})).is_none());
    }

    #[test]
    fn app_tags_carry_names_and_counts_without_colours() {
        let b = json!({"tags": [{"id": "1", "name": "core", "color": "teal", "keywords": 3}]});
        assert_eq!(app_tags(&b), Some(json!([{"name": "core", "keywords": 3}])));
    }
}
