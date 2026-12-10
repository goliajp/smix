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
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::{Aimed, HitElement, poll};

/// How long a tap keeps aiming again at a target that keeps leaving.
const AIM_AGAIN_FOR: Duration = Duration::from_millis(5000);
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
/// again, until a look begun after [`AIM_AGAIN_FOR`] still finds it gone.
///
/// A consumer's player took its "go live" pill away by itself between the
/// aim and the touch; the touch went to the overlay under it, and the tap
/// was reported missed after the fact. A touch is no longer sent at a
/// point the target has already left.
pub(crate) async fn touch_where_aimed<A, AF, T, TF, X, XF>(
    selector: &Selector,
    mut aim: A,
    mut touch: T,
    transport: X,
) -> Result<(Aimed, TapAtCoordResult), ExpectationFailure>
where
    X: Fn(RunnerTransportError) -> XF,
    XF: Future<Output = ExpectationFailure>,
    A: FnMut() -> AF,
    AF: Future<Output = Result<Aimed, ExpectationFailure>>,
    T: FnMut(f64, f64, smix_runner_wire::TreeReader, Option<TapTarget>) -> TF,
    TF: Future<Output = Result<TapAtCoordResult, RunnerTransportError>>,
{
    let budget = poll::Budget::new(AIM_AGAIN_FOR);
    loop {
        let look = budget.look();
        let aimed = aim().await?;
        let (nx, ny, target, reader) = &aimed;
        match crate::phases::time(
            "touch",
            touch(*nx, *ny, *reader, target.as_ref().map(tap_target)),
        )
        .await
        {
            Ok(landed) => return Ok((aimed, landed)),
            Err(e) => {
                // a target that left, one under a toast and one still on its
                // way in all come back in a moment as often as not: aim again
                let refusal = if let Some(saw) = target_gone_before_touch(&e) {
                    Refusal::Gone(saw)
                } else if let Some(saw) = target_covered_before_touch(&e) {
                    Refusal::Covered(saw)
                } else if let Some(saw) = target_moved_before_touch(&e) {
                    Refusal::Moved(saw)
                } else if let Some(space) = coordinate_space_refused(&e) {
                    return Err(crate::ios_space::spaces_refusal(&space));
                } else {
                    return Err(transport(e).await);
                };
                if budget.spent_by(look) {
                    return Err(match refusal {
                        Refusal::Gone(saw) => gone(selector, target.as_ref(), &saw),
                        Refusal::Covered(saw) => under(selector, target.as_ref(), &saw),
                        Refusal::Moved(saw) => moving(selector, &saw),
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

/// The runner found the target somewhere other than where the tree had it,
/// every time, until the time to aim again ran out: it never held still.
fn moving(selector: &Selector, saw: &str) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::Timeout),
        message: format!(
            "{} kept moving: each time it was aimed at, it had moved by the moment before \
             the touch, for {} s; nothing was touched. Last: {saw}",
            smix_selector::describe_selector(selector),
            AIM_AGAIN_FOR.as_secs()
        ),
        selector: Some(selector.clone()),
        hint: Some("wait for what moves it to finish first".to_string()),
        ..FailureInit::caused_by(smix_error::Cause::App)
    })
}

fn gone(selector: &Selector, target: Option<&HitElement>, saw: &str) -> ExpectationFailure {
    let what = target.map_or_else(
        || smix_selector::describe_selector(selector),
        crate::landing::describe_hit,
    );
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!(
            "{what} was found each time it was aimed at and had left the point by the \
             time the touch would have gone in, for {} s; nothing was touched. Under \
             the point the runner found: {saw}",
            AIM_AGAIN_FOR.as_secs()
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
}

fn under(selector: &Selector, target: Option<&HitElement>, saw: &str) -> ExpectationFailure {
    let what = target.map_or_else(
        || smix_selector::describe_selector(selector),
        crate::landing::describe_hit,
    );
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::NotVisible),
        message: format!(
            "{what} is on the screen and something drawn over it would take a touch at \
             every part of it the runner tried, for {} s; nothing was touched. What would \
             take it: {saw}",
            AIM_AGAIN_FOR.as_secs()
        ),
        selector: Some(selector.clone()),
        hint: Some(
            "dismiss or wait out what is in front of it (a toast, a banner, a sheet) before \
             tapping it"
                .to_string(),
        ),
        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::TreeReader;
    use std::cell::{Cell, RefCell};

    fn aimed() -> Aimed {
        (
            0.5,
            0.5,
            Some(HitElement {
                identifier: "btn_go_live".into(),
                label: "GO LIVE".into(),
                frame: (41.0, 942.0, 171.0, 126.0),
                behind: false,
            }),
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
            || {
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
            || async { Ok(aimed()) },
            |_, _, _, _| async { Err(gone_error()) },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a target gone at every touch was reported touched");
        assert_eq!(e.code, FailureCode::ElementNotFound);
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
            || async { Ok(aimed()) },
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
        assert!(e.message.contains("nothing was touched"), "{}", e.message);
        assert!(
            e.message.contains("toast_close"),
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
            || {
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
            || async { Ok(aimed()) },
            |_, _, _, _| async { Err(moved_error()) },
            |e| std::future::ready(failed(e)),
        )
        .await
        .expect_err("a target moving at every touch was reported touched");
        assert_eq!(e.code, FailureCode::Timeout);
        assert!(
            e.message.contains("kept moving") && e.message.contains("(41,982"),
            "{}",
            e.message
        );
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
            || async { Ok(aimed()) },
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
            || async { Ok(aimed()) },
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
