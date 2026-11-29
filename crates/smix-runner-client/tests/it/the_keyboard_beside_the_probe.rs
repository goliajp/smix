//! A tree read through the probe keeps the windows that are not the app's.
//!
//! With the probe present `get_tree` used to hand back the probe's tree and
//! nothing else, so the keyboard — a window of the input method, never of
//! the app — was not in any tree a flow or a CLI verb could see.
//! `role:keyboard` timed out on every app that carried the probe while the
//! keyboard was on screen: a flow on 10.1.0, and from v10.2 every CLI verb
//! too, since they read the probe as well.

use smix_runner_client::{HttpRunnerClient, TreeSource};
use smix_screen::{A11yNode, Role};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn window(package: &str, kind: &str, focused: bool, role: Option<&str>) -> serde_json::Value {
    let mut w = serde_json::json!({
        "rawType": "android.widget.FrameLayout",
        "window": { "package": package, "kind": kind, "focused": focused },
        "bounds": { "x": 0.0, "y": 0.0, "w": 1080.0, "h": 2340.0 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": [],
    });
    if let Some(r) = role {
        w["role"] = serde_json::json!(r);
    }
    w
}

/// `said`: the runner's `X-Smix-Probe` answer on `/tree`, or `None` for a
/// runner that predates it.
async fn screen_with_a_keyboard(probe: serde_json::Value) -> MockServer {
    screen_answering(probe, Some("present dev.smix.fixture 1")).await
}

async fn screen_answering(probe: serde_json::Value, said: Option<&str>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/probe"))
        .respond_with(ResponseTemplate::new(200).set_body_json(probe))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/probe/tree"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "screen": [1080, 2340],
            "roots": [{
                "id": 1, "testTag": "compose_input", "focused": true,
                "bounds": [40, 200, 840, 350], "children": [],
            }],
        })))
        .mount(&server)
        .await;
    let mut answer = ResponseTemplate::new(200);
    if let Some(said) = said {
        answer = answer.insert_header("X-Smix-Probe", said);
    }
    Mock::given(method("GET"))
        .and(path("/tree"))
        .respond_with(answer.set_body_json(serde_json::json!({
            "rawType": "android.view.WindowRoot",
            "bounds": { "x": 0.0, "y": 0.0, "w": 1080.0, "h": 2340.0 },
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "children": [
                window("com.android.systemui", "system", false, None),
                // The accessibility runner names this role itself, from
                // the window's type (`RunnerWire.roleForWindowType`).
                window("com.android.inputmethod.latin", "inputMethod", false, Some("keyboard")),
                window("dev.smix.fixture", "application", true, None),
            ],
        })))
        .mount(&server)
        .await;
    server
}

fn keyboards(n: &A11yNode) -> usize {
    usize::from(n.role == Some(Role::Keyboard)) + n.children.iter().map(keyboards).sum::<usize>()
}

fn has_id(n: &A11yNode, id: &str) -> bool {
    n.identifier.as_deref() == Some(id) || n.children.iter().any(|c| has_id(c, id))
}

#[tokio::test]
async fn a_flow_sees_the_keyboard_on_an_app_with_the_probe() {
    let server = screen_with_a_keyboard(serde_json::json!({
        "present": true, "version": "1", "roots": 1, "quietMs": 40,
        "app": "dev.smix.fixture",
    }))
    .await;
    let client =
        HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("dev.smix.fixture");
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(
        tree.source,
        TreeSource::Semantics,
        "the app is still read through the probe"
    );
    assert!(
        has_id(&tree.root, "compose_input"),
        "the probe's view of the app is gone"
    );
    assert_eq!(keyboards(&tree.root), 1, "the keyboard is not in the tree");
}

#[tokio::test]
async fn a_cli_verb_sees_the_keyboard_on_an_app_with_the_probe() {
    // No app named: the runner picks the app holding the focus and says
    // which one it picked, so the host knows which windows are its.
    let server = screen_with_a_keyboard(serde_json::json!({
        "present": true, "version": "1", "roots": 1, "quietMs": 40,
        "app": "dev.smix.fixture",
    }))
    .await;
    let client = HttpRunnerClient::with_base(server.uri());
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(keyboards(&tree.root), 1, "the keyboard is not in the tree");
    let apps: Vec<_> = tree
        .root
        .children
        .iter()
        .filter_map(|c| c.window.as_ref())
        .filter(|w| w.package.as_deref() == Some("dev.smix.fixture"))
        .collect();
    assert_eq!(
        apps.len(),
        1,
        "the app's window must appear once, as the probe's"
    );
}

async fn tree_queries(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .expect("recording is on")
        .into_iter()
        .filter(|r| r.url.path() == "/tree")
        .map(|r| r.url.query().unwrap_or_default().to_string())
        .collect()
}

#[tokio::test]
async fn the_reader_is_asked_to_leave_the_apps_window_hollow() {
    // The app's window from the accessibility reader is replaced by the
    // probe's view of it, so walking it was work thrown away. It is what
    // `neverVisible` pays on every look: on the fixture's watch screen
    // the read went 30 → 19 ms without it (C9j, 2026-09-25).
    for named in [true, false] {
        let server = screen_with_a_keyboard(serde_json::json!({
            "present": true, "version": "1", "roots": 1, "quietMs": 40,
            "app": "dev.smix.fixture",
        }))
        .await;
        let client = if named {
            HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("dev.smix.fixture")
        } else {
            HttpRunnerClient::with_base(server.uri())
        };
        let tree = client.get_tree(None).await.expect("tree");
        assert_eq!(keyboards(&tree.root), 1, "the keyboard is not in the tree");
        assert_eq!(
            tree_queries(&server).await,
            vec!["hollow=@probe".to_string()],
            "named app: {named}"
        );
    }
}

#[tokio::test]
async fn a_runner_that_does_not_answer_for_the_probe_is_asked_first() {
    // An Android runner older than `X-Smix-Probe` walks the whole screen
    // for `hollow=@probe`; with the probe's tree back beside it, that look
    // is not the answer, and the look asks `/probe` as it used to.
    let server = screen_answering(
        serde_json::json!({
            "present": true, "version": "1", "roots": 1, "quietMs": 40,
            "app": "dev.smix.fixture",
        }),
        None,
    )
    .await;
    let client =
        HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("dev.smix.fixture");
    let tree = client.get_tree(None).await.expect("tree");
    assert_eq!(tree.source, TreeSource::Semantics);
    assert_eq!(keyboards(&tree.root), 1, "the keyboard is not in the tree");
    assert_eq!(
        tree_queries(&server).await,
        vec![
            "hollow=@probe".to_string(),
            "hollow=dev.smix.fixture".to_string()
        ]
    );
}

#[tokio::test]
async fn a_scope_travels_beside_the_hollow_app_rather_than_inside_it() {
    // `/tree?hollow=…` plus `?include=…` used to make one query value out
    // of two: `hollow=dev.smix.fixture?include=all-windows`.
    let server = screen_with_a_keyboard(serde_json::json!({
        "present": true, "version": "1", "roots": 1, "quietMs": 40,
        "app": "dev.smix.fixture",
    }))
    .await;
    let client =
        HttpRunnerClient::with_base(server.uri()).with_target_bundle_id("dev.smix.fixture");
    client
        .get_tree(Some(smix_runner_client::IncludeScope::AllWindows))
        .await
        .expect("tree");
    assert_eq!(
        tree_queries(&server).await,
        vec!["hollow=@probe&include=all-windows".to_string()]
    );
}
