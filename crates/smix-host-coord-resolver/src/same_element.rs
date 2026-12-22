//! Whether two descriptions are of one element.

use smix_screen::A11yNode;

/// Tolerance, in points, for comparing frames.
///
/// A frame makes a round trip — the host normalises the centre against
/// the app frame, the runner multiplies it back — so exact equality
/// would fail on arithmetic rather than on aim.
const FRAME_TOLERANCE_PT: f64 = 1.0;

/// What an element is known again by; a name it does not carry is empty.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnownBy<'a> {
    /// Its identifier.
    pub identifier: &'a str,
    /// Its label.
    pub label: &'a str,
    /// Its left, top, width and height.
    pub frame: (f64, f64, f64, f64),
}

impl<'a> KnownBy<'a> {
    /// A node of a tree, by the part of its frame that shows.
    pub(crate) fn node(n: &'a A11yNode) -> Self {
        let b = n.visible_bounds.unwrap_or(n.bounds);
        Self {
            identifier: n.identifier.as_deref().unwrap_or_default(),
            label: n.label.as_deref().unwrap_or_default(),
            frame: (b.x, b.y, b.w, b.h),
        }
    }
}

/// Are these two descriptions the same element?
///
/// By the strongest field both carry: identifier, then label, then
/// geometry. The rule both for where a press landed and for what lies over
/// its target: a press that lands in what this calls the target has landed,
/// so that is no cover.
#[must_use]
pub fn same_element(a: KnownBy<'_>, b: KnownBy<'_>) -> bool {
    if !a.identifier.is_empty() && !b.identifier.is_empty() {
        return a.identifier == b.identifier;
    }
    if !a.label.is_empty() && !b.label.is_empty() {
        return a.label == b.label;
    }
    if a.identifier.is_empty()
        && a.label.is_empty()
        && b.identifier.is_empty()
        && b.label.is_empty()
    {
        let close = |x: f64, y: f64| (x - y).abs() <= FRAME_TOLERANCE_PT;
        return close(a.frame.0, b.frame.0)
            && close(a.frame.1, b.frame.1)
            && close(a.frame.2, b.frame.2)
            && close(a.frame.3, b.frame.3);
    }
    // One is named and the other is not: they are describable in
    // different vocabularies, which is not evidence of sameness.
    false
}
