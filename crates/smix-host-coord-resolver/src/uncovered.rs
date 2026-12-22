//! Where to touch an element that something else is drawn over.
//!
//! An app drawn edge to edge — every app on Android 15 and later — lays
//! its content under the status bar and the navigation bar. A field whose
//! top half sits under the status bar has its centre there too, and a
//! touch at the centre goes to the status bar: the field never takes the
//! focus. The same holds for a control half under the keyboard. The tree
//! says where the element is; it is the windows above it, and what its own
//! window draws over it, that say where a touch reaches it.

use smix_screen::{A11yNode, Rect, WindowInfo, is_keyboard};

use crate::HostResolveError;
use crate::keyboard_extent::keyboard_extent;
use crate::same_element::{KnownBy, same_element};

/// What is drawn over part of an element and takes the touches there.
#[derive(Clone, Debug, PartialEq)]
pub struct Cover<'a> {
    /// The part of the screen it covers.
    pub rect: Rect,
    /// What it is.
    pub what: Covering<'a>,
}

/// The kinds of thing that cover an element.
#[derive(Clone, Debug, PartialEq)]
pub enum Covering<'a> {
    /// A window higher in the stack than the element's own.
    Window(&'a WindowInfo),
    /// The software keyboard, where the tree has it as an element (iOS).
    Keyboard,
    /// The status bar, where the tree has it as an element (iOS).
    StatusBar,
    /// An element of the same window that is drawn over it and takes
    /// touches (Android).
    Element(&'a A11yNode),
}

/// Where a touch reaches an element.
#[derive(Clone, Debug, PartialEq)]
pub enum Touchable<'a> {
    /// At this point, normalized to the app frame.
    At(f64, f64),
    /// Nowhere: every part of it that shows is under these.
    Covered(Vec<Cover<'a>>),
}

/// Where to touch `node`, one of `tree`'s nodes.
///
/// Its centre, when that shows and nothing is over it. Otherwise the
/// centre of the largest part of it that shows and that nothing is over,
/// and [`Touchable::Covered`] when there is no such part.
///
/// # Errors
///
/// As [`crate::resolve_to_norm_coord`]: an app frame or a node frame with
/// no area, and a centre outside the app frame.
pub fn touch_point<'a>(
    tree: &'a A11yNode,
    node: &A11yNode,
) -> Result<Touchable<'a>, HostResolveError> {
    reached(tree, node, Some(node))
}

/// [`touch_point`] of `node`, a part of `named` the touch is for: the one
/// field inside a wrapper that carries the name. A touch that lands in
/// `named` has landed, so nothing inside it is over `node`.
///
/// # Errors
///
/// As [`touch_point`].
pub fn touch_point_inside<'a>(
    tree: &'a A11yNode,
    named: &A11yNode,
    node: &A11yNode,
) -> Result<Touchable<'a>, HostResolveError> {
    reached(tree, node, Some(named))
}

/// [`touch_point`] of `node` as if its own window drew nothing over it: for
/// a touch the app itself may pass on from what lies there.
///
/// # Errors
///
/// As [`touch_point`].
pub fn touch_point_through_elements<'a>(
    tree: &'a A11yNode,
    node: &A11yNode,
) -> Result<Touchable<'a>, HostResolveError> {
    reached(tree, node, None)
}

/// Where a touch reaches `node`. `named` is what the touch is for, and
/// without it what `node`'s own window draws over it is left out.
fn reached<'a>(
    tree: &'a A11yNode,
    node: &A11yNode,
    named: Option<&A11yNode>,
) -> Result<Touchable<'a>, HostResolveError> {
    let frame = tree.bounds;
    if frame.w <= 0.0 || frame.h <= 0.0 {
        return Err(HostResolveError::UnknownAppFrame);
    }
    let b = node.bounds;
    if b.w <= 0.0 || b.h <= 0.0 {
        return Err(HostResolveError::EmptyMatchedFrame);
    }
    // the middle of what its scrolling container shows: a chip at the end
    // of a row that runs past the screen's edge has the middle of its whole
    // frame off the screen
    let cut = node.visible_bounds.unwrap_or(b);
    let (cx, cy) = (cut.x + cut.w / 2.0, cut.y + cut.h / 2.0);
    let (nx, ny) = (cx / frame.w, cy / frame.h);
    if nx <= 0.0 || nx >= 1.0 || ny <= 0.0 || ny >= 1.0 {
        return Err(HostResolveError::CentroidOutOfFrame { nx, ny });
    }
    let Some(shows) = intersect(cut, frame) else {
        return Err(HostResolveError::EmptyMatchedFrame);
    };
    let covers = covers_of(tree, node, named, shows);
    if contains(shows, cx, cy) && !covers.iter().any(|c| contains(c.rect, cx, cy)) {
        return Ok(Touchable::At(nx, ny));
    }
    let mut left = vec![shows];
    for c in &covers {
        left = left.into_iter().flat_map(|p| subtract(p, c.rect)).collect();
    }
    let Some(best) = left
        .into_iter()
        .max_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
    else {
        return Ok(Touchable::Covered(covers));
    };
    Ok(Touchable::At(
        (best.x + best.w / 2.0) / frame.w,
        (best.y + best.h / 2.0) / frame.h,
    ))
}

/// Everything over `shows` that takes the touches there.
///
/// A window higher in the stack than the one holding `node`, where it
/// takes touches, when both say where they stand; the keyboard (its
/// whole extent, the row above its keys included) or the status bar where
/// the tree carries them as elements rather than as windows, unless `node`
/// is inside them; and what its own window draws over it (see
/// [`DrawnOver`]).
fn covers_of<'a>(
    tree: &'a A11yNode,
    node: &A11yNode,
    named: Option<&A11yNode>,
    shows: Rect,
) -> Vec<Cover<'a>> {
    let mut covers = Vec::new();
    let own = tree
        .children
        .iter()
        .find(|w| w.window.is_some() && holds(w, node))
        .and_then(|w| w.window.as_ref())
        .and_then(|i| i.layer);
    if let Some(own) = own {
        for w in &tree.children {
            // Where it takes touches, not its bounds: the keyboard's window
            // spans the screen and takes touches only on the keys, and in
            // handwriting mode on two pieces with the app's screen between.
            if let Some(info) = &w.window
                && info.layer.is_some_and(|l| l > own)
            {
                for rect in info
                    .takes_touches()
                    .into_iter()
                    .filter_map(|t| intersect(t, shows))
                {
                    covers.push(Cover {
                        rect,
                        what: Covering::Window(info),
                    });
                }
            }
        }
    }
    let mut stack = vec![tree];
    while let Some(n) = stack.pop() {
        // the keyboard reaches past its keys, over the row drawn above them
        let (over, what) = if is_keyboard(n) {
            (keyboard_extent(tree, n), Some(Covering::Keyboard))
        } else if n.raw_type == "statusBar" {
            (n, Some(Covering::StatusBar))
        } else {
            (n, None)
        };
        match what {
            // A window is judged by its layer above, not by what it is.
            Some(what) if n.window.is_none() && !holds(over, node) => {
                if let Some(rect) = intersect(over.bounds, shows) {
                    covers.push(Cover { rect, what });
                }
            }
            _ => stack.extend(n.children.iter()),
        }
    }
    if let Some(named) = named {
        let over = DrawnOver {
            named: KnownBy::node(named),
            node,
            shows,
        };
        over.look(tree, false, &mut covers);
    }
    covers
}

/// What is drawn over `node` in its own window and takes touches, less what
/// is `named` itself by the rule that judges a landing ([`same_element`]).
struct DrawnOver<'n> {
    named: KnownBy<'n>,
    node: &'n A11yNode,
    /// the part of `node` that shows
    shows: Rect,
}

impl DrawnOver<'_> {
    /// Adds the covers of `node` under `n`; answers whether `node` is `n` or
    /// under it. `landed` says a node above `n` is the target by the rule,
    /// and then every touch under `n` lands in it.
    ///
    /// A drawing order compares children of one parent. So on the way down to
    /// `node`, each node passed is compared with its own siblings: what a
    /// later sibling holds is drawn over what an earlier one holds, however
    /// deep either is.
    fn look<'a>(&self, n: &'a A11yNode, landed: bool, covers: &mut Vec<Cover<'a>>) -> bool {
        if std::ptr::eq(n, self.node) {
            return true;
        }
        let landed = landed || self.is_the_target(n);
        let Some(on_the_way) = n.children.iter().find(|c| self.look(c, landed, covers)) else {
            return false;
        };
        if let Some(own) = on_the_way.drawing_order
            && !landed
        {
            for later in &n.children {
                if later.drawing_order.is_some_and(|order| order > own) {
                    self.take_touches(later, covers);
                }
            }
        }
        true
    }

    fn is_the_target(&self, n: &A11yNode) -> bool {
        same_element(self.named, KnownBy::node(n))
    }

    /// Adds each part where `n` or a node under it takes touches, leaving
    /// out one that lies inside a cover already named.
    fn take_touches<'a>(&self, n: &'a A11yNode, covers: &mut Vec<Cover<'a>>) {
        if self.is_the_target(n) {
            return;
        }
        if n.takes_touches == Some(true)
            && let Some(rect) = intersect(n.visible_bounds.unwrap_or(n.bounds), self.shows)
            && !covers.iter().any(|c| subtract(rect, c.rect).is_empty())
        {
            covers.push(Cover {
                rect,
                what: Covering::Element(n),
            });
        }
        for child in &n.children {
            self.take_touches(child, covers);
        }
    }
}

/// How much of the app's height, from its top, a status bar the tree
/// carries as an element covers: `0.0` when there is none across the top.
///
/// A box partly under it is reached by a touch only below it, and on a
/// watch not even there: a row half under the clock took no tap anywhere
/// (watchOS 27.2), so a scroll that stops on it has not brought it in.
#[must_use]
pub fn status_bar_share(tree: &A11yNode) -> f64 {
    let f = tree.bounds;
    if f.h <= 0.0 {
        return 0.0;
    }
    let mut bottom = f.y;
    let mut stack = vec![tree];
    while let Some(n) = stack.pop() {
        if n.raw_type == "statusBar" {
            let b = n.bounds;
            // across the top: from the frame's top edge, its whole width
            if (b.y - f.y).abs() <= 1.0 && b.w >= f.w * 0.9 {
                bottom = bottom.max(b.y + b.h);
            }
            continue;
        }
        stack.extend(n.children.iter());
    }
    ((bottom - f.y) / f.h).clamp(0.0, 1.0)
}

/// Whether `node` is `n` or under it — by identity: two nodes can share
/// every field.
fn holds(n: &A11yNode, node: &A11yNode) -> bool {
    std::ptr::eq(n, node) || n.children.iter().any(|c| holds(c, node))
}

fn contains(r: Rect, x: f64, y: f64) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let w = (a.x + a.w).min(b.x + b.w) - x;
    let h = (a.y + a.h).min(b.y + b.h) - y;
    (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
}

/// `r` less `c`: up to four rectangles, the bands above and below `c`
/// across the whole of `r`, and those left and right of it in between.
fn subtract(r: Rect, c: Rect) -> Vec<Rect> {
    let Some(i) = intersect(r, c) else {
        return vec![r];
    };
    let bands = [
        Rect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: i.y - r.y,
        },
        Rect {
            x: r.x,
            y: i.y + i.h,
            w: r.w,
            h: r.y + r.h - (i.y + i.h),
        },
        Rect {
            x: r.x,
            y: i.y,
            w: i.x - r.x,
            h: i.h,
        },
        Rect {
            x: i.x + i.w,
            y: i.y,
            w: r.x + r.w - (i.x + i.w),
            h: i.h,
        },
    ];
    bands
        .into_iter()
        .filter(|b| b.w > 0.0 && b.h > 0.0)
        .collect()
}
