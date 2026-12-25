use crate::plain_runner::{Answer, Asked, runner};
use serde_json::json;
use smix_mcp::bounded::{self, ChainSeen, ChainTapped, Failed, Tapped};
use smix_mcp::timeout::{ASSERT_VISIBLE, TAP};
use smix_sdk::{
    AndroidDriver, App, HttpRunnerClient, IosDeviceControl, Rect, Selector, SimctlClient,
    SimctlDriver,
};
use std::time::Duration;

pub(super) const TREE: &str = "GET /tree";
pub(super) const TOUCH: &str = "POST /tap-at-norm-coord";

pub(super) fn node(
    raw_type: &str,
    id: Option<&str>,
    y: f64,
    children: Vec<smix_sdk::A11yNode>,
) -> smix_sdk::A11yNode {
    let (w, h) = if id.is_some() {
        (100.0, 40.0)
    } else {
        (390.0, 844.0)
    };
    smix_sdk::A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        drawing_order: None,
        takes_touches: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        unreadable_application_windows: None,
        window_frame: None,
        raw_type: raw_type.into(),
        element_type_raw: 1,
        role: None,
        identifier: id.map(String::from),
        label: None,
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds: Rect { x: 10.0, y, w, h },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children,
    }
}

/// A screen holding the buttons named, one under the other.
pub(super) fn screen(ids: &[&str]) -> Answer {
    let children = ids
        .iter()
        .enumerate()
        .map(|(i, id)| node("button", Some(id), 20.0 + 80.0 * i as f64, vec![]))
        .collect();
    let tree = node("application", None, 0.0, children);
    Answer::new("200 OK", serde_json::to_string(&tree).expect("json"))
}

pub(super) fn landed_on(id: &str) -> Answer {
    let landed = json!({
        "ok": true,
        "chain": [{"identifier": id, "label": "", "frame": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}}]
    });
    Answer::new("200 OK", landed.to_string())
}

/// An app on a runner whose `/tree` gives `trees` in order (the last from
/// then on) and whose touch route gives `touch`.
pub(super) fn app_on(trees: Vec<Answer>, touch: Answer) -> (Asked, App) {
    app_on_with(trees, touch, [])
}

pub(super) fn app_on_with<'a>(
    trees: Vec<Answer>,
    touch: Answer,
    other_paths: impl IntoIterator<Item = (&'a str, Answer)>,
) -> (Asked, App) {
    let (asked, client) = client_on(trees, touch, other_paths);
    let app = App::new(SimctlDriver::new(client), SimctlClient::new());
    (asked, app)
}

/// An Android screen with one focused window: of the app, or of the `system`
/// and then a look at it reads no app.
pub(super) fn android_window(kind: &str, children: Vec<smix_sdk::A11yNode>) -> Answer {
    let mut content = node("android.widget.FrameLayout", None, 0.0, children);
    content.window = Some(
        serde_json::from_value(
            json!({"package": "jp.example.app", "kind": kind, "focused": true, "layer": 1}),
        )
        .expect("a window"),
    );
    let root = node("android.view.WindowRoot", None, 0.0, vec![content]);
    Answer::new("200 OK", serde_json::to_string(&root).expect("json"))
}

/// [`app_on`], on an Android device.
pub(super) fn android_app_on(trees: Vec<Answer>, touch: Answer) -> (Asked, App) {
    android_app_on_with(trees, touch, [])
}

pub(super) fn android_app_on_with<'a>(
    trees: Vec<Answer>,
    touch: Answer,
    other_paths: impl IntoIterator<Item = (&'a str, Answer)>,
) -> (Asked, App) {
    let display = r#"{"width":390,"height":844,"pixelsPerPoint":1.0}"#;
    let display = [("/display", Answer::new("200 OK", display))];
    let (asked, client) = client_on(trees, touch, display.into_iter().chain(other_paths));
    let device = Box::new(IosDeviceControl::new());
    (
        asked,
        App::new_with(Box::new(AndroidDriver::new(client)), device),
    )
}

fn client_on<'a>(
    trees: Vec<Answer>,
    touch: Answer,
    other_paths: impl IntoIterator<Item = (&'a str, Answer)>,
) -> (Asked, HttpRunnerClient) {
    let mut paths: Vec<(&str, Answer)> = trees.into_iter().map(|t| ("/tree", t)).collect();
    paths.push(("/tap-at-norm-coord", touch));
    // a tree match is confirmed on screen by the live route
    paths.push(("/find", Answer::new("200 OK", r#"{"found":true}"#)));
    paths.extend(other_paths);
    let (port, asked) = runner(&paths, Answer::new("200 OK", r#"{"ok":true}"#));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (asked, client)
}

pub(super) fn count(asked: &Asked, what: &str) -> usize {
    asked.methods().iter().filter(|m| *m == what).count()
}

fn fallback(layers: &[Selector]) -> Selector {
    Selector::Fallback {
        fallback: layers.to_vec(),
    }
}

pub(super) async fn tap_chain(
    app: &App,
    layers: &[Selector],
    bound: Duration,
) -> Result<ChainTapped, Failed> {
    let sel = fallback(layers);
    let supplied = u64::try_from(bound.as_millis()).expect("test bound fits");
    let look = TAP.bound(Some(supplied), &sel).expect("chain bound");
    match bounded::tap(app, &sel, look).await? {
        Tapped::Chain(tapped) => Ok(tapped),
        Tapped::One(..) => panic!("one target instead of a chain"),
    }
}

pub(super) async fn see_chain(
    app: &App,
    layers: &[Selector],
    ms: u64,
) -> Result<ChainSeen, Failed> {
    let sel = fallback(layers);
    let look = ASSERT_VISIBLE.bound(Some(ms), &sel).expect("chain bound");
    tokio::time::timeout(
        Duration::from_secs(3),
        bounded::assert_visible(app, &sel, look),
    )
    .await
    .expect("the caller's bound was used")
    .map(|seen| seen.expect("chain result"))
}

/// A port that refuses connections and is given to no other listener until
/// this process ends. One only given back can be the next test's a moment
/// later, whose runner then answers on it.
pub(super) fn a_closed_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let near = std::net::TcpStream::connect(addr).expect("connect");
    let (far, _) = listener.accept().expect("the connection");
    Box::leak(Box::new((near, far)));
    addr.port()
}
