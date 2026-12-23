//! Whether the keyboard left the tree after it was told to go.
//!
//! The runner answers once its own look finds the keyboard off the screen
//! and focus released. The tree can hold the keyboard element a little
//! longer, while it animates out: one read straight after the answer has
//! found it there on screens whose keyboard was gone a moment later. So
//! the tree is read until the keyboard is out of it, for a bounded time.

use crate::outcome::{Fields, Verified};
use smix_driver::Driver;
use smix_driver::poll::Budget;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_screen::A11yNode;
use std::time::Duration;

/// How long a keyboard that was told to go is given to leave the tree:
/// what the iOS runner gives a keyboard to come up.
pub(crate) const LEAVES_WITHIN: Duration = Duration::from_secs(2);

/// Whether a software keyboard shows.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub(crate) struct Keyboard {
    keyboard: bool,
}
impl Fields for Keyboard {}

fn has_keyboard(node: &A11yNode) -> bool {
    smix_screen::is_keyboard(node) || node.children.iter().any(has_keyboard)
}

fn stayed(reads: u32, over: Duration) -> String {
    format!(
        "a keyboard was still in the tree at each of {reads} reads over {:.1} s after it \
         was told to go",
        over.as_secs_f64()
    )
}

/// Whether the tree holds a keyboard at one read; `None` when it could
/// not be read.
pub(crate) async fn keyboard_now(d: &dyn Driver) -> Option<Keyboard> {
    let tree = d.tree(None).await.ok()?;
    Some(Keyboard {
        keyboard: has_keyboard(&tree),
    })
}

/// The tree, read after the keyboard was told to go until it holds no
/// keyboard or a read begun `within` later still does.
pub(crate) async fn keyboard_left(
    d: &dyn Driver,
    within: Duration,
) -> (Option<Keyboard>, Verified) {
    let budget = Budget::new(within);
    let mut reads = 0;
    loop {
        let look = budget.look();
        let tree = match d.tree(None).await {
            Ok(tree) => tree,
            Err(e) => {
                return (
                    None,
                    Verified::unread(format!(
                        "the screen could not be read after the keyboard was told to go: {}",
                        e.message
                    )),
                );
            }
        };
        reads += 1;
        if !has_keyboard(&tree) {
            return (
                Some(Keyboard { keyboard: false }),
                Verified::read_as_asked(&tree),
            );
        }
        if budget.spent_by(look) {
            return (
                Some(Keyboard { keyboard: true }),
                Verified::differs(
                    Cause::Device,
                    ReadValue::of(true.into()),
                    stayed(reads, budget.elapsed()),
                ),
            );
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(more: serde_json::Value) -> A11yNode {
        let mut wire = serde_json::json!({
            "rawType": "other", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0}, "children": []
        });
        let (Some(wire_fields), Some(more)) = (wire.as_object_mut(), more.as_object()) else {
            panic!("a node is an object");
        };
        wire_fields.extend(more.clone());
        serde_json::from_value(wire).expect("the runner's shape")
    }

    #[test]
    fn a_keyboard_anywhere_in_the_tree_is_a_keyboard_still_up() {
        let keyboard = node(serde_json::json!({ "rawType": "keyboard" }));
        let window = node(serde_json::json!({
            "children": [node(serde_json::json!({ "children": [keyboard] }))]
        }));
        assert!(has_keyboard(&window));
        assert!(has_keyboard(&node(
            serde_json::json!({ "role": "keyboard" })
        )));
        assert!(!has_keyboard(&node(serde_json::json!({}))));
    }

    #[test]
    fn a_keyboard_that_stayed_says_how_many_reads_over_how_long() {
        assert_eq!(
            stayed(9, Duration::from_millis(2140)),
            "a keyboard was still in the tree at each of 9 reads over 2.1 s after it was told to go"
        );
    }
}
