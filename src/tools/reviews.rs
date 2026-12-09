//! Store reviews of the owner's apps: read the inbox, sync it and draft a
//! reply with the AI. Rivals' public reviews: read them and see what their
//! users complain about and praise, and the same for any saved apps
//! (review insights). Sending or deleting a reply is deliberately not a tool:
//! the owner sends each reply in the app after confirming the exact text.

use serde_json::{json, Map, Value};

use super::schema as s;
use super::{Tool, DESTRUCTIVE, READ, SET, WORK};
use crate::error::BridgeError;
use crate::ipc::Bridge;

/// Reviews returned when the agent sets no limit (the inbox can be large).
pub const DEFAULT_LIMIT: u64 = 50;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::custom(
            "get_reviews",
            "Store reviews inbox",
            "Customer reviews of one of the owner's apps, read from App Store Connect / Google Play Console by sync_reviews and kept locally (Google Play only shares about the last 7 days, so history builds up with each sync). Returns the summary for the period (count, average stars, unreplied, reviews per star, frequent phrases in 1-2 star vs 4-5 star reviews), markets (App Store countries or Play reviewer languages), keyword ideas (frequent review phrases no tracked keyword covers; add winners with add_keywords section idea), and the reviews matching the filters: stars, title, text, market, app version, current reply and the owner's draft. state says whether reviews were synced (not_loaded, ready, error with message, disconnected). Replies are sent only by the owner in the app.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("days", s::integer("Period in days (written in the last N days); 0 = all (default 90).", 0, 3650)),
                    ("stars", s::array(s::integer("Star rating.", 1, 5), "Only these star ratings.", 1, 5)),
                    ("market", s::text("Country code (App Store) or reviewer language (Google Play).", 1, 32)),
                    ("replied", s::enumeration(&["all", "replied", "unreplied"], "Filter by reply (default all).")),
                    ("search", s::text("Words that must appear in the title or text.", 1, 200)),
                    ("limit", s::integer("Most reviews returned (default 50).", 1, 1000)),
                ],
                &["projectId"],
            ),
            READ,
        ),
        Tool::action(
            "sync_reviews",
            "Sync store reviews",
            "Queue a background read of new customer reviews (and their current replies) from the developer console of one of the owner's apps. The app also does this by itself once a day. Then wait_for_jobs and get_reviews.",
            s::object(vec![("projectId", s::project_id())], &["projectId"]),
            WORK,
            "reviews.sync",
            &[],
            true,
        ),
        Tool::action(
            "draft_review_reply",
            "Draft a review reply",
            "Queue an AI draft of the public reply to one review (reviewId from get_reviews): in the reviewer's language, within the store's limit (App Store 5,970 characters, Google Play 350), polite and specific, no refunds promised, no personal data, no links except the owner's support link. The draft is saved on the review for the owner to edit; nothing is posted. Only the owner can send a reply, in the app. Then wait_for_jobs and get_reviews.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("reviewId", s::text("Review id from get_reviews.", 1, 256)),
                    ("directions", s::directions()),
                    ("ai", s::ai_provider()),
                ],
                &["projectId", "reviewId"],
            ),
            WORK,
            "reviews.draft",
            &[],
            true,
        ),
        Tool::custom(
            "get_rival_complaints",
            "Rivals' review complaints",
            "What the users of an app's rivals complain about (1-3 star reviews) and praise (4-5 stars) in one market, from public store reviews read by read_rival_reviews (no console needed). Rivals are the apps that rank most with the owner's app in its main market plus the audit's hand-added competitors. Each theme is a phrase many rival reviews share: count and share of the band, count per rival (appId), up to three quoted reviews, and for complaints ownCount and status (opportunity: few or none of the owner's own 1-3 star reviews mention it; shared: they do too). apps says how many reviews were read per app and since when: App Store reads at most the 500 newest per country, so a big rival may cover only days. Google Play reviews are per reviewer language. Counts come from stored reviews; quote them, never invent numbers.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("country", s::text("Country code (default the app's main market).", 2, 2)),
                    ("appId", s::string("One rival's store app id (from apps): themes from its reviews only.")),
                ],
                &["projectId"],
            ),
            READ,
        ),
        Tool::action(
            "read_rival_reviews",
            "Read rivals' reviews",
            "Queue a background read of the newest public reviews of the owner's app and its rivals in one market (default the main market); each app's read stops at reviews already stored. The app refreshes the main market weekly once read. Then wait_for_jobs and get_rival_complaints.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("country", s::text("Country code (default the app's main market).", 2, 2)),
                ],
                &["projectId"],
            ),
            WORK,
            "rival_reviews.fetch",
            &[],
            true,
        ),
        Tool::action(
            "save_review_app",
            "Save an app for review insights",
            "Save any app of a store (appId from search_store: App Store numeric id, Google Play package name) on the review insights page, to read and group its public reviews with read_review_apps and get_review_insights. At most 50 per store; saving again refreshes its name and icon.",
            s::object(
                vec![
                    ("store", s::store()),
                    ("appId", s::text("Store app id from search_store.", 1, 256)),
                    ("name", s::text("App name as search_store shows it.", 1, 256)),
                    ("developer", s::text("Developer name.", 1, 256)),
                    ("iconUrl", s::text("Icon URL (https).", 1, 1024)),
                ],
                &["store", "appId", "name"],
            ),
            SET,
            "review_apps.add",
            &[],
            false,
        ),
        Tool::action(
            "remove_review_app",
            "Remove a saved review app",
            "Remove an app from the review insights page. Its stored reviews stay (other features may use them).",
            s::object(vec![("store", s::store()), ("appId", s::text("Store app id.", 1, 256))], &["store", "appId"]),
            DESTRUCTIVE,
            "review_apps.remove",
            &[],
            false,
        ),
        Tool::action(
            "read_review_apps",
            "Read saved apps' reviews",
            "Queue a background read of the newest public reviews of saved apps (default all, at most 10) in one market, and of one of the owner's released apps in the same store to hold them against (againstProjectId). No console needed; each app's read stops at reviews already stored. Then wait_for_jobs and get_review_insights.",
            s::object(
                vec![
                    ("store", s::store()),
                    ("country", s::country()),
                    ("appIds", s::array(s::text("Saved app id.", 1, 256), "Saved apps to read (default all).", 1, 10)),
                    ("againstProjectId", s::project_id()),
                ],
                &["store", "country"],
            ),
            WORK,
            "review_apps.fetch",
            &[],
            true,
        ),
        Tool::custom(
            "get_review_insights",
            "Review insights of any apps",
            "What users of any saved apps complain about (1-3 star reviews) and praise (4-5 stars) in one market, from public store reviews read by read_review_apps. saved lists every saved app; appIds the ones grouped (default all, at most 10). With againstProjectId (one of the owner's released apps, same store) each complaint gets ownCount and status (opportunity: few or none of the owner's own 1-3 star reviews mention it; shared: they do too). Themes have count, share of the band (reviews of 20+ characters), count per app and up to three quotes; apps says how many reviews were read per app and since when. Counts come from stored reviews; quote them, never invent numbers.",
            s::object(
                vec![
                    ("store", s::store()),
                    ("country", s::country()),
                    ("appIds", s::array(s::text("Saved app id.", 1, 256), "Saved apps to group (default all).", 1, 10)),
                    ("againstProjectId", s::project_id()),
                ],
                &["store"],
            ),
            READ,
        ),
        Tool::custom(
            "get_public_reviews",
            "Public reviews of apps",
            "The stored public reviews (read by read_rival_reviews or read_review_apps) of one or more apps in one market, newest first: app id, stars, title, text, app version, date. Filter by stars, by a theme phrase from get_rival_complaints / get_review_insights (returns exactly the reviews that theme counted when the same stars are given, e.g. [1,2,3] for complaints) or by words. total counts every match; page with offset and limit (default 50, at most 200). Local data only, no store calls.",
            s::object(
                vec![
                    ("store", s::store()),
                    ("country", s::country()),
                    ("appIds", s::array(s::text("App id (App Store numeric id or Google Play package name).", 1, 256), "Apps whose reviews to list.", 1, 30)),
                    ("stars", s::array(s::integer("Star rating.", 1, 5), "Only these star ratings.", 1, 5)),
                    ("phrase", s::text("A theme phrase: only reviews that mention it.", 1, 200)),
                    ("search", s::text("Words that must appear in the title or text.", 1, 200)),
                    ("offset", s::integer("Reviews to skip (paging).", 0, 100_000)),
                    ("limit", s::integer("Reviews returned (default 50).", 1, 200)),
                ],
                &["store", "country", "appIds"],
            ),
            READ,
        ),
    ]
}

/// `get_public_reviews` arguments → the app's `{store, country, appIds, query}`.
fn public_query(args: &Value) -> Value {
    let mut q = Map::new();
    for key in ["stars", "phrase", "search", "offset", "limit"] {
        if let Some(v) = args.get(key) {
            q.insert(key.into(), v.clone());
        }
    }
    json!({ "store": args["store"], "country": args["country"], "appIds": args["appIds"], "query": Value::Object(q) })
}

/// `get_reviews` arguments → the app's `{projectId, query}`.
fn query(args: &Value) -> Value {
    let mut q = Map::new();
    q.insert(
        "days".into(),
        args.get("days").cloned().unwrap_or(json!(90)),
    );
    q.insert(
        "limit".into(),
        args.get("limit").cloned().unwrap_or(json!(DEFAULT_LIMIT)),
    );
    for key in ["stars", "market", "replied", "search"] {
        if let Some(v) = args.get(key) {
            q.insert(key.into(), v.clone());
        }
    }
    json!({ "projectId": args["projectId"], "query": Value::Object(q) })
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    match name {
        "get_reviews" => Some(bridge.call("get_reviews", query(args)).await),
        "get_rival_complaints" => {
            let mut a = json!({ "projectId": args["projectId"] });
            for key in ["country", "appId"] {
                if let Some(v) = args.get(key) {
                    a[key] = v.clone();
                }
            }
            Some(bridge.call("get_rival_reviews", a).await)
        }
        "get_public_reviews" => Some(bridge.call("get_public_reviews", public_query(args)).await),
        "get_review_insights" => {
            let mut a = json!({ "store": args["store"] });
            for key in ["country", "appIds", "againstProjectId"] {
                if let Some(v) = args.get(key) {
                    a[key] = v.clone();
                }
            }
            Some(bridge.call("get_review_insights", a).await)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_defaults_to_90_days_and_50_reviews() {
        let q = query(&json!({"projectId": "3", "stars": [1, 2], "replied": "unreplied"}));
        assert_eq!(
            q,
            json!({"projectId": "3", "query": {"days": 90, "limit": 50, "stars": [1, 2], "replied": "unreplied"}})
        );
    }

    #[test]
    fn public_reviews_keep_only_the_filters_given() {
        let q = public_query(&json!({"store": "apple", "country": "us", "appIds": ["1"], "phrase": "ads", "limit": 5}));
        assert_eq!(q, json!({"store": "apple", "country": "us", "appIds": ["1"], "query": {"phrase": "ads", "limit": 5}}));
    }

    #[test]
    fn sending_a_reply_is_not_a_tool() {
        let names: Vec<&str> = tools().iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            vec!["get_reviews", "sync_reviews", "draft_review_reply", "get_rival_complaints", "read_rival_reviews", "save_review_app", "remove_review_app", "read_review_apps", "get_review_insights", "get_public_reviews"]
        );
    }
}
