//! An iOS clear on a runner that serves the tree and the tap but not
//! `/clear` says which runner answered, read from its `/health`.
//!
//! A clear reads the tree for its field and taps it before it asks
//! `/clear`, so a runner that lacks the tree fails there first; this runner
//! shows the field and takes the tap, and only the clear finds no route.

use smix_error::FailureCode;
use smix_screen::Rect;

use super::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, ios, node, text};
use crate::plain_runner::Answer;

const FIELD: Rect = Rect {
    x: 40.0,
    y: 200.0,
    w: 300.0,
    h: 44.0,
};

/// A runner showing one field labelled "Email" that takes a tap on it,
/// whose `/health` says it is Apple runner `version`, and that answers
/// every other route, `/clear` among them, with an empty 404.
fn runner_without_clear(version: &str) -> Runner {
    let field = node(Some("Email"), "textField", FIELD, vec![]);
    let screen = Rect {
        x: 0.0,
        y: 0.0,
        w: 390.0,
        h: 844.0,
    };
    let tree = node(None, "application", screen, vec![field]);
    let tapped = serde_json::json!({
        "ok": true,
        "chain": [{"identifier": "", "label": "Email",
                   "frame": {"x": FIELD.x, "y": FIELD.y, "w": FIELD.w, "h": FIELD.h}}]
    });
    let health = format!(
        r#"{{"ok":true,"runnerVersion":"{version}","uptimeMs":12,"lastRequestAtMs":0,"sessionsOpen":0,"activationsTotal":0,"wireSchema":{{"supports":[1,2]}}}}"#
    );
    let paths = [
        (
            "/tree",
            Answer::new("200 OK", serde_json::to_string(&tree).expect("a tree")),
        ),
        (
            "/tap-at-norm-coord",
            Answer::new("200 OK", tapped.to_string()),
        ),
        ("/health", Answer::new("200 OK", health)),
    ];
    crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""))
}

#[tokio::test]
async fn a_clear_the_runner_has_no_route_for_names_the_runner_s_version() {
    let server = runner_without_clear("26.16.0");
    let failure = ios(&server)
        .clear(
            &text("Email"),
            &smix_driver::TypedAsk::default(),
            None,
            smix_driver::TargetLook::usual(),
        )
        .await
        .expect_err("the runner has no /clear");
    let ours = env!("CARGO_PKG_VERSION");
    assert_ne!(ours, "26.16.0");
    assert_eq!(failure.code, FailureCode::DriverError, "{failure:?}");
    assert_eq!(
        failure.hint.as_deref(),
        Some(
            format!(
                "the runner answered that it has no `/clear` route: the answer its server \
                 gives for a path, or a method on a path, that it does not serve. Its \
                 `/health` says it is runner 26.16.0; this smix is {ours}. Bring up the \
                 runner this smix ships: `smix runner down --device <device>`, then `smix \
                 runner up --device <device> --app <bundle-id>`, and run the step again."
            )
            .as_str()
        ),
        "{failure:?}"
    );
    let paths: Vec<String> = asked(&server).into_iter().map(|(p, _)| p).collect();
    let tail = &paths[paths.len() - 2..];
    assert_eq!(tail, ["/clear", "/health"], "{paths:?}");
    let clears = paths.iter().filter(|p| *p == "/clear").count();
    let taps = paths.iter().filter(|p| *p == "/tap-at-norm-coord").count();
    assert_eq!((clears, taps), (1, 1), "{paths:?}");
}
