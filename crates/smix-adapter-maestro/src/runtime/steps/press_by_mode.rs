//! A tap sent the way the step names: by the runner's own element (`xcui`)
//! or through its daemon. Neither looks at what is over the element before
//! it presses, nor waits for it to hold still, so the host does, and an
//! `optional` tap is not sent at an element it could not have reached.

use crate::runtime::*;
use smix_driver::poll::Budget;

/// Where a tap goes.
#[derive(Clone, Copy)]
pub(crate) enum By<'s> {
    /// The runner's `/tap-by-id`.
    Id(&'s str),
    /// The runner's `/tap`, through its daemon.
    Daemon,
}

/// How an element stands before a touch.
struct Stands {
    there: bool,
    /// it takes touches and is where it was a moment ago; so too when that
    /// was not read, for the tap that follows answers for it
    ready: bool,
    /// what would keep a touch off
    kept_off: Option<Untouched>,
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// One look at `selector`'s element. A sheet sliding in moves its
    /// buttons, and a tap computed from one frame lands where the button
    /// was, so its place is read twice.
    async fn stands(&self, selector: &Selector) -> Stands {
        let read = |tree: smix_sdk::A11yNode| {
            smix_selector_resolver::resolve_selector(&tree, selector).map(|n| {
                let over = smix_driver::what_keeps_a_touch_off(&tree, selector);
                (n.hittable != Some(false), n.bounds, over)
            })
        };
        let stands = |there, ready, kept_off| Stands {
            there,
            ready,
            kept_off,
        };
        let (reachable, at, over) = match self.app.tree().await.map(read) {
            Err(_) => return stands(true, true, None),
            Ok(None) => return stands(false, true, None),
            Ok(Some(first)) => first,
        };
        if !reachable {
            return stands(true, false, over);
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
        match self.app.tree().await.map(read) {
            Ok(Some((true, again, over))) if again == at => stands(true, true, over),
            Ok(Some((true, _, _))) => stands(true, false, Some(WhyUntouched::StillMoving.into())),
            Ok(Some((false, _, over))) => stands(true, false, over),
            _ => stands(true, true, over),
        }
    }

    /// Tap `selector`'s element by `by`, looked for for `look_for`. It waits
    /// while something covers the element or it moves: a tap sent through a
    /// transition was answered ok and the app saw nothing. At the bound's end
    /// an `optional` tap is refused then, and another is sent all the same.
    pub(crate) async fn press_by(
        &self,
        by: By<'_>,
        selector: &Selector,
        optional: bool,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let ios = !matches!(self.app.platform(), smix_driver::Platform::Android);
        let budget = Budget::new(look_for);
        loop {
            let look = budget.look();
            let stands = self.stands(selector).await;
            // the iOS runner brings an element onto the screen itself and
            // asks XCUITest whether a touch reaches it
            let kept_off = stands.kept_off.filter(|u| {
                optional && !(ios && matches!(by, By::Id(_)) && u.why != WhyUntouched::StillMoving)
            });
            if (!stands.ready || kept_off.is_some()) && !budget.spent_by(look) {
                tokio::time::sleep(budget.pause_within()).await;
                continue;
            }
            if let Some(why) = kept_off {
                return Err(not_sent(selector, why));
            }
            // the runner looks for what is left of the bound, except where
            // it would press an element that came meanwhile unjudged
            let judged_here = optional && !(ios && matches!(by, By::Id(_)));
            let left = if judged_here && !stands.there {
                Duration::ZERO
            } else {
                budget.left()
            };
            let done = match by {
                By::Id(id) => self.app.tap_xcui(id, left).await,
                By::Daemon => {
                    let mode = smix_sdk::TapMode::DaemonProxySynthesize;
                    self.app.tap_with_mode(selector, mode, left).await
                }
            };
            match done {
                Err(e)
                    if (e.code == FailureCode::ElementNotFound || e.read_no_app())
                        && !budget.spent_by(look) =>
                {
                    tokio::time::sleep(budget.pause_within()).await;
                }
                other => return other,
            }
        }
    }
}

/// An optional tap that was held back.
fn not_sent(selector: &Selector, why: Untouched) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::NotVisible),
        message: format!(
            "{}: no touch was sent ({})",
            smix_sdk::describe_selector(selector),
            why.why.as_str()
        ),
        selector: Some(selector.clone()),
        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
    })
    .sent_no_touch(why)
}
