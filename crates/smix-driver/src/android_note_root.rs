//! The root a fill's field box is measured from, in the read the box came
//! from.
//!
//! The accessibility reader gives a window that is still sliding in, or
//! whose frames still carry where it slid from, the same offset on every
//! node, its root too. The runner notes the field by comparing the box
//! relative to this root with the node it finds relative to its own read's
//! root, so that offset drops out and a field that moved inside its window
//! still does not match.
//!
//! The root must be the whole window's. A root that is only part of a
//! window, such as one row of a list, has a twin of the same size in every
//! other row, and the runner would then take the field of whichever row
//! scrolled under the point for the one the host resolved.

use smix_screen::{A11yNode, Rect};

/// The screen the Android runner puts every window under, one child each.
const SCREEN: &str = "android.view.WindowRoot";
/// The node the probe's roots hang from.
const PROBE_ROOTS: &str = "SemanticsRoots";

/// The frame of the window `named` is in, in the read `tree` is: for the
/// accessibility reader the node right below the screen on the way down
/// to `named`, for the probe the window frame its root carries. `None`
/// when `named` is not under `tree`, when no window node stands above it,
/// or when the probe's root does not say its window.
///
/// The probe lists one root per Compose view and per window without one,
/// and a root can be one row of a list or one page of a pager. Its own
/// bounds are never used: only the frame of the window it is drawn in,
/// which every root of that window carries alike. A probe too old to send
/// it leaves the field compared on the screen.
pub(crate) fn window_root(tree: &A11yNode, named: &A11yNode) -> Option<Rect> {
    let path = path_to(tree, named)?;
    if let Some(roots) = path.iter().position(|n| n.raw_type == PROBE_ROOTS) {
        return path.get(roots + 1)?.window_frame;
    }
    let below = path.iter().rposition(|n| n.raw_type == SCREEN)?;
    let root = path.get(below + 1)?;
    (!std::ptr::eq(*root, named)).then_some(root.bounds)
}

/// `from` down to `to`, outermost first, `to` found by identity.
fn path_to<'a>(from: &'a A11yNode, to: &A11yNode) -> Option<Vec<&'a A11yNode>> {
    if std::ptr::eq(from, to) {
        return Some(vec![from]);
    }
    from.children.iter().find_map(|c| {
        path_to(c, to).map(|mut below| {
            below.insert(0, from);
            below
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(raw_type: &str, [x, y, w, h]: [f64; 4], children: Vec<A11yNode>) -> A11yNode {
        serde_json::from_value(serde_json::json!({
            "rawType": raw_type,
            "bounds": {"x": x, "y": y, "w": w, "h": h},
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "children": children,
        }))
        .unwrap()
    }

    fn field(top: f64) -> A11yNode {
        node(
            "android.widget.EditText",
            [184.0, top, 1080.0, 118.0],
            vec![],
        )
    }

    #[test]
    fn the_root_of_an_accessibility_window_is_the_window_node() {
        let window = node(
            "android.widget.FrameLayout",
            [184.0, 0.0, 1080.0, 2400.0],
            vec![node(
                "android.widget.ScrollView",
                [184.0, 183.0, 1080.0, 1794.0],
                vec![field(1741.0)],
            )],
        );
        let tree = node(
            SCREEN,
            [0.0, 0.0, 1080.0, 2400.0],
            vec![node("bar", [0.0, 0.0, 1080.0, 132.0], vec![]), window],
        );
        let named = &tree.children[1].children[0].children[0];
        assert_eq!(window_root(&tree, named), Some(tree.children[1].bounds));
    }

    fn framed(mut root: A11yNode, [x, y, w, h]: [f64; 4]) -> A11yNode {
        root.window_frame = Some(Rect { x, y, w, h });
        root
    }

    fn whole_window() -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: 1080.0,
            h: 2400.0,
        }
    }

    #[test]
    fn a_field_read_through_the_probe_has_its_windows_frame() {
        // the device's numbers: the field at the left edge in the host's
        // read, while the runner's chain stood 184 px right as the activity
        // slid in; the probe does not see the slide, only a pan
        let root = framed(
            node(
                "androidx.compose.ui.platform.AndroidComposeView",
                [0.0, 0.0, 1080.0, 2400.0],
                vec![node(
                    "android.widget.EditText",
                    [0.0, 1741.0, 1080.0, 118.0],
                    vec![],
                )],
            ),
            [0.0, 0.0, 1080.0, 2400.0],
        );
        let tree = node(PROBE_ROOTS, [0.0, 0.0, 1080.0, 2400.0], vec![root]);
        let named = &tree.children[0].children[0];
        assert_eq!(window_root(&tree, named), Some(whole_window()));
        // the probe's tree put under the screen beside the other windows
        let screen = node(SCREEN, [0.0, 0.0, 1080.0, 2400.0], vec![tree.clone()]);
        let named = &screen.children[0].children[0].children[0];
        assert_eq!(window_root(&screen, named), Some(whole_window()));
    }

    #[test]
    fn a_dialogs_root_has_its_windows_origin() {
        let dialog = framed(
            node(
                "com.android.internal.policy.DecorView",
                [40.0, 900.0, 1000.0, 1000.0],
                vec![field(1200.0)],
            ),
            [40.0, 900.0, 1000.0, 1000.0],
        );
        let tree = node(
            PROBE_ROOTS,
            [0.0, 0.0, 1080.0, 2400.0],
            vec![
                framed(
                    node("ComposeView", [0.0, 0.0, 1080.0, 2400.0], vec![]),
                    [0.0, 0.0, 1080.0, 2400.0],
                ),
                dialog,
            ],
        );
        let named = &tree.children[1].children[0];
        assert_eq!(
            window_root(&tree, named),
            Some(Rect {
                x: 40.0,
                y: 900.0,
                w: 1000.0,
                h: 1000.0
            })
        );
    }

    #[test]
    fn a_compose_root_below_an_app_bar_has_the_windows_frame_not_its_own() {
        let root = framed(
            node(
                "ComposeView",
                [0.0, 132.0, 1080.0, 2205.0],
                vec![field(1741.0)],
            ),
            [0.0, 0.0, 1080.0, 2400.0],
        );
        let tree = node(PROBE_ROOTS, [0.0, 0.0, 1080.0, 2400.0], vec![root]);
        let named = &tree.children[0].children[0];
        assert_eq!(window_root(&tree, named), Some(whole_window()));
    }

    #[test]
    fn every_row_of_a_list_has_the_same_windows_frame() {
        // one Compose root per row of a list: each carries the window's
        // frame, never its own box, so the runner measures from the window
        // and a different row under the point lies elsewhere in it
        let row = |top: f64| {
            framed(
                node(
                    "ComposeView",
                    [0.0, top, 1080.0, 400.0],
                    vec![field(top + 141.0)],
                ),
                [0.0, 0.0, 1080.0, 2400.0],
            )
        };
        let tree = node(
            PROBE_ROOTS,
            [0.0, 0.0, 1080.0, 2400.0],
            vec![row(1200.0), row(1600.0)],
        );
        for r in &tree.children {
            assert_eq!(window_root(&tree, &r.children[0]), Some(whole_window()));
        }
        assert_eq!(tree.children.len(), 2);
    }

    #[test]
    fn a_field_read_through_an_older_probe_has_no_root() {
        // a probe that does not say its roots' window: no root, whatever
        // the size of the root
        let row = |top: f64| {
            node(
                "ComposeView",
                [0.0, top, 1080.0, 400.0],
                vec![field(top + 141.0)],
            )
        };
        let app = node(
            PROBE_ROOTS,
            [0.0, 0.0, 1080.0, 2400.0],
            vec![row(1200.0), row(1600.0)],
        );
        let tree = node(SCREEN, [0.0, 0.0, 1080.0, 2400.0], vec![app]);
        let named = &tree.children[0].children[1].children[0];
        assert_eq!(window_root(&tree, named), None);
        let whole = node(
            PROBE_ROOTS,
            [0.0, 0.0, 1080.0, 2400.0],
            vec![node(
                "com.android.internal.policy.DecorView",
                [0.0, 0.0, 1080.0, 2400.0],
                vec![field(1741.0)],
            )],
        );
        assert_eq!(window_root(&whole, &whole.children[0].children[0]), None);
    }

    #[test]
    fn no_root_when_none_stands_above_the_field() {
        // a field that is itself what the screen holds
        let tree = node(SCREEN, [0.0, 0.0, 1080.0, 2400.0], vec![field(1741.0)]);
        assert_eq!(window_root(&tree, &tree.children[0]), None);
        // a tree with neither the screen nor the probe's roots
        let other = node(
            "application",
            [0.0, 0.0, 400.0, 800.0],
            vec![node("group", [0.0, 0.0, 400.0, 800.0], vec![field(10.0)])],
        );
        assert_eq!(window_root(&other, &other.children[0].children[0]), None);
        // a node from another tree
        let elsewhere = field(1741.0);
        assert_eq!(window_root(&tree, &elsewhere), None);
    }
}
