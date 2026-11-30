//! App Store custom product pages: list and read them, save drafts, preview
//! and upload (with the owner's approval and the app's own confirmation) and
//! delete. Uploading never submits a page for review.

use std::time::Duration;

use serde_json::{json, Map, Value};

use super::schema as s;
use super::{queued, Annotations, Tool, READ, READ_NET, SET};
use crate::error::BridgeError;
use crate::ipc::Bridge;

/// Longer than the engine's in-app confirmation window (~120 s).
const CONFIRM_CALL_TIMEOUT: Duration = Duration::from_secs(150);
/// Eligible keywords returned per language.
const MAX_ELIGIBLE: usize = 200;
/// Matching searches returned for one page language.
const MAX_SEARCHES: usize = 40;

const LIVE_CHANGE: Annotations = Annotations { read_only: false, destructive: true, idempotent: false, open_world: true };

fn with_any_of(mut schema: Value, any_of: Value) -> Value {
    schema["anyOf"] = any_of;
    schema
}

fn promo_schema() -> Value {
    s::array(
        s::object(
            vec![
                ("locale", s::locale("Language, e.g. en-US.")),
                ("text", json!({ "type": "string", "description": "Promotional text, at most 170 characters; empty clears it.", "maxLength": 170 })),
            ],
            &["locale", "text"],
        ),
        "Promotional text per language. Only the languages listed change.",
        0,
        60,
    )
}

fn keywords_schema() -> Value {
    s::array(
        s::object(
            vec![
                ("locale", s::locale("Language, e.g. en-US.")),
                ("keywords", s::array(s::text("A keyword.", 1, 100), "The keywords of this language (replaces its list).", 0, 100)),
            ],
            &["locale", "keywords"],
        ),
        "Search keywords per language. Only keywords in the live keyword field of that language are assigned; one keyword sits on one page per language (saving moves it). Only the languages listed change.",
        0,
        60,
    )
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::custom(
            "get_product_pages",
            "List custom product pages",
            "App Store custom product pages of an own app: the owner's local drafts (name, deep link, promotional text and keywords per language, chosen screenshot slots) next to App Store Connect's copy (state, link, languages), how many changes an upload would send, the keywords Apple accepts per language (the keyword field of the version on sale) and the last preview or upload. Reads App Store Connect (cached 10 min; refresh re-reads). Never writes. Google Play has no custom product pages.",
            s::object(vec![("projectId", s::project_id()), ("refresh", s::boolean("Re-read App Store Connect now (default false)."))], &["projectId"]),
            READ_NET,
        ),
        Tool::custom(
            "get_product_page",
            "Read one custom product page",
            "One custom product page draft with App Store Connect's copy and, for one language, the tracked searches of that storefront that contain the page's keywords (phrase, rank, volume), which show what a keyword assignment can win. Local data after the read of get_product_pages.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("pageId", s::id("Page id from get_product_pages.")),
                    ("locale", s::locale("Language for the matching searches (default: the app's primary language).")),
                ],
                &["projectId", "pageId"],
            ),
            READ,
        ),
        Tool::custom(
            "save_product_page",
            "Save a custom product page draft",
            "Create (no pageId) or change a custom product page draft. Only the fields you pass change. Nothing is sent to App Store Connect; use publish_product_pages for that. Names are at most 64 characters and unique, promotional text at most 170, the deep link looks like https://... or yourapp://..., an app has at most 70 pages. screenshotSlots are positions (0-based) of the app's rendered screenshot design shown on the page, in order (render them first with screenshots_render).",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("pageId", s::id("Change this page; omit to create a new one.")),
                    ("name", s::text("Page name (required for a new page).", 1, 64)),
                    ("deepLink", json!({ "type": ["string", "null"], "description": "Deep link opened from this page; null clears it.", "maxLength": 500 })),
                    ("promo", promo_schema()),
                    ("keywords", keywords_schema()),
                    ("screenshotSlots", s::array(s::integer("Slot of the screenshot design.", 0, 9), "Screenshots this page shows, in order (empty: leave the page's screenshots alone).", 0, 10)),
                ],
                &["projectId"],
            ),
            SET,
        ),
        Tool::custom(
            "publish_product_pages",
            "Preview or upload product pages",
            "dryRun: true previews what would be sent (no approval needed, nothing changes in the store). Otherwise LIVE: creates or updates the pages in App Store Connect (name, deep link, promotional text, keywords, screenshots); real customers see them once the owner adds them for review there. This never submits for review. Only call after the owner has seen the preview (get_product_pages lastRun) and explicitly told you to upload in this conversation. The app shows the owner a confirmation dialog; nothing is written unless they confirm there (no answer within ~5 minutes = denied, code not_approved). Background job; follow with wait_for_jobs, then get_product_pages for the report.",
            with_any_of(
                s::object(
                    vec![
                        ("projectId", s::project_id()),
                        ("pageIds", s::array(s::id("Page id."), "Only these pages (default: every page with changes).", 1, 70)),
                        ("dryRun", s::boolean("Preview only (default false).")),
                        ("ownerApproved", json!({ "const": true, "description": "Must be true for an upload: the owner explicitly approved it." })),
                        ("approval", s::text("Quote the owner's explicit go-ahead (needed for an upload).", 3, 500)),
                    ],
                    &["projectId"],
                ),
                // A preview, or an upload with the owner's approval.
                json!([{ "required": ["dryRun"] }, { "required": ["ownerApproved", "approval"] }]),
            ),
            LIVE_CHANGE,
        ),
        Tool::custom(
            "delete_product_page",
            "Delete a custom product page",
            "DESTRUCTIVE: deletes a draft and, when the page exists in App Store Connect, deletes it there too (its link stops working). Only call after the owner explicitly asked for this page to be deleted in this conversation. The app asks the owner to confirm; no answer = denied.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("pageId", s::id("Page id from get_product_pages.")),
                    ("ownerApproved", json!({ "const": true, "description": "Must be true: the owner explicitly asked to delete this page." })),
                    ("approval", s::text("Quote the owner's explicit request.", 3, 500)),
                ],
                &["projectId", "pageId", "ownerApproved", "approval"],
            ),
            LIVE_CHANGE,
        ),
    ]
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    let r = match name {
        "get_product_pages" => get_all(bridge, args).await,
        "get_product_page" => get_one(bridge, args).await,
        "save_product_page" => save(bridge, args).await,
        "publish_product_pages" => publish(bridge, args).await,
        "delete_product_page" => delete(bridge, args).await,
        _ => return None,
    };
    Some(r)
}

async fn view(bridge: &Bridge, args: &Value, refresh: bool) -> Result<Value, BridgeError> {
    bridge.call("get_product_pages", json!({ "projectId": args["projectId"], "refresh": refresh })).await
}

async fn get_all(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let refresh = args.get("refresh").and_then(Value::as_bool).unwrap_or(false);
    Ok(summarize(&view(bridge, args, refresh).await?))
}

fn page_of<'a>(view: &'a Value, id: &str) -> Option<&'a Value> {
    view["pages"].as_array()?.iter().find(|r| r["page"]["id"] == id)
}

async fn get_one(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let v = view(bridge, args, false).await?;
    let id = args["pageId"].as_str().unwrap_or_default();
    let row = page_of(&v, id).ok_or_else(|| BridgeError::Invalid(format!("no product page {id}; list them with get_product_pages")))?;
    let locale = args.get("locale").and_then(Value::as_str).or_else(|| v["primaryLocale"].as_str()).unwrap_or("en-US").to_string();
    let keywords = row["page"]["keywords"][&locale].clone();
    let searches = if keywords.as_array().is_some_and(|k| !k.is_empty()) {
        bridge
            .call("get_product_page_searches", json!({ "projectId": args["projectId"], "locale": locale, "keywords": keywords }))
            .await?
    } else {
        json!({ "market": null, "searches": [] })
    };
    let all = searches["searches"].as_array().cloned().unwrap_or_default();
    Ok(json!({
        "page": row_summary(row),
        "locale": locale,
        "market": searches["market"],
        "matchingSearches": all.iter().take(MAX_SEARCHES).collect::<Vec<_>>(),
        "matchingSearchesOmitted": all.len().saturating_sub(MAX_SEARCHES),
    }))
}

/// Lays `[{locale, <field>}]` entries over the page's `{locale: value}` map.
fn merge_locales(input: &mut Map<String, Value>, key: &str, entries: Option<&Value>, field: &str) {
    let Some(list) = entries.and_then(Value::as_array) else { return };
    let mut map = input.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    for e in list {
        if let Some(locale) = e["locale"].as_str() {
            map.insert(locale.to_string(), e[field].clone());
        }
    }
    input.insert(key.to_string(), Value::Object(map));
}

/// The `productPages.save` input: the page's current fields with the
/// arguments laid over them.
pub fn input_from(args: &Value, current: Option<&Value>) -> Value {
    let mut input = Map::new();
    if let Some(c) = current {
        for k in ["id", "name", "deepLink", "promo", "keywords", "screenshotSlots"] {
            if !c[k].is_null() {
                input.insert(k.into(), c[k].clone());
            }
        }
    }
    for (from, to) in [("pageId", "id"), ("name", "name"), ("screenshotSlots", "screenshotSlots")] {
        if let Some(v) = args.get(from) {
            input.insert(to.into(), v.clone());
        }
    }
    merge_locales(&mut input, "promo", args.get("promo"), "text");
    merge_locales(&mut input, "keywords", args.get("keywords"), "keywords");
    match args.get("deepLink") {
        Some(Value::Null) => {
            input.remove("deepLink");
        }
        Some(v) => {
            input.insert("deepLink".into(), v.clone());
        }
        None => {}
    }
    Value::Object(input)
}

async fn save(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let before = view(bridge, args, false).await?;
    let current = match args.get("pageId").and_then(Value::as_str) {
        Some(id) => Some(page_of(&before, id).ok_or_else(|| BridgeError::Invalid(format!("no product page {id}")))?["page"].clone()),
        None => None,
    };
    let input = input_from(args, current.as_ref());
    if input.get("name").is_none() {
        return Err(BridgeError::Invalid("a new product page needs a name".into()));
    }
    bridge.dispatch(json!({ "type": "productPages.save", "projectId": args["projectId"], "page": input })).await?;
    let after = view(bridge, args, false).await?;
    let name = input["name"].as_str().unwrap_or_default().to_lowercase();
    let id = input["id"].as_str().map(str::to_string);
    let saved = after["pages"].as_array().into_iter().flatten().find(|r| match &id {
        Some(i) => r["page"]["id"] == i.as_str(),
        None => r["page"]["name"].as_str().is_some_and(|n| n.to_lowercase() == name),
    });
    Ok(json!({ "ok": true, "page": saved.map(row_summary), "note": "Saved locally; nothing was sent to App Store Connect." }))
}

/// `ownerApproved` / `approval` are a speed bump, not the authorization: the
/// engine also needs the owner to confirm in the app (deny by default).
async fn publish(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
    if !dry_run && (args["ownerApproved"] != json!(true) || args.get("approval").is_none()) {
        return Err(BridgeError::Invalid("uploading product pages needs the owner's explicit approval (ownerApproved: true and a quoted approval); use dryRun to preview".into()));
    }
    let mut action = json!({ "type": "productPages.publish", "projectId": args["projectId"], "dryRun": dry_run });
    for k in ["pageIds", "approval"] {
        if let Some(v) = args.get(k) {
            action[k] = v.clone();
        }
    }
    bridge.call_with_timeout("dispatch", json!({ "action": action }), CONFIRM_CALL_TIMEOUT).await?;
    queued(bridge, "productPages.publish", args.get("projectId").and_then(Value::as_str)).await
}

async fn delete(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    if args["ownerApproved"] != json!(true) {
        return Err(BridgeError::Invalid("deleting a product page needs the owner's explicit request (ownerApproved: true)".into()));
    }
    let action = json!({ "type": "productPages.delete", "projectId": args["projectId"], "pageId": args["pageId"], "approval": args["approval"] });
    bridge.call_with_timeout("dispatch", json!({ "action": action }), CONFIRM_CALL_TIMEOUT).await?;
    Ok(json!({ "ok": true, "deleted": args["pageId"] }))
}

fn row_summary(row: &Value) -> Value {
    let p = &row["page"];
    let r = &row["remote"];
    json!({
        "id": p["id"], "name": p["name"], "onAppStoreConnect": p["ascId"].is_string(),
        "deepLink": p["deepLink"], "promo": p["promo"], "keywords": p["keywords"], "screenshotSlots": p["screenshotSlots"],
        "changes": row["changes"],
        "remote": if r.is_null() { Value::Null } else {
            json!({ "state": r["state"], "live": r["live"], "inReview": r["inReview"], "url": r["url"],
                "languages": r["locales"].as_array().into_iter().flatten().map(|l| l["locale"].clone()).collect::<Vec<_>>() })
        },
    })
}

/// Compact view for agents: pages, eligible keywords (capped) and the last run.
pub fn summarize(view: &Value) -> Value {
    let eligible: Map<String, Value> = view["eligible"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(locale, list)| {
            let all = list.as_array().cloned().unwrap_or_default();
            (locale.clone(), json!({ "keywords": all.iter().take(MAX_ELIGIBLE).collect::<Vec<_>>(), "omitted": all.len().saturating_sub(MAX_ELIGIBLE) }))
        })
        .collect();
    json!({
        "status": view["status"], "message": view["message"], "primaryLocale": view["primaryLocale"],
        "hasLiveVersion": view["hasLiveVersion"], "limit": view["limit"], "readAt": view["readAt"],
        "pages": view["pages"].as_array().into_iter().flatten().map(row_summary).collect::<Vec<_>>(),
        "eligibleKeywords": eligible, "lastRun": view["lastRun"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_arguments_lay_over_the_current_page() {
        let current = json!({"id": "pp_1", "name": "Old", "deepLink": "a://b", "promo": {"en-US": "x"}, "keywords": {}, "screenshotSlots": [0]});
        let i = input_from(&json!({"projectId": "1", "pageId": "pp_1", "name": "New", "deepLink": null, "promo": [{"locale": "de-DE", "text": "Hallo"}]}), Some(&current));
        assert_eq!(i["name"], "New");
        assert_eq!(i["id"], "pp_1");
        assert!(i.get("deepLink").is_none(), "null clears the deep link");
        assert_eq!(i["promo"], json!({"en-US": "x", "de-DE": "Hallo"}), "listed languages are merged into the page's");
        assert!(i.get("projectId").is_none());
        let fresh = input_from(&json!({"projectId": "1", "name": "A", "keywords": [{"locale": "en-US", "keywords": ["k"]}]}), None);
        assert_eq!(fresh, json!({"name": "A", "keywords": {"en-US": ["k"]}}));
    }

    #[test]
    fn the_summary_caps_eligible_keywords_and_keeps_the_page_state() {
        let many: Vec<Value> = (0..250).map(|i| json!(format!("k{i}"))).collect();
        let v = json!({"status": "ok", "eligible": {"en-US": many}, "pages": [{"page": {"id": "pp_1", "name": "A", "ascId": "9"},
            "remote": {"state": "APPROVED", "live": true, "inReview": false, "locales": [{"locale": "en-US"}]}, "changes": 2}]});
        let s = summarize(&v);
        assert_eq!(s["eligibleKeywords"]["en-US"]["omitted"], 50);
        assert_eq!(s["pages"][0]["remote"]["languages"], json!(["en-US"]));
        assert_eq!(s["pages"][0]["onAppStoreConnect"], true);
        assert_eq!(s["pages"][0]["changes"], 2);
    }
}
