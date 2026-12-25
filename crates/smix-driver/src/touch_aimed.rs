//! A touch sent with the element it is aimed at, aimed again when the
//! runner finds that element gone from under the point before the touch.

use std::future::Future;
use std::time::Duration;

use smix_error::FailureCode;
use smix_runner_client::{
    RunnerTransportError, TapTarget, coordinate_space_refused, target_covered_before_touch,
    target_gone_before_touch, target_moved_before_touch,
};
use smix_runner_wire::TapAtCoordResult;
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, Untouched, WhyUntouched};

use crate::landing::{describe_hit, identifiers_quoted};
use crate::{Aimed, HitElement, poll};

/// How long between two aims at a target that had left.
const AIM_AGAIN_AFTER: Duration = Duration::from_millis(100);

/// The target as the runner looks for it.
pub(crate) fn tap_target(h: &HitElement) -> TapTarget {
    TapTarget {
        identifier: h.identifier.clone(),
        label: h.label.clone(),
        frame: smix_screen::Rect {
            x: h.frame.0,
            y: h.frame.1,
            w: h.frame.2,
            h: h.frame.3,
        },
    }
}

/// Aim with `aim`, touch with `touch`; when the runner answers that the
/// target had left the point before the touch, nothing was touched — aim
/// again, until a look begun after `look_for` still finds it gone.
///
/// `look_for` is the most the whole tap looks for its target: each aim is
/// given what is left of it, so finding the target and aiming again at it
/// share one bound, and zero is one aim and one touch.
///
/// A consumer's player took its "go live" pill away by itself between the
/// aim and the touch; the touch went to the overlay under it, and the tap
/// was reported missed after the fact. A touch is no longer sent at a
/// point the target has already left.
pub(crate) async fn touch_where_aimed<A, AF, T, TF, X, XF>(
    selector: &Selector,
    look_for: Duration,
    mut aim: A,
    mut touch: T,
    transport: X,
) -> Result<(Aimed, TapAtCoordResult), ExpectationFailure>
where
    X: Fn(RunnerTransportError) -> XF,
    XF: Future<Output = ExpectationFailure>,
    A: FnMut(Duration) -> AF,
    AF: Future<Output = Result<Aimed, ExpectationFailure>>,
    T: FnMut(f64, f64, smix_runner_wire::TreeReader, Option<TapTarget>) -> TF,
    TF: Future<Output = Result<TapAtCoordResult, RunnerTransportError>>,
{
    let budget = poll::Budget::new(look_for);
    loop {
        let look = budget.look();
        let aimed = aim(look_for.saturating_sub(budget.elapsed())).await?;
        let (nx, ny, target, reader) = &aimed;
        match crate::phases::time("touch", touch(*nx, *ny, *reader, Some(tap_target(target)))).await
        {
            Ok(landed) => return Ok((aimed, landed)),
            Err(e) => {
                // a target that left, one under a toast and one still on its
                // way in all come back in a moment as often as not: aim again
                let refusal = if let Some(saw) = target_gone_before_touch(&e) {
                    Refusal::Gone(identifiers_quoted(&saw))
                } else if let Some(saw) = target_covered_before_touch(&e) {
                    Refusal::Covered(identifiers_quoted(&saw))
                } else if let Some(saw) = target_moved_before_touch(&e) {
                    Refusal::Moved(identifiers_quoted(&saw))
                } else if let Some(space) = coordinate_space_refused(&e) {
                    return Err(crate::ios_space::spaces_refusal(&space));
                } else {
                    return Err(transport(e).await);
                };
                if budget.spent_by(look) {
                    return Err(match refusal {
                        Refusal::Gone(saw) => gone(selector, target, &saw, look_for),
                        Refusal::Covered(saw) => under(selector, target, &saw, look_for),
                        Refusal::Moved(saw) => moving(selector, &saw, look_for),
                    });
                }
                // A target leaving answers at once; without a pause the
                // runner would be asked again as fast as it can answer.
                tokio::time::sleep(AIM_AGAIN_AFTER).await;
            }
        }
    }
}

/// Why the runner sent no touch.
enum Refusal {
    Gone(String),
    Covered(String),
    Moved(String),
}

/// How long the aiming went on, as the end of a sentence.
fn aimed_for(look_for: Duration) -> String {
    if look_for.is_zero() {
        "on the one look it was given".into()
    } else {
        format!("for {} ms", look_for.as_millis())
    }
}

/// The runner found the target somewhere other than where the tree had it,
/// every time, until the time to aim again ran out: it never held still.
fn moving(selector: &Selector, saw: &str, look_for: Duration) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::Timeout),
        message: format!(
            "{} kept moving: each time it was aimed at, it had moved by the moment before \
             the touch, {}; nothing was touched. Last: {saw}",
            smix_selector::describe_selector(selector),
            aimed_for(look_for)
        ),
        selector: Some(selector.clone()),
        hint: Some("wait for what moves it to finish first".to_string()),
        ..FailureInit::caused_by(smix_error::Cause::App)
    })
    .sent_no_touch(WhyUntouched::StillMoving)
}

fn gone(
    selector: &Selector,
    target: &HitElement,
    saw: &str,
    look_for: Duration,
) -> ExpectationFailure {
    let what = describe_hit(target);
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{what} was found each time it was aimed at and had left the point by the \
             time the touch would have gone in, {}; nothing was touched. Under \
             the point the runner found: {saw}",
            aimed_for(look_for)
        ),
        selector: Some(selector.clone()),
        hint: Some(
            "the element is taking itself away (a control that hides after a while, a \
             screen in transition) — tap it as soon as it appears rather than after a \
             wait, or wait for the screen it belongs to"
                .to_string(),
        ),
        ..FailureInit::caused_by(smix_error::Cause::App)
    })
    .sent_no_touch(WhyUntouched::NotThere)
}

fn under(
    selector: &Selector,
    target: &HitElement,
    saw: &str,
    look_for: Duration,
) -> ExpectationFailure {
    let what = describe_hit(target);
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::NotVisible),
        message: format!(
            "{what} is on the screen and something drawn over it would take a touch at \
             every part of it the runner tried, {}; nothing was touched. What would \
             take it: {saw}",
            aimed_for(look_for)
        ),
        selector: Some(selector.clone()),
        hint: Some(
            "dismiss or wait out what is in front of it (a toast, a banner, a sheet) before \
             tapping it"
                .to_string(),
        ),
        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
    })
    .sent_no_touch(Untouched::covered_by(saw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::TreeReader;
    use std::cell::{Cell, RefCell};

    /// A tap's usual bound.
    const AIM_FOR: Duration = Duration::from_millis(crate::TargetLook::USUAL_MS);

    fn aimed() -> Aimed {
        (
            0.5,
            0.5,
            HitElement {
                identifier: "btn_go_live".into(),
                label: "GO LIVE".into(),
                frame: (41.0, 942.0, 171.0, 126.0),
                behind: false,
            },
            TreeReader::Semantics,
        )
    }

    fn gone_error() -> RunnerTransportError {
        RunnerTransportError::NonSuccessStatus {
            endpoint: "/tap-at-norm-coord".into(),
            status: 409,
            body: r#"{"error":"target_gone_before_touch","saw":"id=overlay_detections"}"#.into(),
        }
    }

    fn failed(e: RunnerTransportError) -> ExpectationFailure {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!("transport: {e}"),
            ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
        })
    }

    fn selector() -> Selector {
        Selector::Id {
            id: "btn_go_live".into(),
            modifiers: smix_selector::Modifiers::default(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_gone_before_the_touch_is_aimed_at_again_and_then_touched() {
        let aims = Cell::new(0);
        let sent = RefCell::new(Vec::new());
        let (_, landed) = touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| {
                aims.set(aims.get() + 1);
                async { Ok(aimed()) }
            },
            |_, _, _, target| {
                sent.borrow_mut().push(target);
                let first = sent.borrow().len() == 1;
                async move {
                    if first {
                        Err(gone_error())
                    } else {
                        Ok(TapAtCoordResult::default())
                    }
                }
            },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect("the second touch went in");
        assert_eq!(aims.get(), 2, "it did not aim again after the target left");
        assert!(landed.chain.is_empty());
        let sent = sent.borrow();
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[0].as_ref().map(|t| t.identifier.as_str()),
            Some("btn_go_live"),
            "the runner was not told what the touch was aimed at"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_that_keeps_leaving_is_not_found_and_nothing_is_touched() {
        let e = touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| async { Ok(aimed()) },
            |_, _, _, _| async { Err(gone_error()) },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a target gone at every touch was reported touched");
        assert_eq!(e.code, FailureCode::ElementNotFound);
        assert_eq!(e.untouched, Some(WhyUntouched::NotThere.into()));
        assert!(e.message.contains("nothing was touched"), "{}", e.message);
        assert!(
            e.message.contains("overlay_detections"),
            "what was under the point is not named: {}",
            e.message
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_covered_everywhere_is_not_visible_and_the_cover_is_named() {
        let e = touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| async { Ok(aimed()) },
            |_, _, _, _| async {
                Err(RunnerTransportError::NonSuccessStatus {
                    endpoint: "/tap-at-norm-coord".into(),
                    status: 409,
                    body: r#"{"error":"target_covered_before_touch","saw":"id=toast_close < id=toast; it is drawn over id=btn_go_live"}"#.into(),
                })
            },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a target covered at every touch was reported touched");
        assert_eq!(e.code, FailureCode::NotVisible);
        assert!(
            e.untouched
                .is_some_and(|u| u.why == WhyUntouched::Covered && u.by.is_some())
        );
        assert!(e.message.contains("nothing was touched"), "{}", e.message);
        assert!(
            e.message
                .ends_with(r#"id="toast_close" < id="toast"; it is drawn over id="btn_go_live""#),
            "the cover is not named: {}",
            e.message
        );
    }

    fn moved_error() -> RunnerTransportError {
        RunnerTransportError::NonSuccessStatus {
            endpoint: "/tap-at-norm-coord".into(),
            status: 409,
            body: r#"{"error":"target_moved_before_touch","saw":"id=btn_go_live is at (41,982 171×126), not (41,942 171×126)"}"#.into(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_that_moved_since_the_reading_is_aimed_at_again_and_then_touched() {
        let aims = Cell::new(0);
        let touches = Cell::new(0);
        touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| {
                aims.set(aims.get() + 1);
                async { Ok(aimed()) }
            },
            |_, _, _, _| {
                touches.set(touches.get() + 1);
                let first = touches.get() == 1;
                async move {
                    if first {
                        Err(moved_error())
                    } else {
                        Ok(TapAtCoordResult::default())
                    }
                }
            },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect("the second touch went in");
        assert_eq!((aims.get(), touches.get()), (2, 2));
    }

    #[tokio::test(start_paused = true)]
    async fn a_target_that_never_holds_still_is_a_timeout_naming_where_it_went() {
        let e = touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| async { Ok(aimed()) },
            |_, _, _, _| async { Err(moved_error()) },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a target moving at every touch was reported touched");
        assert_eq!(e.code, FailureCode::Timeout);
        assert_eq!(e.untouched, Some(WhyUntouched::StillMoving.into()));
        assert!(
            e.message.contains("kept moving") && e.message.contains("(41,982"),
            "{}",
            e.message
        );
    }

    /// A target covered at every touch, with `look_for`: the failure, the
    /// look time each aim was given, and how long it took on the paused
    /// clock.
    async fn covered_for(look_for: Duration) -> (ExpectationFailure, Vec<Duration>, Duration) {
        let given = RefCell::new(Vec::new());
        let began = tokio::time::Instant::now();
        let e = touch_where_aimed(
            &selector(),
            look_for,
            |left| {
                given.borrow_mut().push(left);
                async { Ok(aimed()) }
            },
            |_, _, _, _| async {
                Err(RunnerTransportError::NonSuccessStatus {
                    endpoint: "/tap-at-norm-coord".into(),
                    status: 409,
                    body: r#"{"error":"target_covered_before_touch","saw":"id=toast"}"#.into(),
                })
            },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a covered target was reported touched");
        (e, given.into_inner(), began.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_bound_of_zero_aims_once_and_says_so() {
        let (e, given, took) = covered_for(Duration::ZERO).await;
        assert_eq!(given, vec![Duration::ZERO], "{}", e.message);
        assert_eq!(took, Duration::ZERO);
        assert!(
            e.message.contains("on the one look it was given"),
            "{}",
            e.message
        );
    }

    /// Finding and aiming again share the bound: each aim is given what is
    /// left of it, and the tap ends at the first look begun after it.
    #[tokio::test(start_paused = true)]
    async fn aiming_again_stops_at_the_bound_given_not_a_fixed_one() {
        for (ms, aims) in [(300u64, 4u32), (8000, 81)] {
            let look_for = Duration::from_millis(ms);
            let (e, given, took) = covered_for(look_for).await;
            assert_eq!(given.len(), aims as usize, "{ms} ms: {given:?}");
            assert_eq!(given[0], look_for);
            assert!(given.windows(2).all(|w| w[1] < w[0]), "{given:?}");
            assert_eq!((took, took), (look_for, AIM_AGAIN_AFTER * (aims - 1)));
            assert!(e.message.contains(&format!("for {ms} ms")), "{}", e.message);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_touch_the_runner_refused_as_read_in_another_space_is_a_mismatch() {
        let space = serde_json::json!({
            "appFrame": {"x": 0, "y": 0, "w": 874, "h": 402},
            "snapshotRootFrame": {"x": 0, "y": 0, "w": 874, "h": 402},
            "deviceOrientation": "landscapeLeft",
            "eventRecordOrientation": "portrait",
            "spacesAgree": false,
        });
        let body =
            serde_json::json!({"ok": false, "error": "coordinate_space_mismatch", "space": space});
        let e = touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| async { Ok(aimed()) },
            |_, _, _, _| {
                let body = body.to_string();
                async move {
                    Err(RunnerTransportError::NonSuccessStatus {
                        endpoint: "/tap-at-norm-coord".into(),
                        status: 409,
                        body,
                    })
                }
            },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a touch read in another space was reported sent");
        assert_eq!(e.code, FailureCode::CoordinateSpaceMismatch);
        assert!(e.message.contains("874x402"), "{}", e.message);
    }

    #[tokio::test(start_paused = true)]
    async fn any_other_runner_error_is_the_transport_s() {
        let e = touch_where_aimed(
            &selector(),
            AIM_FOR,
            |_| async { Ok(aimed()) },
            |_, _, _, _| async {
                Err(RunnerTransportError::NonSuccessStatus {
                    endpoint: "/tap-at-norm-coord".into(),
                    status: 500,
                    body: "boom".into(),
                })
            },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a 500 was taken for success");
        assert_eq!(e.code, FailureCode::DriverError);
    }
}
