//! Untracked countries that already bring downloads (read-only).

use serde_json::{json, Value};

use super::schema as s;
use super::{Tool, READ};
use crate::error::BridgeError;
use crate::ipc::Bridge;

const NAME: &str = "get_missing_markets";

pub fn tools() -> Vec<Tool> {
    vec![Tool::custom(
        NAME,
        "Countries with downloads you don't track",
        "Countries that already bring one of the owner's own apps downloads but are not tracked, best first. REAL numbers from the connected console, never estimates, over the 90 days up to the newest day any of the app's reports holds; from / to are the days each report covers. downloads always comes from ONE report, named in downloads.source: app_store_sales (first-time downloads), app_store_analytics (re-downloads included), play_installs (Google Play installs report, user installs: call them installs) or play_store_performance (store listing acquisitions, used only without a current installs report; most have no country). purchases.source names their report: app_store_sales there means purchases, not downloads. purchases are net of refunds, subscriptions left out. basis says which count made the country qualify (minDownloads / minPurchases); never add the two up or call purchases downloads. old = true: that report ended more than 45 days ago; give its year, say the numbers are old and never that the country brings downloads now (no action is raised for it). downloads.unknown = downloads the store counted without naming a country, so a missing country may still have downloads. unsupported = would qualify, but there is no test market for it in this store; dismissed = turned down by the owner, do not propose again. state: ready; not_own_app; not_connected; needs_vendor (App Store vendor number missing or wrong); no_reports (App Store has no report for the saved vendor number: check it); needs_bucket (no Play Console reports bucket); needs_permission; sync_failed; not_read (reports not read yet); no_data (read, nothing reported). installsReport = how reading Google's installs report stands. searchesPerMarket = searches one more country adds to a full rank check. To add countries, call set_project_markets with ALL current markets plus the new ones; to turn one down, call set_action_status with its actionId and status dismissed, which also works when list_actions does not show it (at most 5 of these steps are open at a time). Only add countries the owner agreed to.",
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
