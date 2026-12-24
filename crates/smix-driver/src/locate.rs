//! Where a selector is on the screen, for a gesture that needs a place
//! rather than an element: a long press at a point, the two ends of a drag.
//!
//! Every target of one gesture is read in the same pass, so a drag whose
//! second end arrives late is not held up by a first end that was there
//! all along, and both ends come from the same moment of the screen.

use std::time::Duration;

use async_trait::async_trait;
use smix_error::FailureCode;
use smix_runner_client::OcrFrame;
use smix_screen::A11yNode;
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, WhyUntouched};

mod tree;
use tree::{centre, tree_centre};
pub use tree::{locate_pinch_for, locate_tree_centre_for};

use crate::absence::Look;
use crate::poll::Budget;
use crate::{Driver, OCR_RECOGNITION_LEVEL, anchored, element_not_found, ocr_locales};

/// What a place is read through: a driver, or a flow's app.
#[async_trait]
pub trait Places: Send + Sync {
    /// The accessibility tree as it is now; on iOS a transport error is
    /// asked again for the transport retry window, as every tree read of
    /// a find is.
    async fn tree(&self) -> Result<A11yNode, ExpectationFailure>;
    /// Where text recognition reads `text`, if it does.
    async fn text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<OcrFrame>, ExpectationFailure>;
}

#[async_trait]
impl<D: Driver + ?Sized> Places for D {
    async fn tree(&self) -> Result<A11yNode, ExpectationFailure> {
        match self.as_ios_driver() {
            Some(ios) => ios.tree_with_retry(None).await,
            None => Driver::tree(self, None).await,
        }
    }
    async fn text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        self.find_text_by_ocr(text, &ocr_locales(locales), OCR_RECOGNITION_LEVEL)
            .await
    }
}

/// Which target was not there when the looking ended, and the failure for it.
#[derive(Debug)]
pub struct NotThere {
    /// Its index among the targets.
    pub which: usize,
    /// Whether the looking ended because the tree had no app frame, so
    /// nothing in it has a place.
    pub no_app_frame: bool,
    pub failure: ExpectationFailure,
}

impl NotThere {
    /// The failure for one end of a drag, `ends` being its two ends: the
    /// message begins `drag from` or `drag to` and the end's selector.
    #[must_use]
    pub fn as_drag_end(self, ends: [&Selector; 2]) -> ExpectationFailure {
        let end = if self.which == 0 { "from" } else { "to" };
        let mut failure = self.failure;
        failure.message = format!(
            "drag {end} {}: {}",
            describe_selector(ends[self.which]),
            failure.message
        );
        failure
    }
}

/// `target` as shares of the screen, looked for until `bound` is spent: a
/// point is itself, an `ocrText` the middle of the text it reads, an
/// anchor plus a shift the anchor's centre moved by it, anything else the
/// centre of the element it resolves to.
///
/// # Errors
///
/// `ElementNotFound` when nothing matches by the end — with what was on
/// screen at the last look; a fallback chain is refused, because one
/// place is wanted and a chain names several.
pub async fn locate_for<P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    bound: Duration,
) -> Result<(f64, f64), ExpectationFailure> {
    locate_all_for(p, [target], bound)
        .await
        .map(|[at]| at)
        .map_err(|e| e.failure)
}

/// Every target as shares of the screen, all read in the same pass; passes
/// repeat until `bound` is spent, zero being one pass. The tree is read at
/// most once a pass, and only when some target is read from it.
///
/// # Errors
///
/// [`NotThere`] for a fallback chain (before anything is read), for a read
/// that failed, for an anchored point off the screen (at once: waiting does
/// not move it on), and for the first target the last pass did not find.
pub async fn locate_all_for<P: Places + ?Sized, const N: usize>(
    p: &P,
    targets: [&Selector; N],
    bound: Duration,
) -> Result<[(f64, f64); N], NotThere> {
    locate_all(p, targets, bound, LocateAs::Gesture).await
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocateAs {
    Gesture,
    Pinch,
    TreeCentre,
}

async fn locate_all<P: Places + ?Sized, const N: usize>(
    p: &P,
    targets: [&Selector; N],
    bound: Duration,
    as_: LocateAs,
) -> Result<[(f64, f64); N], NotThere> {
    for (which, target) in targets.iter().enumerate() {
        if as_ != LocateAs::TreeCentre && matches!(target, Selector::Fallback { .. }) {
            return Err(NotThere {
                which,
                no_app_frame: false,
                failure: a_chain(target),
            });
        }
    }
    let budget = Budget::new(bound);
    loop {
        let look = budget.look();
        // known before the pass: a miss in the last pass is built from the
        // tree that pass read
        let last = budget.spent_by(look);
        let mut tree = None;
        let mut found = [None; N];
        let mut missed = None;
        for (which, target) in targets.iter().enumerate() {
            let placed = if as_ == LocateAs::TreeCentre {
                tree_centre(p, target, &mut tree, last).await
            } else {
                one(p, target, &mut tree, last).await
            };
            let no_app_frame = tree
                .as_ref()
                .is_some_and(|t| t.bounds.w <= 0.0 || t.bounds.h <= 0.0);
            match placed {
                Err(_) if no_app_frame && as_ == LocateAs::Pinch && !last => {}
                Err(failure) => {
                    return Err(NotThere {
                        which,
                        no_app_frame,
                        failure,
                    });
                }
                Ok(pass) => match pass {
                    Pass::At(at) => found[which] = Some(at),
                    Pass::NotYet => {}
                    Pass::Missed(failure) => {
                        missed.get_or_insert(NotThere {
                            which,
                            no_app_frame: false,
                            failure: *failure,
                        });
                    }
                },
            }
        }
        if let Some(not_there) = missed {
            return Err(not_there);
        }
        if found.iter().all(Option::is_some) {
            return Ok(found.map(|at| at.unwrap_or_default()));
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

/// What one pass read for one target.
enum Pass {
    At((f64, f64)),
    /// Not there, and the looking goes on.
    NotYet,
    /// Not there in the last pass, and why.
    Missed(Box<ExpectationFailure>),
}

fn missed(last: bool, why: impl FnOnce() -> ExpectationFailure) -> Pass {
    if last {
        Pass::Missed(Box::new(why()))
    } else {
        Pass::NotYet
    }
}

/// One target in one pass; `tree` is read the first time a target needs it.
async fn one<P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    tree: &mut Option<A11yNode>,
    last: bool,
) -> Result<Pass, ExpectationFailure> {
    Ok(match target {
        Selector::Point { nx, ny } => Pass::At((*nx, *ny)),
        Selector::OcrText {
            ocr_text, locales, ..
        } => match p.text_by_ocr(ocr_text, locales).await? {
            Some(frame) => Pass::At((frame.mid_x(), frame.mid_y())),
            None => missed(last, || {
                ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::ElementNotFound),
                    message: format!("OCR found no text matching \"{ocr_text}\" on screen"),
                    ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
                })
                .sent_no_touch(WhyUntouched::NotThere)
            }),
        },
        Selector::Fallback { .. } => return Err(a_chain(target)),
        Selector::AnchorRelative { anchor, dx, dy } => match centre(p, anchor, tree).await? {
            Ok(at) => Pass::At(anchored::point(at, *dx, *dy, target)?),
            // an anchor not found on a screen without the app is not known
            // to be absent
            Err(read) if last && matches!(Look::missing_from(read), Look::Unread(_)) => {
                Pass::Missed(Box::new(crate::absence::missed(None, read, anchor)))
            }
            Err(read) => missed(last, || no_anchor(read, target, anchor)),
        },
        Selector::Text { .. }
        | Selector::Id { .. }
        | Selector::Label { .. }
        | Selector::Role { .. }
        | Selector::Focused { .. }
        | Selector::Anchor { .. }
        | Selector::LocalizedText { .. } => match centre(p, target, tree).await? {
            Ok(at) => Pass::At(at),
            Err(read) => missed(last, || element_not_found(read, target)),
        },
    })
}

/// `read` gave no centre of `anchor`, the one `target` is placed from.
fn no_anchor(read: &A11yNode, target: &Selector, anchor: &Selector) -> ExpectationFailure {
    let why = crate::what_keeps_a_touch_off(read, anchor)
        .unwrap_or_else(|| WhyUntouched::NotThere.into());
    let (how, hint) = if why.why == WhyUntouched::OffScreen {
        let scroll = "the anchor is in the tree and off the screen: scroll it into view first";
        ("off the screen", Some(scroll.into()))
    } else {
        ("not found", None)
    };
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("anchor {how} ({})", describe_selector(anchor)),
        selector: Some(target.clone()),
        hint,
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    })
    .sent_no_touch(why)
}

fn a_chain(target: &Selector) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!(
            "{} is a fallback chain, and this needs one place: name one element or point",
            describe_selector(target)
        ),
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    })
}

#[cfg(test)]
#[path = "locate/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "locate/what_a_tree_places.rs"]
mod what_a_tree_places;
