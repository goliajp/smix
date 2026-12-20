//! The root a fill's field box is measured from, in the read the box came
//! from.
//!
//! The accessibility reader gives a window that is still sliding in, or
//! whose frames still carry where it slid from, the same offset on every
//! node, its root too; the semantics probe reads where the window is laid
//! out. The runner notes the field by comparing the box relative to this
//! root with the node it finds relative to its own read's root, so the
//! offset of either read drops out and a field that moved inside its
//! window still does not match.

use smix_screen::{A11yNode, Rect};

/// The screen the Android runner puts every window under.
const SCREEN: &str = "android.view.WindowRoot";
/// The node the probe's roots hang from.
const PROBE_ROOTS: &str = "SemanticsRoots";

/// The root of the window `named` is in: the node right below the screen
/// and the probe's roots on the way from `tree` down to it. `None` when
/// `named` is not under `tree`, or when no such node stands above it.
pub(crate) fn window_root(tree: &A11yNode, named: &A11yNode) -> Option<Rect> {
    let path = path_to(tree, named)?;
    let below = path
        .iter()
        .rposition(|n| n.raw_type == SCREEN || n.raw_type == PROBE_ROOTS)?;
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

    #[test]
    fn the_root_of_a_probe_window_is_the_probe_root() {
        let compose = node(
            "ComposeView",
            [0.0, 132.0, 1080.0, 2205.0],
            vec![field(1741.0)],
        );
        let app = node(PROBE_ROOTS, [0.0, 0.0, 1080.0, 2400.0], vec![compose]);
        let tree = node(SCREEN, [0.0, 0.0, 1080.0, 2400.0], vec![app]);
        let named = &tree.children[0].children[0].children[0];
        assert_eq!(
            window_root(&tree, named),
            Some(tree.children[0].children[0].bounds)
        );
        // the probe's tree alone, with no window beside it
        let alone = node(
            PROBE_ROOTS,
            [0.0, 0.0, 1080.0, 2400.0],
            vec![node(
                "ComposeView",
                [0.0, 132.0, 1080.0, 2205.0],
                vec![field(1741.0)],
            )],
        );
        assert_eq!(
            window_root(&alone, &alone.children[0].children[0]),
            Some(alone.children[0].bounds)
        );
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
