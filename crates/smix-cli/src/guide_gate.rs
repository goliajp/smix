//! Do the examples printed in the guides actually run?
//!
//! Twice on 2026-07-22 the answer turned out to be no, and neither time
//! did a gate catch it — both surfaced only from executing them by
//! hand. The actions guide paired `dispatch: daemonProxy` with an `id`
//! selector the driver refused on every call; the authoring help
//! printed a bare-string example that searched only `text`, while a
//! real iOS tree carries labels and no text at all.
//!
//! Three gates already read these files. One checks the flags exist,
//! one checks the yaml parses, one checks for dead links and noise. The
//! daemonProxy example passed all three and failed on execution, which
//! is the shape of the gap this closes.
//!
//! # Why this is a Rust test and not a python scan
//!
//! Everything that decides whether an example runs is a Rust function:
//! the parser, the runtime's dispatch match, the driver's selector
//! guard, the port chain, the authoring matcher. Calling them directly
//! means the gate judges the real path. A python scan would have to
//! restate those rules, and would then be verifying its own restatement
//! — one contract with two implementations, which is the drift the
//! whole v2.3 segment was spent undoing.
//!
//! # Why it lives in the binary crate
//!
//! Three of the deciding functions are private to `smix-cli`, and
//! `smix-cli` has no lib target. Adding one so a test could reach them
//! would publish a library to crates.io for test convenience.
//!
//! # WHAT THIS CANNOT SEE
//!
//! * Anything that needs a device. It judges whether an example is
//!   admissible up to the wire — whether the runtime and the driver
//!   accept it — not whether the element is on screen.
//! * Whether a summary of a defect is accurate. It checks what a
//!   documented example does; the record of what someone believed about
//!   it is a separate thing, and has been wrong four times this week
//!   while the underlying claims held.
//! * Prose. A guide can describe a behaviour in words that no example
//!   exercises, and this says nothing about it.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use smix_adapter_maestro::AppLike;
use smix_input::{KeyName, SwipeDirection};
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

mod mock;
use mock::*;
mod corpus;
mod mock_app;
mod mock_screen;
use corpus::*;
use mock_screen::*;
mod claims;
use claims::*;
mod examples;

/// P2 — the bare-string form `smix authoring suggest` prints, asked
/// against a tree from a real device.
///
/// It used to search `text`, `value` and `title`. The tree below has
/// 33 non-empty labels and no text or title at all, which is what an
/// iOS tree looks like, so the printed example returned nothing on the
/// platform smix exists for. The second half is the injection: the
/// `text:`-qualified form must still find nothing, or the first half
/// would pass on a tree that simply matches everything.
#[test]
fn the_bare_string_form_matches_a_real_tree() {
    let tree: smix_sdk::A11yNode = serde_json::from_str(include_str!(
        "../tests/fixtures/live-tree-preferences-2026-07-22.json"
    ))
    .expect("fixture tree parses");
    let bare = crate::authoring::suggest_selectors(&tree, "General");
    assert!(
        !bare.is_empty(),
        "the bare-string form finds nothing in a real iOS tree again"
    );
    let text_qualified = crate::authoring::suggest_selectors(&tree, "text:General");
    assert!(
        text_qualified.is_empty(),
        "this tree now has a `text` field carrying \"General\" — the \
         fixture changed and this no longer demonstrates anything"
    );
}

/// This gate is only worth having where it actually runs.
///
/// CI runs the workspace tests, and ship requires that CI run to pass.
/// Preflight maps edited guides back to the crates that read them.
#[test]
fn this_gate_runs_where_it_must() {
    let preflight = include_str!("../../../scripts/dev/preflight.sh");
    assert!(
        preflight.contains("include_str!(\\\"[^\\\"]*$d\\\")"),
        "preflight no longer maps a changed doc back to the crates \
         whose tests read it — edit only a guide and this gate is \
         skipped by the one script meant to predict CI"
    );
    let ci = include_str!("../../../.github/workflows/ci.yml");
    assert!(
        ci.lines()
            .any(|line| line.trim() == "run: cargo test --workspace"),
        "CI no longer runs the workspace tests that judge the guides"
    );
    let ship = include_str!("../../../scripts/release/ship.sh");
    let check =
        r#"CI_GREEN_OUT="$(python3 "$ROOT/scripts/dev/ci-is-green-on-this-commit.py" 2>&1)" || {"#;
    let mut lines = ship.lines().map(str::trim);
    assert!(
        lines.any(|line| line == check),
        "ship no longer checks CI for the commit being released"
    );
    assert!(
        lines
            .take_while(|line| *line != "}")
            .any(|line| line.starts_with("fail ")),
        "ship continues after the commit's CI check fails"
    );
}
