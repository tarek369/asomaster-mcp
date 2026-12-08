//! Screenshot designer: edit slides and the theme by field, add images
//! (store import or a local file), render in the open app, export, upload.
//! (Heading writing / translation live with the optimizer tools.)

use std::time::Duration;

use serde_json::{json, Value};

use super::schema as s;
use super::{queued, Annotations, Tool, SET, WORK, WRITE};
use crate::error::BridgeError;
use crate::ipc::Bridge;

/// The engine waits up to ~120 s for the owner's click; wait a little longer.
const UPLOAD_CALL_TIMEOUT: Duration = Duration::from_secs(150);

const UPLOAD: Annotations = Annotations { read_only: false, destructive: true, idempotent: false, open_world: true };

const DEVICES: &[&str] = &["iphone", "iphone_63", "iphone_65", "iphone_duo", "ipad", "ipad_129", "ipad_11", "mac", "watch", "header", "search_result", "phone", "tablet", "feature"];
const LAYOUTS: &[&str] = &[
    "centered",
    "bleed",
    "zoomed",
    "duo",
    "tilted",
    "large",
    "screen_only",
    "heading_below",
    "heading_beside",
    "tilted_duo",
    "trio",
    "before_after",
    "fold",
    "phone_watch",
    "watch_only",
    "zoom_detail",
    "detail_card",
    "picture",
    "panorama_start",
    "panorama_end",
    "review",
    "checklist",
    "badge",
    "chips",
    "art_heading_phone",
    "art_centered_heading",
    "art_three_phones",
    "art_icon_heading",
    "art_name_two_screens",
    "art_large_heading",
    "art_screen_heading",
    "art_heading_landscape",
];
/// Template library ids (`get_screenshots` lists them with their devices and slots).
const TEMPLATES: &[&str] = &[
    "centered",
    "bleed",
    "large",
    "zoomed",
    "tilted",
    "screen_only",
    "heading_below",
    "heading_beside",
    "zoom_detail",
    "detail_card",
    "duo",
    "tilted_duo",
    "trio",
    "before_after",
    "fold",
    "phone_watch",
    "watch_only",
    "panorama",
    "review",
    "checklist",
    "badge",
    "chips",
    "picture",
    "art_heading_phone",
    "art_centered_heading",
    "art_three_phones",
    "art_icon_heading",
    "art_name_two_screens",
    "art_large_heading",
    "art_screen_heading",
    "art_heading_landscape",
    "picture_only",
];
const STYLE_THEMES: &[&str] = &["midnight", "daylight", "ocean", "citrus", "orchid", "forest", "paper", "candy"];
/// Devices the stores also take in landscape.
const ROTATING: &[&str] = &["iphone", "iphone_63", "iphone_65", "iphone_duo", "ipad", "ipad_129", "ipad_11", "phone", "tablet"];

fn color(desc: &str) -> Value {
    json!({ "type": "string", "pattern": "^#[0-9a-fA-F]{6}$", "description": desc })
}

fn style() -> Value {
    s::object(
        vec![
            ("background", color("Own background color (#rrggbb); omit to use the theme's.")),
            ("backgroundEnd", color("With background: second gradient color.")),
            ("backgroundAngle", s::integer("Gradient angle in degrees (180 = top to bottom).", 0, 359)),
            ("textColor", color("Heading color; omit for the theme's color (black/white when that is hard to read).")),
            ("accent", color("Color of the highlighted *words* in the heading; omit for the theme's.")),
            ("textSize", s::integer("Heading size, percent of the default.", 60, 150)),
            ("layout", s::enumeration(LAYOUTS, "Device layout of this slide.")),
            ("backgroundImage", json!({ "type": ["string", "null"], "description": "Image id of a background picture (add it with screenshots_add_image slot background); null removes it." })),
            ("backgroundDim", s::integer("Darkening over a background picture, percent (default 35).", 0, 80)),
        ],
        &[],
    )
}

fn quote() -> Value {
    s::object(
        vec![
            ("text", s::text("The quote (in the given locale).", 0, 160)),
            ("author", s::text("Who said it (in the given locale).", 0, 60)),
            ("stars", s::integer("Star rating shown on the card.", 1, 5)),
        ],
        &[],
    )
}

fn detail() -> Value {
    s::object(
        vec![
            ("x", s::integer("Left edge of the part shown, percent of the image width.", 0, 90)),
            ("y", s::integer("Top edge, percent of the image height.", 0, 90)),
            ("width", s::integer("Width, percent of the image width (at least 10).", 10, 100)),
            ("height", s::integer("Height, percent of the image height (at least 10).", 10, 100)),
        ],
        &[],
    )
}

fn layer() -> Value {
    s::object(
        vec![
            ("x", s::integer("Move right (percent of the width; negative = left).", -50, 50)),
            ("y", s::integer("Move down (percent of the height; negative = up).", -50, 50)),
            ("scale", s::integer("Device size, percent of the layout's.", 50, 200)),
            ("rotation", s::integer("Extra turn in degrees, clockwise.", -45, 45)),
            ("backRotation", s::integer("Extra turn of the devices behind the first one (two- and three-device layouts), degrees.", -45, 45)),
        ],
        &[],
    )
}

fn notification() -> Value {
    s::object(
        vec![
            ("style", s::enumeration(&["ios", "android"], "Look of the card.")),
            ("appName", s::text("App name on the card.", 0, 120)),
            ("title", s::text("Title (in the given locale).", 0, 120)),
            ("body", s::text("Body (in the given locale).", 0, 120)),
            ("y", s::integer("Top edge, percent of the height.", 0, 90)),
            ("width", s::integer("Width, percent of the screenshot.", 40, 100)),
        ],
        &[],
    )
}

/// One edit of a free text / image box.
fn box_edit() -> Value {
    s::object(
        vec![
            ("id", s::id("Box to change; omit to add a new box.")),
            ("remove", s::boolean("Delete the box (needs id).")),
            ("order", s::enumeration(&["front", "back", "forward", "backward"], "Move the box in the stack (later boxes are drawn on top).")),
            ("kind", s::enumeration(&["text", "image"], "Text box or image box (default text).")),
            ("x", s::integer("Left edge, thousandths of the slide width (0-1000).", 0, 1000)),
            ("y", s::integer("Top edge, thousandths of the slide height (0-1000).", 0, 1000)),
            ("width", s::integer("Width, thousandths of the slide width (20-1000); x + width stays within 1000.", 20, 1000)),
            ("height", s::integer("Height, thousandths of the slide height (20-1000); y + height stays within 1000.", 20, 1000)),
            ("text", s::text("Text of a text box (in the given locale; other locales get their own text).", 0, 200)),
            ("size", s::integer("Font size, thousandths of the slide's shorter side (10-300; 60 is about a subheading).", 10, 300)),
            ("color", json!({ "type": ["string", "null"], "pattern": "^#[0-9a-fA-F]{6}$", "description": "Text color (#rrggbb); null = black or white, whichever reads on the slide's background." })),
            ("weight", s::integer("Font weight: 500 (regular) or 700 (bold).", 500, 700)),
            ("align", s::enumeration(&["left", "center", "right"], "Text alignment.")),
            ("image", json!({ "type": ["string", "null"], "description": "Image box: id of a stored image (or put a file in with screenshots_add_image, slot box)." })),
        ],
        &[],
    )
}

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::action(
            "screenshots_edit_slide",
            "Edit a screenshot slide",
            "Change one slide of the screenshot design (or add a slide at the end when slideId is omitted): heading (*word* highlights; at most 34 characters, 40 for scripts without case), subheading, plain (show the image as it is; per device with plainDevice), `template` (a template id from get_screenshots: sets the layout and its defaults, e.g. before_after, trio, review, checklist, fold, panorama; the panorama also continues on the next slide) or `layout` (the raw layout: the five classic ones centered, bleed, zoomed, duo, tilted plus the template layouts), the template texts (bullets: 3-4 checklist items; quote: review text, author, stars; chips: 2-6 short labels, or the before / after labels; badge: a ribbon line; detail: the part of the screen a magnifier or pulled-out card shows), per-slide style (background / gradient / background picture / text color / text size), device position (and turn of the devices behind the first) and a notification card; style, device, notification, quote and detail change only the fields given. Texts go to `locale` (default the main locale); other locales get their own translation, which you write yourself (the AI translate job covers headings, subheadings and notification texts only). A template a device is not drawn for falls back to the centred layout; get_screenshots checks say so. Second and third screens and background pictures go in with screenshots_add_image (slot). `boxes` adds free text and image boxes on top of the template (positions and sizes in thousandths of the slide, so they fit every device; an image box gets its picture with screenshots_add_image slot box). Box texts in other locales are written by you per locale (the AI translate job does not cover them). A new slide joins a device's own list with `list` (see screenshots_device_slides). Read get_screenshots for slide ids, then render with screenshots_render.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("slideId", s::id("Slide to change; omit to add a new slide.")),
                    ("locale", s::locale("Locale of the texts (default: main).")),
                    ("heading", s::text("Heading.", 0, 200)),
                    ("subheading", s::text("Smaller line under the heading.", 0, 200)),
                    ("plain", s::boolean("Show the image as it is: no heading, background or frame. Set per device with plainDevice (e.g. only the Play feature graphic); without it every device of the slide is set.")),
                    ("plainDevice", s::enumeration(DEVICES, "Device that plain (and a template's plain setting) is for; the slide's other devices keep their own setting. Omit to set every device.")),
                    ("template", s::enumeration(TEMPLATES, "Template to apply to this slide (see get_screenshots templates for the devices and slots each needs).")),
                    ("layout", s::enumeration(LAYOUTS, "Device layout of this slide.")),
                    ("bullets", s::array(s::text("One benefit.", 1, 60), "Checklist items (checklist layout), 3-4 short lines, in the given locale.", 0, 4)),
                    ("quote", quote()),
                    ("chips", s::array(s::text("One label.", 1, 24), "Chip labels (chips layout; the two before / after labels), in the given locale.", 0, 6)),
                    ("badge", s::text("Ribbon line of the badge layout (an award or achievement you really have), in the given locale.", 0, 40)),
                    ("detail", detail()),
                    ("style", style()),
                    ("device", layer()),
                    ("notification", notification()),
                    ("clearNotification", s::boolean("Remove the notification card.")),
                    ("boxes", s::array(box_edit(), "Free text / image boxes on top of the template, one edit per entry (add, change, remove, reorder). Up to 12 per slide.", 1, 12)),
                    ("list", s::enumeration(DEVICES, "Add the new slide to this device's own slide list (see screenshots_device_slides) instead of the main list.")),
                ],
                &["projectId"],
            ),
            SET,
            "screenshots.slide.set",
            &[],
            false,
        ),
        Tool::action(
            "screenshots_device_slides",
            "Give a device its own slides",
            "By default every device shows the same slides as the main device (iPhone 6.9″, Play phone). `own: true` gives `device` (e.g. ipad, tablet) a slide list of its own: a copy of the main list, with its headings and translations, that is edited separately from then on (read it under design.deviceSlides in get_screenshots; change its slides with screenshots_edit_slide by their ids, add one with `list`). `own: false` sends the device back to the main slides and drops its own list. `order` keeps only the listed slide ids of that list (the device's own list, or the main list when `device` is left out or is the main device) in that order; the rest are removed. Rendering, export and upload use each device's own list, and translations cover every list.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("device", s::enumeration(DEVICES, "Device whose list to change (omit for the main list).")),
                    ("own", s::boolean("true: its own slides (copied from the main list once); false: back to the main slides.")),
                    ("order", s::array(s::id("Slide id."), "Slides to keep, in order (the others are removed).", 0, 10)),
                ],
                &["projectId"],
            ),
            SET,
            "screenshots.slides.arrange",
            &[],
            false,
        ),
        Tool::action(
            "screenshots_set_theme",
            "Set the screenshot theme",
            "Change the look shared by every slide (any subset): background, backgroundEnd (null = solid), backgroundAngle, textColor, accent (highlighted words), font (inter, poppins, playfair, nunito, barlow), caps, position (top, bottom), frame (none, dark, light), layout, textSize; or one of eight ready-made looks with `styleTheme` (midnight, daylight, ocean, citrus, orchid, forest, paper, candy: palette, font and frame in one go, applied before `theme`; it also clears slides' own colors); and/or `template` to apply a layout template to every slide (see screenshots_edit_slide); and/or the devices to render in store order; and/or `landscape`, the devices drawn in landscape (iPhone 2868×1320, iPhone 6.3″ 2622×1206, iPhone 6.5″ 2778×1284, iPhone Duo 2853×2007, iPad 13″ 2752×2064, iPad 12.9″ 2732×2048, iPad 11″ 2388×1668, Play phone 1920×1080, Play 10″ tablet 2560×1600; [] = all portrait; Mac, Watch, the feature graphic and the iOS 27 header (3840×1646) and search result (3840×2560) images have one shape; on the App Store the Duo, header and search result upload through App Store Connect's asset library and Apple reviews them with the version). Then render with screenshots_render.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    (
                        "theme",
                        s::object(
                            vec![
                                ("background", color("Background color.")),
                                ("backgroundEnd", json!({ "type": ["string", "null"], "pattern": "^#[0-9a-fA-F]{6}$", "description": "Second gradient color, null for solid." })),
                                ("backgroundAngle", s::integer("Gradient angle in degrees.", 0, 359)),
                                ("textColor", color("Heading color.")),
                                ("accent", color("Color of *highlighted* words.")),
                                ("font", s::enumeration(&["inter", "poppins", "playfair", "nunito", "barlow"], "Bundled font family.")),
                                ("caps", s::boolean("Upper-case headings.")),
                                ("position", s::enumeration(&["top", "bottom"], "Heading above or below the device.")),
                                ("frame", s::enumeration(&["none", "dark", "light"], "Device body.")),
                                ("layout", s::enumeration(LAYOUTS, "Default device layout.")),
                                ("textSize", s::integer("Heading size, percent.", 60, 150)),
                            ],
                            &[],
                        ),
                    ),
                    ("styleTheme", s::enumeration(STYLE_THEMES, "Ready-made look.")),
                    ("template", s::enumeration(TEMPLATES, "Template applied to every slide.")),
                    ("devices", s::array(s::enumeration(DEVICES, "Device."), "Devices to render.", 1, DEVICES.len() as u64)),
                    ("landscape", s::array(s::enumeration(ROTATING, "Device."), "Devices drawn in landscape (the rest portrait).", 0, ROTATING.len() as u64)),
                ],
                &["projectId"],
            ),
            SET,
            "screenshots.theme.set",
            &[],
            false,
        ),
        Tool::custom(
            "screenshots_import_store",
            "Import live store screenshots",
            "Download the screenshots on the app's live store page for a locale (default main) and put them on slides in order, each image once (new slides are plain: they already carry their text). Play images are sorted into phone and tablet by shape (the tablet is switched on when there are tablet images); in the main locale a device whose store images are landscape is turned to landscape. Returns how many images were placed, repeats left out and devices turned.",
            s::object(vec![("projectId", s::project_id()), ("locale", s::locale("Listing locale (default: main)."))], &["projectId"]),
            WRITE,
        ),
        Tool::action(
            "screenshots_add_image",
            "Add a screenshot image",
            "Put a PNG or JPEG from the user's Downloads, Desktop or Documents folder on a slide for one device (and locale; default main, which every locale shares). Use the raw app screenshot taken on that device, not a finished store image. `slot` says which image: screen (default), second or third (the other devices of the trio, pair, before / after and store-art layouts, the watch of phone_watch and watch_only), or background (a picture behind the slide; shared by every locale).",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("path", s::text("Absolute path of the image file.", 2, 1024)),
                    ("slideId", s::id("Slide to put it on.")),
                    ("device", s::enumeration(DEVICES, "Device the image is for.")),
                    ("locale", s::locale("Only for this locale (default: main, shared).")),
                    ("slot", s::enumeration(&["screen", "second", "third", "background", "box"], "Which image (default screen); box: the picture of an image box (boxId; the device and locale are ignored).")),
                    ("boxId", s::id("With slot box: the image box of the slide (add it with screenshots_edit_slide, kind image).")),
                ],
                &["projectId", "path", "slideId", "device"],
            ),
            SET,
            "screenshots.image.import",
            &[],
            false,
        ),
        Tool::action(
            "screenshots_render",
            "Render screenshots",
            "Ask the open ASOMaster window to draw every screenshot still missing for the current design (bundled fonts, every locale and device). Returns at once; poll get_screenshots until every target is done. A heading too long to fit is reported in the app and stops that render.",
            s::object(vec![("projectId", s::project_id())], &["projectId"]),
            WORK,
            "screenshots.render",
            &[],
            false,
        ),
        Tool::custom(
            "screenshots_export",
            "Export screenshots",
            "Write the complete rendered set as a zip into the app's exports folder: layout \"zip\" (a folder per locale plus manifest.json) or \"fastlane\" (deliver / supply folders). Returns the file path. Every screenshot must be rendered for the current design.",
            s::object(vec![("projectId", s::project_id()), ("layout", s::enumeration(&["zip", "fastlane"], "Folder layout (default zip)."))], &["projectId"]),
            WRITE,
        ),
        Tool::custom(
            "screenshots_upload",
            "Upload screenshots to the store",
            "LIVE: replaces the screenshots of the editable App Store version or the Play listing with the rendered set (unchanged sets are skipped; nothing is submitted for review). On the App Store the iPhone Duo screenshots and the iOS 27 header and search result images go into the app's asset library and are placed on the editable version where App Store Connect offers them there; Apple reviews them with that version. `locales` uploads only those languages (e.g. just the main one; only their screenshots must be rendered) and leaves the others as they are in the store. Only call after the owner has seen the screenshots and told you to upload them in this conversation. The app then shows the owner a confirmation dialog; nothing is sent unless they approve there (no answer in ~5 minutes = denied, error not_approved). dryRun checks everything without changing the store and needs no dialog. Background job; follow with wait_for_jobs.",
            s::object(
                vec![
                    ("projectId", s::project_id()),
                    ("dryRun", s::boolean("Check only; change nothing in the store.")),
                    ("locales", s::array(s::locale("Listing locale."), "Only these languages (default: every language).", 1, 60)),
                    ("ownerApproved", json!({ "const": true, "description": "Must be true: the owner explicitly approved this upload." })),
                    ("approval", s::text("Quote the owner's explicit go-ahead.", 3, 500)),
                ],
                &["projectId", "ownerApproved", "approval"],
            ),
            UPLOAD,
        ),
    ]
}

pub async fn run(bridge: &Bridge, name: &str, args: &Value) -> Option<Result<Value, BridgeError>> {
    let r = match name {
        "screenshots_import_store" => import(bridge, args).await,
        "screenshots_export" => export(bridge, args).await,
        "screenshots_upload" => upload(bridge, args).await,
        _ => return None,
    };
    Some(r)
}

async fn import(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let mut params = json!({ "projectId": args["projectId"] });
    if let Some(l) = args.get("locale") {
        params["locale"] = l.clone();
    }
    bridge.call("screenshots_import", params).await
}

/// The path only: the zip itself stays on disk (it can be tens of MB).
async fn export(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    let layout = args.get("layout").cloned().unwrap_or_else(|| json!("zip"));
    let file = bridge.call("export_screenshots", json!({ "projectId": args["projectId"], "layout": layout })).await?;
    Ok(json!({ "fileName": file["fileName"], "path": file["path"], "next": "Tell the owner where the file is." }))
}

/// `ownerApproved` / `approval` are a speed bump, not the gate: the engine
/// asks the owner in a native dialog before an agent's upload starts.
async fn upload(bridge: &Bridge, args: &Value) -> Result<Value, BridgeError> {
    if args["ownerApproved"] != json!(true) {
        return Err(BridgeError::Invalid("uploading needs the owner's explicit approval (ownerApproved: true)".into()));
    }
    let mut action = json!({ "type": "screenshots.upload", "projectId": args["projectId"] });
    if let Some(d) = args.get("dryRun") {
        action["dryRun"] = d.clone();
    }
    if let Some(l) = args.get("locales") {
        action["locales"] = l.clone();
    }
    bridge.call_with_timeout("dispatch", json!({ "action": action }), UPLOAD_CALL_TIMEOUT).await?;
    queued(bridge, "screenshots.upload", args.get("projectId").and_then(Value::as_str)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_and_slide_tools_are_marked_honestly() {
        let t = tools();
        let upload = t.iter().find(|t| t.name == "screenshots_upload").unwrap();
        assert!(upload.annotations.destructive && !upload.annotations.read_only);
        assert_eq!(upload.input_schema["required"], json!(["projectId", "ownerApproved", "approval"]));
        let edit = t.iter().find(|t| t.name == "screenshots_edit_slide").unwrap();
        assert_eq!(edit.input_schema["properties"]["layout"]["enum"], json!(LAYOUTS));
        assert_eq!(edit.input_schema["properties"]["template"]["enum"], json!(TEMPLATES));
        assert_eq!(t.len(), 8);
        assert!(edit.input_schema["properties"]["boxes"]["items"]["properties"]["order"].is_object(), "box edits");
        assert!(upload.input_schema["properties"]["locales"].is_object(), "main-language uploads");
        let theme = t.iter().find(|t| t.name == "screenshots_set_theme").unwrap();
        assert_eq!(theme.input_schema["properties"]["landscape"]["items"]["enum"], json!(ROTATING));
        assert_eq!(theme.input_schema["properties"]["styleTheme"]["enum"], json!(STYLE_THEMES));
    }

    /// The enums above are the library the app ships (generated from the engine by `cargo test -p engine bindings`).
    #[test]
    fn template_ids_match_the_library() {
        // Read at run time: the public copy of this crate (github.com/tarek369/asomaster-mcp) has no apps/ folder.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src/api/screenshot-library.json");
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let lib: Value = serde_json::from_str(&text).unwrap();
        let ids = |key: &str| lib[key].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids("templates"), TEMPLATES);
        assert_eq!(ids("styleThemes"), STYLE_THEMES);
        let layouts: Vec<String> = lib["templates"].as_array().unwrap().iter().filter(|t| !t["plain"].as_bool().unwrap()).map(|t| t["layout"].as_str().unwrap().to_string()).collect();
        for l in layouts {
            assert!(LAYOUTS.contains(&l.as_str()), "{l}");
        }
        assert_eq!(LAYOUTS.len(), 32);
    }
}
