//! Scroll until a selector's target is far enough into view — the one
//! loop every caller shares.
//!
//! There were three: the iOS driver's, the Android driver's, and the
//! flow adapter's OCR variant. Each had its own idea of when to stop, and
//! the Android one stopped as soon as the target was anywhere in the
//! tree — which, with a semantics tree that reports layout rather than
//! what is on screen, is at once, before any swipe, with the target's
//! middle below the edge. Whether to stop is now one pure answer
//! ([`smix_host_coord_resolver::verdict`]); what differs between callers
//! is only how they look, and looking is a trait.

use async_trait::async_trait;
use smix_error::FailureCode;
use smix_host_coord_resolver::{
    HostResolveError, NormBox, Reach, Verdict, norm_box, verdict, visible_share,
};
use smix_input::SwipeDirection;
use smix_screen::{ScreenFacts, screen_facts};
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_selector_resolver::{ResolverContext, resolve_selector_compiled};
use std::time::Duration;

use crate::{Driver, OCR_RECOGNITION_LEVEL, ocr_locales};

/// What a scroll-until-visible asks for, and how long it may take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollUntil {
    /// When the target counts as reached.
    pub reach: Reach,
    /// How long to keep swiping. The only limit: a second, swipe-count
    /// limit would be a second stopping rule.
    pub timeout: Duration,
}

/// How long to wait before looking again at a target that is in place
/// but has not stopped moving. Long enough that two looks straddle a
/// frame, short enough to cost nothing on a list that is already still.
const SETTLE_INTERVAL: Duration = Duration::from_millis(150);

/// The longest a scroll waits, after one swipe, for the screen to stop
/// moving before it judges anyway. A screen with an auto-advancing
/// carousel never stops, and it must still be scrollable.
const SETTLE_LIMIT: Duration = Duration::from_millis(2_000);

/// Two readings of the same box, near enough that the content is not
/// moving. A thousandth of the frame is under two pixels on any screen
/// there is.
fn same_place(a: NormBox, b: NormBox) -> bool {
    const TOLERANCE: f64 = 1e-3;
    (a.x - b.x).abs() < TOLERANCE
        && (a.y - b.y).abs() < TOLERANCE
        && (a.w - b.w).abs() < TOLERANCE
        && (a.h - b.h).abs() < TOLERANCE
}

/// maestro's `DEFAULT_TIMEOUT_IN_MILLIS` for `scrollUntilVisible`.
pub const DEFAULT_SCROLL_TIMEOUT: Duration = Duration::from_millis(20_000);

impl Default for ScrollUntil {
    fn default() -> Self {
        ScrollUntil {
            reach: Reach::default(),
            timeout: DEFAULT_SCROLL_TIMEOUT,
        }
    }
}

/// Swipe `direction` until `selector`'s target is reached, per `until`.
///
/// One look is the accessibility (or semantics) tree first, then each
/// `ocrText` the selector names, in order. A tree match counts only
/// once the driver confirms it is on screen now
/// ([`Driver::confirm_on_screen`]).
///
/// # Errors
///
/// `ElementNotFound` when the timeout passes first — the message says
/// how many swipes were made and how much of the target the last look
/// saw. Anything a look or a swipe fails with, unchanged.
pub async fn scroll_until(
    driver: &dyn Driver,
    selector: &Selector,
    direction: SwipeDirection,
    until: &ScrollUntil,
) -> Result<(), ExpectationFailure> {
    // Compiled once rather than on every look, and a pattern that does
    // not compile fails now: otherwise it matches nothing and the scroll
    // swipes out its whole timeout before saying it saw nothing.
    let Some(ctx) = ResolverContext::new(selector) else {
        return Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: format!(
                "scroll({}, '{}'): selector pattern failed to compile",
                describe_selector(selector),
                direction
            ),
            selector: Some(selector.clone()),
            hint: Some(
                "regex Pattern compile error — check selector syntax (unbalanced bracket / invalid escape / etc.)"
                    .into(),
            ),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }));
    };
    let mut eyes = DriverEyes {
        driver,
        selector,
        ctx,
    };
    run(&mut eyes, selector, direction, until).await
}

/// One look at the screen.
pub(crate) struct Look {
    /// The target's box, when it is seen at all.
    pub seen: Option<NormBox>,
    /// What was on screen, for the failure a timeout produces.
    pub visible: ScreenFacts,
    /// Where everything on screen is, as one number — equal between two
    /// looks when nothing has moved. Text is left out: a clock ticking is
    /// not content gliding.
    pub layout: u64,
    /// How much of the screen's height a status bar covers from the top
    /// ([`smix_host_coord_resolver::status_bar_share`]).
    pub bar: f64,
}

/// `b` as a share of the part of the screen below a status bar covering
/// `bar` of it: what a touch can reach.
fn below_bar(b: NormBox, bar: f64) -> NormBox {
    let left = 1.0 - bar;
    NormBox {
        x: b.x,
        y: (b.y - bar) / left,
        w: b.w,
        h: b.h / left,
    }
}

/// [`Look::layout`] for `tree`: every node's box, to the pixel.
pub(crate) fn layout_of(tree: &smix_screen::A11yNode) -> u64 {
    use std::hash::{Hash, Hasher};
    fn walk(n: &smix_screen::A11yNode, h: &mut std::collections::hash_map::DefaultHasher) {
        for v in [n.bounds.x, n.bounds.y, n.bounds.w, n.bounds.h] {
            (v.round() as i64).hash(h);
        }
        n.children.len().hash(h);
        for c in &n.children {
            walk(c, h);
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    walk(tree, &mut h);
    h.finish()
}

#[async_trait]
pub(crate) trait Eyes: Send {
    async fn look(&mut self) -> Result<Look, ExpectationFailure>;
    async fn swipe(&mut self, direction: SwipeDirection) -> Result<(), ExpectationFailure>;
}

pub(crate) async fn run<E: Eyes>(
    eyes: &mut E,
    selector: &Selector,
    direction: SwipeDirection,
    until: &ScrollUntil,
) -> Result<(), ExpectationFailure> {
    let budget = crate::poll::Budget::new(until.timeout);
    let mut swipes = 0u32;
    let mut recentered = 0u32;
    let mut previous: Option<NormBox> = None;
    // where the target was on the last look before the latest swipe
    let mut before_swipe: Option<NormBox> = None;
    // Set by a swipe, cleared by two looks that agree on the layout. A
    // swipe leaves the content gliding, and a look taken mid-glide judged
    // a target that had not finished arriving as short of the mark, so
    // the next swipe went out on top of the glide and carried the target
    // past the whole stretch where it was wholly in view — a 379-point
    // card on an 874-point screen was never stopped on, in 35 swipes.
    let mut settling: Option<u64> = None;
    let mut settle_began: Option<tokio::time::Instant> = None;
    let mut looked = Looked::default();
    loop {
        let began = budget.look();
        let look_began = tokio::time::Instant::now();
        let look = eyes.look().await?;
        looked.add(look_began.elapsed());
        if let Some(since) = settle_began {
            let steady = settling == Some(look.layout);
            // Out of time, this look is judged as it is: a first look after
            // a swipe has nothing to be compared with, and calling it
            // "still moving" would be a claim no second look made.
            if !steady && since.elapsed() < SETTLE_LIMIT && !budget.spent_by(began) {
                settling = Some(look.layout);
                previous = look.seen;
                tokio::time::sleep(SETTLE_INTERVAL).await;
                continue;
            }
            settle_began = None;
            settling = None;
        }
        // In place, but not where it was a moment ago: the content is
        // still gliding. A swipe leaves a list moving, and a tap sent
        // into the glide is spent stopping it rather than pressing what
        // it landed on — measured on the Compose fixture, where the tap
        // reported success and the row's own label never changed.
        let last = match look.seen {
            None => Last::NotSeen,
            Some(b) => match verdict(below_bar(b, look.bar), &until.reach, direction, recentered) {
                Verdict::Reached => match previous {
                    Some(p) if same_place(p, b) => return Ok(()),
                    Some(_) => Last::Moving,
                    None => Last::SeenOnce,
                },
                Verdict::Recenter => {
                    recentered += 1;
                    Last::Short(visible_share(b))
                }
                // Short only for the status bar over it, and the swipe
                // before this look did not move it: the screen goes no
                // further, and this is as far in as it comes.
                Verdict::Short { .. }
                    if before_swipe.is_some_and(|p| same_place(p, b))
                        && verdict(b, &until.reach, direction, recentered) == Verdict::Reached =>
                {
                    return Ok(());
                }
                Verdict::Short { share } => Last::Short(share),
            },
        };
        previous = look.seen;
        if budget.spent_by(began) {
            return Err(not_reached(
                selector,
                direction,
                until,
                swipes,
                budget.elapsed(),
                looked,
                last,
                look.visible,
            ));
        }
        let look_again = match last {
            // far enough in: look again rather than swipe it past
            Last::Moving | Last::SeenOnce => true,
            Last::NotSeen | Last::Short(_) => false,
        };
        if look_again {
            tokio::time::sleep(SETTLE_INTERVAL).await;
            continue;
        }
        before_swipe = look.seen;
        eyes.swipe(direction).await?;
        swipes += 1;
        // Where the target was before this swipe says nothing about whether
        // it has stopped after it: only looks taken since are compared.
        previous = None;
        settle_began = Some(tokio::time::Instant::now());
    }
}

/// What the latest look made of the target.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Last {
    NotSeen,
    /// In view, but less of it than asked for, or not yet centred.
    Short(f64),
    /// Far enough in, on the first look since the last swipe: nothing to
    /// compare it with yet.
    SeenOnce,
    /// Far enough in, and not where the look before found it.
    Moving,
}

/// How many looks a scroll took and how long they took between them —
/// on a loaded device a single look has taken six seconds, and a failure
/// that does not say so reads as a list that would not scroll.
#[derive(Clone, Copy, Debug, Default)]
struct Looked {
    count: u32,
    total: Duration,
}

impl Looked {
    fn add(&mut self, took: Duration) {
        self.count += 1;
        self.total += took;
    }
}

struct DriverEyes<'a> {
    driver: &'a dyn Driver,
    selector: &'a Selector,
    ctx: ResolverContext,
}

#[async_trait]
impl Eyes for DriverEyes<'_> {
    async fn look(&mut self) -> Result<Look, ExpectationFailure> {
        let tree = self.driver.tree(None).await?;
        let visible = screen_facts(&tree, 10);
        let layout = layout_of(&tree);
        let bar = smix_host_coord_resolver::status_bar_share(&tree);
        if let Some(node) = resolve_selector_compiled(&tree, self.selector, &self.ctx)
            && self.driver.confirm_on_screen(&[node]).await?
        {
            match norm_box(node.bounds, tree.bounds) {
                Ok(b) => {
                    return Ok(Look {
                        seen: Some(b),
                        visible,
                        layout,
                        bar,
                    });
                }
                // A node with no area is not on screen in any sense a
                // scroll can improve; keep looking.
                Err(HostResolveError::EmptyMatchedFrame) => {}
                Err(e) => {
                    return Err(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: format!("scroll: {e}"),
                        ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
                    }));
                }
            }
        }
        for (text, locales) in ocr_texts(self.selector) {
            if let Some(f) = self
                .driver
                .find_text_by_ocr(text, &ocr_locales(locales), OCR_RECOGNITION_LEVEL)
                .await?
            {
                let seen = NormBox {
                    x: f.nx,
                    y: f.ny,
                    w: f.w,
                    h: f.h,
                };
                return Ok(Look {
                    seen: Some(seen),
                    visible,
                    layout,
                    bar,
                });
            }
        }
        Ok(Look {
            seen: None,
            visible,
            layout,
            bar,
        })
    }

    async fn swipe(&mut self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
        self.driver.swipe_once(direction).await
    }
}

/// Every `ocrText` in `selector`, in the order a fallback chain names
/// them: the selector itself, or the members of its chain. A chain inside
/// a chain means the same as writing it out, so it is walked flat.
fn ocr_texts(selector: &Selector) -> Vec<(&str, &[String])> {
    match selector {
        Selector::Fallback { fallback } => fallback.iter().flat_map(ocr_texts).collect(),
        Selector::OcrText {
            ocr_text, locales, ..
        } => vec![(ocr_text.as_str(), locales.as_slice())],
        _ => Vec::new(),
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "The failure reports the selector, observed screen, elapsed time and final scroll state"
)] // one failure, built from everything the loop knew
fn not_reached(
    selector: &Selector,
    direction: SwipeDirection,
    until: &ScrollUntil,
    swipes: u32,
    spent: Duration,
    looked: Looked,
    last: Last,
    visible: ScreenFacts,
) -> ExpectationFailure {
    let last = match last {
        // In place, and not where the look before found it: the content
        // had not stopped, and a tap into it would be spent stopping it.
        Last::Moving => {
            "it was in view and still moving: the last two looks found it in different places".to_string()
        }
        Last::SeenOnce => {
            "the last look saw it in view once, after the limit, with no time left to look again and see it had stopped"
                .to_string()
        }
        Last::Short(share) => format!(
            "the last look saw {:.0}% of it, and {:.0}% was asked for",
            share * 100.0,
            until.reach.visibility * 100.0
        ),
        Last::NotSeen => "the last look did not see it".to_string(),
    };
    let each = looked.total.as_secs_f64() / f64::from(looked.count.max(1));
    let target = crate::miss_target::asked(selector);
    let suggestions =
        smix_selector_resolver::failure::suggestions_for(target.as_ref(), &visible.elements);
    ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: format!(
                "scroll({}, '{}'): not reached after {} swipes in {:.1} s (limit {:.1} s; {} looks at the screen, {:.1} s each); {last}",
                describe_selector(selector),
                direction,
                swipes,
                spent.as_secs_f64(),
                until.timeout.as_secs_f64(),
                looked.count,
                each,
            ),
            selector: Some(selector.clone()),
            suggestions,
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }
        .with_screen(visible),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_selector::Modifiers;

    /// Looks scripted in advance; the last one repeats.
    struct Scripted {
        looks: Vec<Result<Option<NormBox>, ExpectationFailure>>,
        swipes: u32,
        bar: f64,
    }

    #[async_trait]
    impl Eyes for Scripted {
        async fn look(&mut self) -> Result<Look, ExpectationFailure> {
            let next = if self.looks.len() > 1 {
                self.looks.remove(0)
            } else {
                self.looks[0].clone()
            };
            next.map(|seen| Look {
                seen,
                visible: ScreenFacts::default(),
                layout: layout_for(seen),
                bar: self.bar,
            })
        }
        async fn swipe(&mut self, _: SwipeDirection) -> Result<(), ExpectationFailure> {
            // A swipe takes time; with the clock paused this is what
            // moves it, so the timeout is reached in a test that does
            // not wait for it.
            tokio::time::sleep(Duration::from_millis(250)).await;
            self.swipes += 1;
            Ok(())
        }
    }

    /// Never finds the target; keeps the direction of every swipe.
    struct Blind {
        asked: Vec<SwipeDirection>,
    }

    #[async_trait]
    impl Eyes for Blind {
        async fn look(&mut self) -> Result<Look, ExpectationFailure> {
            Ok(Look {
                seen: None,
                visible: ScreenFacts::default(),
                layout: layout_for(None),
                bar: 0.0,
            })
        }
        async fn swipe(&mut self, direction: SwipeDirection) -> Result<(), ExpectationFailure> {
            tokio::time::sleep(Duration::from_millis(250)).await;
            self.asked.push(direction);
            Ok(())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn every_swipe_of_a_scroll_carries_the_direction_the_caller_gave() {
        // a scroll direction says where to look; the runner turns it into
        // the finger's move, so the word must reach it unchanged
        for direction in SwipeDirection::ALL {
            let mut eyes = Blind { asked: Vec::new() };
            let until = ScrollUntil {
                timeout: Duration::from_secs(2),
                ..ScrollUntil::default()
            };
            let r = run(&mut eyes, &sel(), direction, &until).await;
            assert!(r.is_err(), "nothing was ever seen");
            assert!(!eyes.asked.is_empty(), "the scroll never swiped");
            assert!(
                eyes.asked.iter().all(|d| *d == direction),
                "scroll {direction} swiped {:?}",
                eyes.asked
            );
        }
    }

    /// A first look that takes longer than the whole budget.
    struct SlowFirst {
        seen: NormBox,
        looks: u32,
    }

    #[async_trait]
    impl Eyes for SlowFirst {
        async fn look(&mut self) -> Result<Look, ExpectationFailure> {
            self.looks += 1;
            if self.looks == 1 {
                tokio::time::sleep(Duration::from_millis(1500)).await;
            }
            Ok(Look {
                seen: Some(self.seen),
                visible: ScreenFacts::default(),
                layout: layout_for(Some(self.seen)),
                bar: 0.0,
            })
        }
        async fn swipe(&mut self, _: SwipeDirection) -> Result<(), ExpectationFailure> {
            Ok(())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_look_begun_inside_the_budget_is_not_the_last_word() {
        // The target is wholly in from the start. The first look finds it
        // but takes longer than the budget; one sighting is not yet "held
        // still", and timing out there reported a target that the next
        // look would have found in place.
        let mut eyes = SlowFirst {
            seen: nb(0.4, 0.1),
            looks: 0,
        };
        let until = ScrollUntil {
            timeout: Duration::from_secs(1),
            ..ScrollUntil::default()
        };
        let r = run(&mut eyes, &sel(), SwipeDirection::Down, &until).await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(eyes.looks, 2);
    }

    /// Looks that each take `each`, the way a read of the screen does on
    /// a loaded machine; the scripted sightings run out into the last one.
    struct SlowLooks {
        each: Duration,
        seen: Vec<Option<NormBox>>,
        swipes: u32,
    }

    #[async_trait]
    impl Eyes for SlowLooks {
        async fn look(&mut self) -> Result<Look, ExpectationFailure> {
            tokio::time::sleep(self.each).await;
            let seen = if self.seen.len() > 1 {
                self.seen.remove(0)
            } else {
                self.seen[0]
            };
            Ok(Look {
                seen,
                visible: ScreenFacts::default(),
                layout: layout_for(seen),
                bar: 0.0,
            })
        }
        async fn swipe(&mut self, _: SwipeDirection) -> Result<(), ExpectationFailure> {
            tokio::time::sleep(Duration::from_millis(250)).await;
            self.swipes += 1;
            Ok(())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_seen_once_after_a_swipe_is_not_called_moving() {
        // Measured on a consumer's loaded machine: three swipes in twenty
        // seconds, a look after each. The target came in on the look that
        // began after the limit, and the failure said it had been "still
        // moving on every look" — it had been compared with where it was
        // before the swipe that brought it in, and seen once.
        let mut eyes = SlowLooks {
            each: Duration::from_millis(6_500),
            seen: vec![None, None, None, Some(nb(0.4, 0.1))],
            swipes: 0,
        };
        let until = ScrollUntil {
            timeout: Duration::from_secs(20),
            ..ScrollUntil::default()
        };
        let f = run(&mut eyes, &sel(), SwipeDirection::Down, &until)
            .await
            .expect_err("the limit passed before a second look");
        assert_eq!(eyes.swipes, 3);
        assert!(!f.message.contains("still moving"), "{}", f.message);
        assert!(f.message.contains("saw it in view once"), "{}", f.message);
        // what the time went on, so the next report says why
        assert!(f.message.contains("4 looks"), "{}", f.message);
        assert!(f.message.contains("6.5 s each"), "{}", f.message);
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_seen_twice_in_one_place_after_a_swipe_is_reached() {
        let mut eyes = SlowLooks {
            each: Duration::from_secs(6),
            seen: vec![None, Some(nb(0.4, 0.1))],
            swipes: 0,
        };
        let r = run(
            &mut eyes,
            &sel(),
            SwipeDirection::Down,
            &ScrollUntil::default(),
        )
        .await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(eyes.swipes, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn where_a_target_was_before_a_swipe_does_not_confirm_it_after() {
        // The swipe moved nothing — the end of the list — and the target
        // is where it was. One look after the swipe is still one look.
        let mut eyes = SlowLooks {
            each: Duration::from_secs(3),
            seen: vec![Some(nb(0.95, 0.14)), Some(nb(0.4, 0.1))],
            swipes: 0,
        };
        let r = run(
            &mut eyes,
            &sel(),
            SwipeDirection::Down,
            &ScrollUntil::default(),
        )
        .await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(eyes.swipes, 1);
    }

    /// A scripted look's layout: the target's box is all that moves.
    fn layout_for(seen: Option<NormBox>) -> u64 {
        seen.map_or(0, |b| (b.y * 1e6) as u64 ^ ((b.h * 1e6) as u64) << 32)
    }

    fn sel() -> Selector {
        Selector::Id {
            id: "row-39".into(),
            modifiers: Modifiers::default(),
        }
    }

    fn nb(y: f64, h: f64) -> NormBox {
        NormBox {
            x: 0.0,
            y,
            w: 1.0,
            h,
        }
    }

    async fn go(
        looks: Vec<Result<Option<NormBox>, ExpectationFailure>>,
        until: ScrollUntil,
    ) -> (Result<(), ExpectationFailure>, u32) {
        go_under(looks, until, 0.0).await
    }

    async fn go_under(
        looks: Vec<Result<Option<NormBox>, ExpectationFailure>>,
        until: ScrollUntil,
        bar: f64,
    ) -> (Result<(), ExpectationFailure>, u32) {
        let mut eyes = Scripted {
            looks,
            swipes: 0,
            bar,
        };
        let r = run(&mut eyes, &sel(), SwipeDirection::Down, &until).await;
        (r, eyes.swipes)
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_partly_under_the_status_bar_is_swiped_on_until_it_clears() {
        // a watch: the clock covers the top 15%; the row stops a quarter
        // under it, and only the swipe after brings it out whole
        let (r, swipes) = go_under(
            vec![Ok(Some(nb(0.07, 0.22))), Ok(Some(nb(0.21, 0.22)))],
            ScrollUntil::default(),
            0.15,
        )
        .await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(swipes, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_the_screen_cannot_bring_past_the_status_bar_is_taken_as_far_as_it_goes() {
        // an edge-to-edge header that sits under the status bar at the top
        // of its list: a swipe does not move it, and that is the end
        let (r, swipes) =
            go_under(vec![Ok(Some(nb(0.0, 0.3)))], ScrollUntil::default(), 0.06).await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(swipes, 1);
    }

    /// A list with momentum: a swipe moves the content over the looks
    /// that follow it, and a swipe sent while it is still moving adds to
    /// what is left of the last one.
    struct Gliding {
        y: f64,
        h: f64,
        glide: Vec<f64>,
        swipes: u32,
    }

    #[async_trait]
    impl Eyes for Gliding {
        async fn look(&mut self) -> Result<Look, ExpectationFailure> {
            if !self.glide.is_empty() {
                self.y -= self.glide.remove(0);
            }
            let seen = (self.y < 1.0 && self.y + self.h > 0.0).then_some(nb(self.y, self.h));
            Ok(Look {
                seen,
                visible: ScreenFacts::default(),
                layout: (self.y * 1e6) as i64 as u64,
                bar: 0.0,
            })
        }
        async fn swipe(&mut self, _: SwipeDirection) -> Result<(), ExpectationFailure> {
            tokio::time::sleep(Duration::from_millis(250)).await;
            // measured on a consumer's list: a 0.4-screen swipe carried the
            // content 0.77 of a screen before it stopped
            let fling = [0.35, 0.25, 0.12, 0.05];
            for (i, step) in fling.iter().enumerate() {
                if i < self.glide.len() {
                    self.glide[i] += step;
                } else {
                    self.glide.push(*step);
                }
            }
            self.swipes += 1;
            Ok(())
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_is_judged_once_the_glide_that_brings_it_has_stopped() {
        // A 379-point card on an 874-point screen, starting below it. One
        // swipe glides it to 0.47, wholly in. Judged mid-glide at 0.89 it
        // read as short, the next swipe went out on top of the glide, and
        // the card went from partly below the screen to partly above it.
        let mut eyes = Gliding {
            y: 1.24,
            h: 0.43,
            glide: Vec::new(),
            swipes: 0,
        };
        let r = run(
            &mut eyes,
            &sel(),
            SwipeDirection::Down,
            &ScrollUntil::default(),
        )
        .await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(eyes.swipes, 1, "one swipe, then the glide was waited out");
        assert!(
            (eyes.y - 0.47).abs() < 1e-9,
            "stopped where the glide did: {}",
            eyes.y
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_partly_in_is_swiped_until_it_is_wholly_in() {
        let (r, swipes) = go(
            vec![Ok(Some(nb(0.95, 0.14))), Ok(Some(nb(0.6, 0.14)))],
            ScrollUntil::default(),
        )
        .await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(
            swipes, 1,
            "partly in is not reached; one swipe brings it in"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_never_seen_times_out_saying_how_many_swipes() {
        let until = ScrollUntil {
            timeout: Duration::from_secs(2),
            ..ScrollUntil::default()
        };
        let (r, swipes) = go(vec![Ok(None)], until).await;
        let f = r.expect_err("a target that never appears must fail");
        assert_eq!(f.code, FailureCode::ElementNotFound);
        // each swipe is followed by two looks that agree before the next
        assert!(swipes >= 4, "swiped for the whole timeout, got {swipes}");
        assert!(
            f.message.contains(&format!("{swipes} swipes")),
            "{}",
            f.message
        );
        assert!(f.message.contains("did not see it"), "{}", f.message);
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_stuck_part_way_says_how_much_was_seen() {
        let until = ScrollUntil {
            timeout: Duration::from_secs(1),
            ..ScrollUntil::default()
        };
        // 0.042 of 0.1 on screen: the last row of a list that ends there.
        let (r, _) = go(vec![Ok(Some(nb(0.958, 0.1)))], until).await;
        let f = r.expect_err("a target that never gets wholly in must fail");
        assert!(f.message.contains("saw 42% of it"), "{}", f.message);
        assert!(f.message.contains("100% was asked for"), "{}", f.message);
    }

    #[tokio::test(start_paused = true)]
    async fn center_element_gives_up_centring_after_four_swipes() {
        let until = ScrollUntil {
            reach: Reach {
                visibility: 1.0,
                center_element: true,
            },
            ..ScrollUntil::default()
        };
        // Wholly in, low on the screen, and it never moves: the end of a list.
        let (r, swipes) = go(vec![Ok(Some(nb(0.85, 0.1)))], until).await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(
            swipes, 5,
            "MAX_RECENTER + 1 recentring swipes, then the share rule"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_reached_target_that_is_still_moving_is_waited_out_rather_than_swiped_at() {
        // The swipe that brings the last row in leaves the list gliding.
        // A tap sent then is eaten stopping the glide, so the row is
        // reached only once it has stopped where it is.
        let (r, swipes) = go(
            vec![
                Ok(Some(nb(0.95, 0.14))),
                Ok(Some(nb(0.60, 0.14))),
                Ok(Some(nb(0.40, 0.14))),
                Ok(Some(nb(0.30, 0.14))),
                Ok(Some(nb(0.30, 0.14))),
            ],
            ScrollUntil::default(),
        )
        .await;
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(
            swipes, 1,
            "one swipe; the rest of the looks waited out the glide"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_that_never_settles_times_out_rather_than_reporting_it_reached() {
        let until = ScrollUntil {
            timeout: Duration::from_secs(2),
            ..ScrollUntil::default()
        };
        // Wholly in every look, and never twice in the same place.
        let looks: Vec<_> = (0..40)
            .map(|i| Ok(Some(nb(0.30 + f64::from(i % 2) * 0.01, 0.14))))
            .collect();
        let (r, _) = go(looks, until).await;
        let f = r.expect_err("a screen that never settles has not been reached");
        assert!(f.message.contains("still moving"), "{}", f.message);
    }

    #[tokio::test(start_paused = true)]
    async fn a_look_that_fails_fails_the_scroll_rather_than_reading_as_absent() {
        let broken = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "runner unreachable".into(),
            ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
        });
        let (r, swipes) = go(vec![Err(broken)], ScrollUntil::default()).await;
        let f = r.expect_err("a broken look is not an absent target");
        assert_eq!(f.code, FailureCode::DriverError);
        assert_eq!(swipes, 0);
    }

    #[test]
    fn ocr_texts_are_read_in_the_order_the_chain_names_them() {
        let chain = Selector::Fallback {
            fallback: vec![
                sel(),
                Selector::OcrText {
                    ocr_text: "Row 30".into(),
                    locales: vec![],
                    modifiers: Modifiers::default(),
                },
                Selector::OcrText {
                    ocr_text: "Row 31".into(),
                    locales: vec!["ja".into()],
                    modifiers: Modifiers::default(),
                },
            ],
        };
        let got: Vec<&str> = ocr_texts(&chain).into_iter().map(|(t, _)| t).collect();
        assert_eq!(got, vec!["Row 30", "Row 31"]);
        let nested = Selector::Fallback {
            fallback: vec![chain.clone()],
        };
        let got: Vec<&str> = ocr_texts(&nested).into_iter().map(|(t, _)| t).collect();
        assert_eq!(
            got,
            vec!["Row 30", "Row 31"],
            "a nested chain reads as written out"
        );
        assert!(ocr_texts(&sel()).is_empty());
    }
}
