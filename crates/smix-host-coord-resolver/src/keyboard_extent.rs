//! How much of the screen the keyboard takes touches on.
//!
//! The element the iOS tree calls the keyboard holds the keys alone. The
//! row drawn above them — suggestions, the Passwords key of a sign-in
//! field — is a sibling inside one container of it, and a touch there is a
//! touch on the keyboard. On an iPhone the keys ran from y 590 and the row
//! from y 546, both in a container from 546 to the bottom of the screen; a
//! tap aimed at a button between the two pressed a suggestion.

use smix_screen::A11yNode;

/// The element whose frame is the keyboard's whole extent: of the
/// ancestors of `keys` (the keyboard element, one of `tree`'s nodes) whose
/// frame holds the keys' frame on all four sides and is less tall than
/// `tree`'s, the one reaching highest up; `keys` itself when there is none.
///
/// The runner measures the same thing for putting the keyboard away, with
/// two differences. It compares every frame in the keyboard's window and
/// bounds them by the window's height; the host's tree has no keyboard
/// window, so only the keys' ancestors are compared and the bound is the
/// height of the tree's root. A row above the keys that sits in none of
/// their ancestors is not seen here.
pub(crate) fn keyboard_extent<'a>(tree: &'a A11yNode, keys: &'a A11yNode) -> &'a A11yNode {
    let k = keys.bounds;
    let mut path = Vec::new();
    ancestors(tree, keys, &mut path);
    path.into_iter()
        .filter(|a| {
            let f = a.bounds;
            f.x <= k.x
                && f.x + f.w >= k.x + k.w
                && f.y <= k.y
                && f.y + f.h >= k.y + k.h
                && f.h < tree.bounds.h
        })
        .min_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y))
        .unwrap_or(keys)
}

/// Pushes onto `path` every node from `n` down to the parent of `keys`,
/// when `keys` is under `n`; whether it is.
fn ancestors<'a>(n: &'a A11yNode, keys: &A11yNode, path: &mut Vec<&'a A11yNode>) -> bool {
    if std::ptr::eq(n, keys) {
        return true;
    }
    path.push(n);
    if n.children.iter().any(|c| ancestors(c, keys, path)) {
        return true;
    }
    path.pop();
    false
}
