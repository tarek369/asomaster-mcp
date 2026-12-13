//! Real console sales of the owner's own apps (read-only): App Store Connect
//! sales reports and Google Play sales / earnings exports, as the app stored
//! them. Amounts stay in their own currencies.

use serde_json::{json, Map, Value};

use super::schema as s;
use super::{Tool, READ};
use crate::error::BridgeError;
use crate::ipc::Bridge;

pub fn tools() -> Vec<Tool> {
    vec![Tool::custom(
        "get_sales",
        "Console sales",
        "REAL sales of one of the owner's own apps from the developer console (App Store Connect sales reports, Google Play sales and earnings reports), as cached by the app: never estimates. Units count paid downloads, in-app purchases and subscriptions (free downloads and redownloads apart, App Store only); they are not the Analytics download counts. Sales (gross*) is what buyers paid; Proceeds (proceeds*) is what the developer receives after the store's commission and taxes: App Store per day, Google Play per month only (months). Money is in micros (1000000 = 1.00) of `currency`; amounts in other currencies are never converted or summed: currencies lists each one's own totals, pass currency to read the breakdowns in another. Refunds are shown apart (refund* amounts are negative, refunds counts units). previousUnits / previousMoney cover the same number of days before from (absent when the reports don't cover them). updatedThrough is the last day the reports cover (Google Play posts days a few days late; recent days not posted yet are left out, never shown as zero). unlinkedRows counts App Store in-app rows that could not be tied to an app. state: ready, not_loaded (the app reads sales in the background about once a day and when the owner opens Sales in Growth › Analytics; stale says the cache is over 20 hours old), needs_vendor (App Store vendor number missing in Settings), needs_setup (Google Play reports bucket not connected), needs_permission (message names the exact role or permission), no_reports, disconnected or error. Monetized on the keyword board is not revenue; this is.",
        s::object(
            vec![
                ("projectId", s::project_id()),
                ("days", s::integer("Period in days up to updatedThrough (default 30).", 1, 365)),
                ("from", s::string("First day, YYYY-MM-DD (needs to).")),
                ("to", s::string("Last day, YYYY-MM-DD.")),
                ("country", s::country()),
                ("currency", s::text("ISO 4217 code amounts are shown in (default: the one with the most units).", 3, 3)),
            ],
            &["projectId"],
        ),
        READ,
    )]
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    if name != "get_sales" {
        return None;
    }
    Some(bridge.call("get_sales", call(args)).await)
}

/// The bridge call: `{ projectId, query }` with only the filters given.
pub fn call(args: &Value) -> Value {
    let mut query = Map::new();
    for k in ["days", "from", "to", "country", "currency"] {
        if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
            query.insert(k.into(), v.clone());
        }
    }
    json!({ "projectId": args["projectId"], "query": query })
}
