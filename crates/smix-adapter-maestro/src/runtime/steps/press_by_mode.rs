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

/// How an element that is there stands before a touch.
struct Stands {
    /// it takes touches and is where it was a moment ago
    ready: bool,
    /// what would keep a touch off
    kept_off: Option<Untouched>,
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// One look at `selector`'s element; an error when it was not there, or
    /// the look was not read. A sheet sliding in moves its buttons, and a tap
    /// computed from one frame lands where the button was, so its place is
    /// read twice.
    async fn stands(&self, selector: &Selector) -> Result<Stands, ExpectationFailure> {
        let app = match self.app.platform() {
            smix_driver::Platform::Android => self.last_bundle.as_deref(),
            smix_driver::Platform::Ios => None,
        };
        let read = |tree: smix_sdk::A11yNode| {
            let node = smix_selector_resolver::resolve_selector(&tree, selector)
                .ok_or_else(|| smix_driver::absence::missed(app, &tree, selector))?;
            let over = smix_driver::what_keeps_a_touch_off(&tree, selector);
            Ok((node.hittable != Some(false), node.bounds, over))
        };
        let (reachable, at, over) = self.app.tree().await.and_then(read)?;
        if !reachable {
            return Ok(Stands {
                ready: false,
                kept_off: over,
            });
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
        let (reachable, again, over) = self.app.tree().await.and_then(read)?;
        let moved = reachable && again != at;
        Ok(Stands {
            ready: reachable && !moved,
            kept_off: if moved {
                Some(WhyUntouched::StillMoving.into())
            } else {
                over
            },
        })
    }

    /// Tap `selector`'s element by `by`, looked for for `look_for`. It waits
    /// while something covers the element or it moves: a tap sent through a
    /// transition was answered ok and the app saw nothing. At the bound's end
    /// a tap is sent all the same, but for an `optional` one, which is only
    /// ever sent at an element just seen where a touch reaches it.
    pub(crate) async fn press_by(
        &self,
        by: By<'_>,
        selector: &Selector,
        optional: bool,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        // the iOS runner brings an element onto the screen itself and asks
        // XCUITest whether a touch reaches it, and the host only sees it move
        let runner_judges =
            matches!(by, By::Id(_)) && matches!(self.app.platform(), smix_driver::Platform::Ios);
        let budget = Budget::new(look_for);
        loop {
            let look = budget.look();
            let stands = self.stands(selector).await;
            let ready = !matches!(&stands, Ok(Stands { ready: false, .. }));
            let held = match stands {
                _ if !optional => None,
                Err(unseen)
                    if runner_judges
                        && unseen
                            .untouched
                            .as_ref()
                            .is_some_and(|u| u.why == WhyUntouched::OffScreen) =>
                {
                    None
                }
                Err(unseen) => Some(unseen),
                Ok(Stands { kept_off, .. }) => kept_off
                    .filter(|u| !runner_judges || u.why == WhyUntouched::StillMoving)
                    .map(|why| not_sent(selector, why)),
            };
            if (!ready || held.is_some()) && !budget.spent_by(look) {
                tokio::time::sleep(budget.pause_within()).await;
                continue;
            }
            if let Some(held) = held {
                return Err(held);
            }
            // what the runner would find later has not been judged
            let one_look = optional && !runner_judges;
            let left = if one_look {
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
            // given what was left, the tap has looked until the bound itself,
            // but for one whose look failed before that
            let failed_early = matches!(&done, Err(e) if e.unread_looks.is_some());
            let spent = if one_look || failed_early {
                budget.spent_by(look)
            } else {
                budget.left().is_zero()
            };
            match done {
                // nothing was sent, and another look may find it
                Err(e)
                    if (e.code == FailureCode::ElementNotFound
                        || e.untouched.is_some()
                        || e.unread_looks.is_some())
                        && !spent =>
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
