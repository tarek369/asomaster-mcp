//! Action Center: the ranked to-do list (read) and the owner's choice on one
//! action. Rows are compact: empty fields dropped, evidence as "label: value".

use serde_json::{json, Map, Value};

use super::schema as s;
use super::{Tool, READ, SET};
use crate::error::BridgeError;
use crate::ipc::Bridge;

/// Rows returned by default ("more" counts the rest).
pub const DEFAULT_LIMIT: usize = 25;
/// Most rows one call returns.
pub const MAX_LIMIT: i64 = 100;

const STATUSES: &[&str] = &["open", "snoozed", "done", "dismissed", "resolved", "all"];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::custom(
            "list_actions",
            "Next actions: what to do now",
            "The Action Center: a ranked to-do list for the owner's own apps (projectId for one app, else every own app), built from local data only (no network, no AI). Each action has a stable id, the rule that raised it (uncovered_phrase: a high-opportunity phrase the listing does not use; push_top10: ranked 11-20 on most of the last 7 checked days; defend_top10: apps new in the top 20 now rank above a top-10 rank; prune_dead_phrase: a keyword-field word with no demand for 30 days; listing_text_error: a listing text check the store refuses, per language; listing_text_warning: advice, one per field and kind of check across all languages; drop_after_change: ranks fell after a change; unexplained_drop: a listing phrase fell clearly on the last 2 checks with no own change in the 14 days before; rival_overtook: a tracked rival that renamed its name or subtitle now ranks above you; hold_volatile: advice to wait before editing for a top-10 phrase whose results churn; weak_market: a market whose listing phrases rank far worse than the home market's; missing_market: advice, an untracked country that already brings real downloads or purchases, one per country (see get_missing_markets); audit_factor_low: advice, the first low part of the main market's audit (rankings, listing, competition) below 45, one per app; negative_review_theme: a phrase many recent 1-2 star reviews mention; unreplied_negative_reviews: recent 1-2 star reviews without a reply in a market (console connected); rating_decline: the store rating fell over the last 30 days, one per App Store market, one per Google Play app naming its falling countries; conversion_drop: downloads per page view fell clearly over the last 28 days of console analytics; no_update_90_days: the last known release is over 90 days old; audit_advice: advice from get_audit the owner turned down, only under dismissed), a plain title, why (with numbers), evidence, impact 0-100 with its band (critical >= 80, high >= 60, medium >= 35, low; advice-only rules stay at or below 50), the market / locale / phrase, go (where the fix is: keyword with keywordId + country for get_term_detail, studio, audit, reviews with reviews { stars, replied, market, search } as get_reviews filters, changes with eventId for get_change_impact, rankings, analytics, markets for set_project_markets) and status. Done actions say doneCheck: confirmed_fixed once the rule stops firing, still_firing otherwise (one still firing 14 days after done opens again), with metricAtDone vs metricNow. status filter: open (default), snoozed, done, dismissed, resolved (stopped firing by itself, shown 30 days) or all. Highest impact first.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("status", s::enumeration(STATUSES, "Which actions (default open).")),
                    ("limit", s::integer("Most rows (default 25).", 1, MAX_LIMIT)),
                ],
                &[],
            ),
            READ,
        ),
        Tool::action(
            "set_action_status",
            "Mark an action done, snoozed or dismissed",
            "Record the owner's choice on one action from list_actions (by id, or the actionId of a country in get_missing_markets) or on one piece of audit advice (id of a takeaway or step in get_audit, with projectId; dismissed and open only): done (the app re-checks it: confirmed fixed once the rule stops firing, open again if it still fires 14 days later), snoozed (hidden for snoozeDays, default 7, 1-365, then open again if it still fires), dismissed (never shown as open again) or open (undo any of these). resolved is set by the app when a rule stops firing and cannot be set here. Only do this when the owner asked or the fix is really done.",
            s::object(
                vec![
                    ("id", s::text("Action id from list_actions, actionId from get_missing_markets, or advice id from get_audit.", 1, 64)),
                    ("status", s::enumeration(&["open", "done", "snoozed", "dismissed"], "The new status.")),
                    ("snoozeDays", s::integer("Days to snooze (status snoozed; default 7).", 1, 365)),
                    ("projectId", s::text("The app: needed for advice from get_audit.", 1, 64)),
                ],
                &["id", "status"],
            ),
            SET,
            "actions.setStatus",
            &[],
            false,
        ),
    ]
}

/// One action as a compact row: nulls and empty lists dropped, evidence and metrics as text.
fn compact(item: &Value) -> Value {
    let mut out = Map::new();
    let Some(obj) = item.as_object() else {
        return item.clone();
    };
    for (k, v) in obj {
        match (k.as_str(), v) {
            (_, Value::Null) | ("firstSeen" | "lastSeen", _) => {}
            ("evidence", Value::Array(rows)) => {
                if !rows.is_empty() {
                    let lines: Vec<Value> = rows
                        .iter()
                        .map(|r| {
                            json!(format!(
                                "{}: {}",
                                r["label"].as_str().unwrap_or(""),
                                r["value"].as_str().unwrap_or("")
                            ))
                        })
                        .collect();
                    out.insert(k.clone(), Value::Array(lines));
                }
            }
            ("metricAtDone" | "metricNow", m) => {
                out.insert(
                    k.clone(),
                    json!(format!(
                        "{} {}",
                        m["label"].as_str().unwrap_or(""),
                        m["text"].as_str().unwrap_or("")
                    )),
                );
            }
            ("go", Value::Object(go)) => {
                let kept: Map<String, Value> = go
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                out.insert(k.clone(), Value::Object(kept));
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

/// Filters by status and keeps the first `limit` rows.
pub fn shape(mut view: Value, status: &str, limit: usize) -> Value {
    let items = view
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let matching: Vec<&Value> = items
        .iter()
        .filter(|it| status == "all" || it["status"] == status)
        .collect();
    let more = matching.len().saturating_sub(limit);
    view["items"] = Value::Array(matching.into_iter().take(limit).map(compact).collect());
    view["more"] = json!(more);
    view
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    if name != "list_actions" {
        return None;
    }
    let mut params = Map::new();
    if let Some(pid) = args.get("projectId").filter(|v| !v.is_null()) {
        params.insert("projectId".into(), pid.clone());
    }
    let status = args
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("open")
        .to_string();
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_LIMIT, |n| n as usize);
    Some(
        bridge
            .call("get_actions", Value::Object(params))
            .await
            .map(|v| shape(v, &status, limit)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, status: &str) -> Value {
        json!({"id": id, "projectId": "4", "appName": "Tidepool", "store": "apple", "rule": "push_top10",
               "title": "Push 'rain sounds' into the top 10 in United States", "why": "It ranked 11 to 20.",
               "evidence": [{"label": "Rank now", "value": "#14"}], "impact": 64, "band": "high",
               "country": "us", "locale": null, "phrase": "rain sounds",
               "go": {"kind": "keyword", "keywordId": "7", "country": "us", "eventId": null},
               "status": status, "snoozedUntil": null, "doneAt": null, "doneCheck": null,
               "metricAtDone": null, "metricNow": {"label": "Rank", "text": "#14", "value": 14.0},
               "firing": true, "firstSeen": "2026-12-01", "lastSeen": "2026-12-07"})
    }

    #[test]
    fn rows_are_compact_and_filtered_by_status() {
        let view = json!({"projectId": null, "today": "2026-12-07", "counts": {"open": 2, "done": 1},
                          "items": [item("a", "open"), item("b", "open"), item("c", "done")]});
        let out = shape(view.clone(), "open", 1);
        assert_eq!(out["items"].as_array().unwrap().len(), 1);
        assert_eq!(out["more"], 1);
        let row = &out["items"][0];
        assert_eq!(row["evidence"], json!(["Rank now: #14"]));
        assert_eq!(row["metricNow"], "Rank #14");
        assert_eq!(
            row["go"],
            json!({"kind": "keyword", "keywordId": "7", "country": "us"})
        );
        assert!(row.get("locale").is_none() && row.get("firstSeen").is_none());
        assert_eq!(shape(view.clone(), "done", 25)["items"][0]["id"], "c");
        assert_eq!(shape(view, "all", 25)["items"].as_array().unwrap().len(), 3);
    }
}
