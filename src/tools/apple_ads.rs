//! Apple Ads campaign planning: read the country plan and bid guide, choose
//! the ad account, and create ONE paused campaign on the owner's explicit
//! approval (the app asks them to confirm again). There is no tool that
//! starts a campaign: the owner does that in Apple Ads.

use std::time::Duration;

use serde_json::{json, Map, Value};

use super::schema as s;
use super::{Annotations, Tool, READ_NET, SET};
use crate::error::BridgeError;
use crate::ipc::Bridge;

/// Longer than the engine's in-app confirmation window (~120 s).
const CREATE_CALL_TIMEOUT: Duration = Duration::from_secs(150);
/// Countries in the plan answer unless `limit` asks for another number.
pub const DEFAULT_LIMIT: usize = 25;
/// Most countries in one answer.
pub const MAX_LIMIT: usize = 100;

const CREATE: Annotations = Annotations {
    read_only: false,
    destructive: true,
    idempotent: false,
    open_world: true,
};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::custom(
            "get_ads_plan",
            "Apple Ads country plan",
            "Apple Ads planning for the owner's own App Store app. Countries are tiered 1 (strongest) to 5 from ASOMaster's market potential score and labelled with a plain reason: unavailable storefronts (suspended / approval_required / unsupported on Apple's public list), active_campaign, higher_cost / lower_cost (cost per install against the median of the app's other countries in the same currency, needs enough taps and installs), needs_review (taps and spend, no installs), keyword_demand (tracked keywords with demand where the app ranks outside the organic top 3; each keyword says whether demand is the ASOMaster estimate or real Apple Ads popularity) and the tier defaults strong_market / start_small / selective_test / low_priority / avoid. Also the connected ad accounts (roles, canCreate), the chosen accountId and currency, and the app's campaigns with spend, taps, installs, CPT and CPA over the window (days 7 / 30 / 90, ending two days ago), plus lastCreate (the newest campaign made from the app). Tiers and keyword demand work without a connection; results need Apple Ads connected (state not_connected otherwise). Reads Apple Ads; never writes.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("days", json!({"type": "integer", "enum": [7, 30, 90], "description": "Results window in days (default 30)."})),
                    ("accountId", s::id("Ad account to read (default: the app's saved choice, else the one with its campaigns).")),
                    ("country", s::country()),
                    ("limit", s::integer("Most countries returned, best first (default 25).", 1, MAX_LIMIT as i64)),
                ],
                &["projectId"],
            ),
            READ_NET,
        ),
        Tool::custom(
            "get_ads_bids",
            "Apple Ads bid guide",
            "Low / Standard / High bids per keyword in ONE country, in the ad account's billing currency. Source per keyword, first that applies: apple_suggestion (Apple's suggested bid from the keyword report of the app's campaigns there), own_history (the account's own 90-day cost per tap for the keyword, else the storefront's, from at least 15 taps), market_estimate (the account's other countries' cost per tap scaled by market size and wealth; a rough start, not Apple data). Keywords no source can price are in unpriced. Also groupBid (median Standard, the ad group's bid), the daily budget options (x5 / x10 / x20 of groupBid) and a suggestedName for a new campaign. Without keywords it prices the country's recommended keywords from get_ads_plan. Reads Apple Ads; never writes.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("country", s::country()),
                    ("keywords", s::array(s::text("Keyword phrase.", 1, 80), "Phrases to price (default: the country's recommended keywords).", 1, 200)),
                    ("accountId", s::id("Ad account (default as in get_ads_plan).")),
                ],
                &["projectId", "country"],
            ),
            READ_NET,
        ),
        Tool::custom(
            "select_ads_account",
            "Choose the Apple Ads account",
            "Remember which ad account (organisation) plans and creates campaigns for this app. Pick from get_ads_plan accounts. Changes nothing at Apple.",
            s::object(vec![("projectId", s::project_id()), ("accountId", s::id("Ad account id from get_ads_plan."))], &["projectId", "accountId"]),
            SET,
        ),
        Tool::custom(
            "create_ads_campaign",
            "Create a paused Apple Ads campaign",
            "LIVE: creates ONE Apple Ads campaign in the owner's ad account with ONE ad group and the given keywords (exact match by default, Search Match off), manual cost per tap at the given bid, one country, Search Results only. It is created PAUSED and is never started: the owner starts it in Apple Ads, and only then can it spend. Only call after the owner has seen the plan (get_ads_plan / get_ads_bids) and explicitly told you in this conversation to create this campaign with these keywords, bid and budget. The app shows the owner a confirmation listing the account, campaign, ad group, bid, budget and every keyword; nothing is created unless they confirm there (no answer within ~2 minutes = denied, code not_approved). bid and dailyBudget are decimal amounts in the account's currency; the budget must be at least the bid. Use get_ads_bids for defaults. Returns lastCreate (campaignId, adGroupId, keywordsAdded, keywordsRejected, error).",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("accountId", s::id("Ad account id from get_ads_plan.")),
                    ("country", s::country()),
                    ("name", s::text("Campaign name (unique in the account).", 1, 200)),
                    ("currency", s::text("The ad account's billing currency (3 letters).", 3, 3)),
                    ("bid", json!({"type": "number", "exclusiveMinimum": 0, "description": "Max cost per tap for the ad group and every keyword."})),
                    ("dailyBudget", json!({"type": "number", "exclusiveMinimum": 0, "description": "Daily budget, at least the bid."})),
                    ("matchType", s::enumeration(&["exact", "broad"], "Keyword match type (default exact).")),
                    ("searchMatch", s::boolean("Apple Search Match (default false; can't be combined with keywords).")),
                    ("keywords", s::array(s::text("Keyword phrase.", 1, 80), "Keywords to bid on (at least one unless searchMatch).", 0, 200)),
                    ("ownerApproved", json!({ "const": true, "description": "Must be true: the owner explicitly approved creating this campaign." })),
                    ("approval", s::text("Quote the owner's explicit go-ahead.", 3, 500)),
                ],
                &["projectId", "accountId", "country", "name", "currency", "bid", "dailyBudget", "ownerApproved", "approval"],
            ),
            CREATE,
        ),
    ]
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    let r = match name {
        "get_ads_plan" => plan(bridge, args).await,
        "get_ads_bids" => bids(bridge, args).await,
        "select_ads_account" => select(bridge, args).await,
        "create_ads_campaign" => create(bridge, args).await,
        _ => return None,
    };
    Some(r)
}

async fn view(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let mut p = Map::new();
    p.insert("projectId".into(), args["projectId"].clone());
    for k in ["days", "accountId"] {
        if args.get(k).is_some() {
            p.insert(k.into(), args[k].clone());
        }
    }
    bridge.call("get_apple_ads", Value::Object(p)).await
}

async fn plan(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    Ok(shape(view(bridge, args).await?, args))
}

async fn bids(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let mut p = json!({ "projectId": args["projectId"], "country": args["country"] });
    for k in ["keywords", "accountId"] {
        if args.get(k).is_some() {
            p[k] = args[k].clone();
        }
    }
    bridge.call("get_ads_bids", p).await
}

async fn select(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let action = json!({ "type": "ads.account.select", "projectId": args["projectId"], "accountId": args["accountId"] });
    bridge.dispatch(action).await?;
    plan(bridge, &json!({ "projectId": args["projectId"], "limit": 10 })).await
}

/// `ownerApproved` / `approval` are a speed bump, not the authorization: the
/// engine also needs the owner to confirm in the app (deny by default).
async fn create(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    if args["ownerApproved"] != json!(true) {
        return Err(BridgeError::Invalid(
            "creating a campaign needs the owner's explicit approval (ownerApproved: true)".into(),
        ));
    }
    let action = json!({
        "type": "ads.campaign.create",
        "projectId": args["projectId"],
        "approval": args["approval"],
        "draft": draft(args),
    });
    bridge
        .call_with_timeout("dispatch", json!({ "action": action }), CREATE_CALL_TIMEOUT)
        .await?;
    let v = view(bridge, &json!({ "projectId": args["projectId"] })).await?;
    Ok(json!({ "lastCreate": v["lastCreate"], "note": "Created paused. The owner starts it in Apple Ads." }))
}

/// The engine's draft for the tool arguments (exact match, Search Match off by default).
pub fn draft(args: &Value) -> Value {
    json!({
        "accountId": args["accountId"],
        "country": args["country"],
        "name": args["name"],
        "currency": args["currency"],
        "bid": args["bid"],
        "dailyBudget": args["dailyBudget"],
        "matchType": args.get("matchType").cloned().unwrap_or(json!("exact")),
        "searchMatch": args.get("searchMatch").cloned().unwrap_or(json!(false)),
        "keywords": args.get("keywords").cloned().unwrap_or(json!([])),
    })
}

/// A country worth an agent's attention: usable, with something to say.
fn notable(c: &Value) -> bool {
    c["availability"] == "available"
        && (c["tier"].as_u64().is_some_and(|t| t <= 3)
            || c["results"].is_object()
            || c["hasActiveCampaign"] == true
            || c["keywords"].as_array().is_some_and(|k| !k.is_empty()))
}

/// The view for an agent: one country in full, or the notable ones (best
/// first) with the rest counted.
pub fn shape(mut view: Value, args: &Value) -> Value {
    let country = args.get("country").and_then(Value::as_str).map(str::to_lowercase);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_LIMIT, |n| (n as usize).min(MAX_LIMIT));
    let Some(list) = view.get_mut("countries").and_then(Value::as_array_mut) else {
        return view;
    };
    let total = list.len();
    match country {
        Some(cc) => list.retain(|c| c["country"].as_str() == Some(cc.as_str())),
        None => {
            list.retain(notable);
            list.truncate(limit);
        }
    }
    let shown = list.len();
    if let Some(o) = view.as_object_mut() {
        o.insert("countriesTotal".into(), json!(total));
        o.insert("countriesOmitted".into(), json!(total.saturating_sub(shown)));
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_draft_defaults_to_exact_match_and_no_search_match() {
        let d = draft(&json!({"accountId": "1", "country": "de", "name": "n", "currency": "EUR", "bid": 0.5, "dailyBudget": 5, "keywords": ["a b"]}));
        assert_eq!(d["matchType"], "exact");
        assert_eq!(d["searchMatch"], false);
        assert_eq!(d["keywords"], json!(["a b"]));
    }

    #[test]
    fn the_plan_keeps_notable_countries_and_counts_the_rest() {
        let view = json!({"countries": [
            {"country": "us", "tier": 1, "availability": "available", "keywords": []},
            {"country": "ru", "tier": 3, "availability": "suspended", "keywords": []},
            {"country": "kh", "tier": 4, "availability": "available", "keywords": []},
            {"country": "id", "tier": 4, "availability": "available", "keywords": [{"phrase": "x"}]},
        ]});
        let s = shape(view.clone(), &json!({}));
        let ccs: Vec<&str> = s["countries"].as_array().unwrap().iter().map(|c| c["country"].as_str().unwrap()).collect();
        assert_eq!(ccs, ["us", "id"]);
        assert_eq!((s["countriesTotal"].as_u64(), s["countriesOmitted"].as_u64()), (Some(4), Some(2)));
        let one = shape(view, &json!({"country": "RU"}));
        assert_eq!(one["countries"].as_array().unwrap().len(), 1);
    }
}
