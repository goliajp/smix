use crate::{A11yNode, Rect};

/// Visibility check.
///
/// Returns `false` for nodes with zero-or-negative bounds, or whose reader
/// cut them to what shows and found nothing (early reject).
/// Returns `true` when tree.bounds is unknown (`w<=0||h<=0`) — conservative
/// pass: a node with sensible bounds shouldn't be filtered just because we
/// don't have a viewport to clip against. Otherwise checks for any
/// non-empty rectangle intersection between `node.bounds` and `tree.bounds`.
///
/// Pure / branch-only / no allocations — LLVM should inline aggressively.
#[inline]
#[must_use]
pub fn is_visible_enough(node: &A11yNode, tree: &A11yNode) -> bool {
    let b = node.bounds;
    let cut_away = matches!(node.visible_bounds, Some(v) if v.w <= 0.0 || v.h <= 0.0);
    if b.w <= 0.0 || b.h <= 0.0 || cut_away {
        return false;
    }
    let root = tree.bounds;
    if root.w <= 0.0 || root.h <= 0.0 {
        return true; // unknown root, conservative pass
    }
    let x1 = b.x.max(root.x);
    let y1 = b.y.max(root.y);
    let x2 = (b.x + b.w).min(root.x + root.w);
    let y2 = (b.y + b.h).min(root.y + root.h);
    x2 > x1 && y2 > y1
}

/// Intersection area in logical points².
///
/// Used by resolver multi-candidate sorting (favor truly visible elements
/// over partial-offscreen residuals). Returns `0.0` for zero-bounds
/// nodes; returns `b.w * b.h` when tree.bounds is unknown.
#[inline]
#[must_use]
pub fn visible_area(node: &A11yNode, tree: &A11yNode) -> f64 {
    let b = node.bounds;
    if b.w <= 0.0 || b.h <= 0.0 {
        return 0.0;
    }
    let root = tree.bounds;
    if root.w <= 0.0 || root.h <= 0.0 {
        return b.w * b.h;
    }
    let x1 = b.x.max(root.x);
    let y1 = b.y.max(root.y);
    let x2 = (b.x + b.w).min(root.x + root.w);
    let y2 = (b.y + b.h).min(root.y + root.h);
    if x2 <= x1 || y2 <= y1 {
        return 0.0;
    }
    (x2 - x1) * (y2 - y1)
}

/// How much of `node` is on screen, as a fraction of its frame's area:
/// the part the reader says shows (`visible_bounds`, Android) or else the
/// frame, cut to the screen (`tree`'s root). `None` for a frame with no
/// area, of which no fraction can be said.
///
/// A control docked half past the screen's edge reads about 0.56; one
/// wholly on screen 1.0; one scrolled out of view 0.0.
#[must_use]
pub fn shown_fraction(node: &A11yNode, tree: &A11yNode) -> Option<f64> {
    let b = node.bounds;
    if b.w <= 0.0 || b.h <= 0.0 {
        return None;
    }
    let s = node.visible_bounds.unwrap_or(b);
    let root = tree.bounds;
    let (x1, y1, x2, y2) = if root.w > 0.0 && root.h > 0.0 {
        (
            s.x.max(root.x),
            s.y.max(root.y),
            (s.x + s.w).min(root.x + root.w),
            (s.y + s.h).min(root.y + root.h),
        )
    } else {
        (s.x, s.y, s.x + s.w, s.y + s.h)
    };
    let shown = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    Some((shown / (b.w * b.h)).clamp(0.0, 1.0))
}

/// Which root, if any, is a modal covering the others.
///
/// By geometry rather than by count: two roots of the same size are two
/// halves of a screen, not a dialog over one. A modal is strictly smaller
/// than something it sits on top of, and Compose composes it into its own
/// root — so the test is "is there exactly one root that every other root
/// strictly contains".
///
/// Returns `None` for the ordinary case of a single root, and for anything
/// ambiguous. Being wrong towards "no modal" leaves smix where it was
/// before this release; being wrong the other way makes half a screen
/// silently unaddressable.
pub(super) fn modal_index(roots: &[A11yNode]) -> Option<usize> {
    if roots.len() < 2 {
        return None;
    }
    let candidates: Vec<usize> = (0..roots.len())
        .filter(|&i| {
            roots
                .iter()
                .enumerate()
                .all(|(j, other)| j == i || strictly_contains(&other.bounds, &roots[i].bounds))
        })
        .collect();
    // Exactly one, or none. There cannot be two: strict containment runs
    // one way, so X inside Y and Y inside X is impossible.
    //
    // A first draft guarded against two candidates anyway, and a mutation
    // sweep showed that guard could never be the reason for a verdict —
    // an unreachable branch is a predicate that will never go red, which
    // is the same emptiness as one that is always true. The same sweep
    // showed relaxing the strictness below changes no outcome either, for
    // the same reason: equal areas that contain each other are one
    // rectangle twice.
    match candidates.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

fn strictly_contains(outer: &Rect, inner: &Rect) -> bool {
    let bigger = outer.w * outer.h > inner.w * inner.h;
    bigger
        && outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.w >= inner.x + inner.w
        && outer.y + outer.h >= inner.y + inner.h
}
