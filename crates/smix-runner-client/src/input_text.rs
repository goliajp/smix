//! `POST /input-text` and how long it may take.
//!
//! Typing is paid for per character: an Android `input text` measured
//! 40–90 ms a character on an emulator at load 9, and a 120-character
//! fill took 11–15 s against a 15 s request timeout. So the wait is
//! derived from the text, and the runner is told the same budget, so
//! that it stops typing before the host stops listening rather than
//! finishing for nobody.

use std::time::Duration;

use serde::Serialize;

use smix_runner_wire::typed::{Tapped, TypedAsk};

use crate::paced_fill::ReadBounds;
use crate::typed_answer::{AskKeys, TypedAnswer, without_runner_text};
use crate::{HttpRunnerClient, RunnerTransportError};

mod timed;
pub(crate) use timed::{ANSWER_MARGIN, timed};

/// Every `/input-text` body: the text, the budget, how it goes in, and
/// the optional field target flattened in beside them.
#[derive(Serialize)]
struct Req<'a, F: Serialize> {
    text: &'a str,
    #[serde(rename = "budgetMs")]
    budget_ms: u64,
    method: Method,
    #[serde(flatten)]
    bounds: &'a ReadBounds,
    #[serde(flatten)]
    ask: AskKeys<'a>,
    #[serde(flatten)]
    field: F,
}

/// Typed through the keyboard (`input text`), or set on the field with
/// `ACTION_SET_TEXT`, which no keyboard sees.
#[derive(Clone, Copy, Serialize)]
enum Method {
    #[serde(rename = "type")]
    Type,
    #[serde(rename = "setText")]
    SetText,
}

#[derive(Serialize)]
struct Focused {}

#[derive(Serialize)]
struct InRect {
    #[serde(rename = "focusRect")]
    focus_rect: [f64; 4],
}

#[derive(Serialize)]
struct AtPoint {
    #[serde(rename = "focusNx")]
    focus_nx: f64,
    #[serde(rename = "focusNy")]
    focus_ny: f64,
}

/// Android uses status 500 for a missed chunk with a reading, and for
/// no focused field before any typing. Keep these two answers distinct.
fn failed_input(
    e: RunnerTransportError,
    secrets: Option<(&str, Option<&str>)>,
) -> Result<TypedAnswer, RunnerTransportError> {
    const NO_FOCUSED_FIELD: &str = "no_focused_field";
    if let RunnerTransportError::NonSuccessStatus {
        status: 500,
        body,
        endpoint,
    } = &e
        && endpoint == "/input-text"
        && let Ok(answer) = serde_json::from_str::<TypedAnswer>(body)
    {
        if answer.read() {
            return Ok(answer);
        }
        if answer.error.as_deref() == Some(NO_FOCUSED_FIELD)
            && let Some(mut message) = answer.message
        {
            if let Some((text, reads)) = secrets {
                for value in [Some(text), reads].into_iter().flatten() {
                    message = smix_error::mask_declared_secret(&message, value);
                }
            }
            return Err(RunnerTransportError::RefusedNaming {
                endpoint: endpoint.clone(),
                kind: NO_FOCUSED_FIELD.to_string(),
                saw: message,
            });
        }
    }
    Err(without_runner_text(e, secrets.is_some()))
}

/// A set the runner did not say it did was typed. A runner older than
/// the `method` field ignores it, types the text through the keyboard —
/// the one thing the caller asked to avoid — and answers as it always
/// has, so the answer's missing `method` is the only sign.
fn set_was_done(asked: Method, answered: Option<&str>) -> Result<(), RunnerTransportError> {
    match (asked, answered) {
        (Method::Type, _) | (Method::SetText, Some("setText")) => Ok(()),
        (Method::SetText, other) => Err(RunnerTransportError::MalformedBody {
            endpoint: "/input-text".into(),
            detail: format!(
                "asked to set the text, it answered method {other:?}, not \"setText\": a \
                 runner that predates `method` ignores it and types the text through the \
                 keyboard instead. Bring the runner up from this smix and set it again"
            ),
        }),
    }
}

impl HttpRunnerClient {
    /// `focus_waited` says the route's own wait already holds the focus
    /// bound (Android's `/input-text` has always waited that long for the
    /// focus), so it is not added again.
    async fn post_input_text<F: Serialize>(
        &self,
        text: &str,
        method: Method,
        field: F,
        bounds: &ReadBounds,
        ask: AskKeys<'_>,
        focus_waited: bool,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let secret = ask.secret();
        let per = ask.per_request();
        let secrets = secret.then_some((text, ask.expected()));
        let focus = if focus_waited {
            Duration::ZERO
        } else {
            ask.focus_bound()
        };
        let timed = timed(text, bounds, focus)?;
        let budget_ms = u64::try_from(timed.budget.as_millis()).unwrap_or(u64::MAX);
        let sent: Result<TypedAnswer, _> = self
            .json_post_within_recorded(
                "/input-text",
                &Req {
                    text,
                    budget_ms,
                    method,
                    bounds,
                    ask,
                    field,
                },
                None,
                timed.wait,
                per,
            )
            .await;
        let answer = match sent {
            Ok(answer) => answer,
            Err(e) => return failed_input(e, secrets),
        };
        if answer.ok == Some(true) {
            set_was_done(method, answer.method.as_deref())?;
        }
        Ok(answer)
    }

    /// `POST /input-text` — type text into currently-focused
    /// input. Caller must tap to focus the field first (AndroidDriver
    /// orchestrates). Android-specific.
    ///
    /// `tapped` names what the caller tapped: the runner then checks the
    /// focus is in it, for up to the focus bound sent beside it.
    pub async fn input_text(
        &self,
        text: &str,
        ask: &TypedAsk,
        bounds: &ReadBounds,
        tapped: Option<&Tapped>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        self.post_input_text(
            text,
            Method::Type,
            Focused {},
            bounds,
            AskKeys::of(ask, tapped, bounds.focus),
            false,
        )
        .await
    }

    /// `POST /input-text`, naming the field by the box it lies in.
    ///
    /// The point form ([`Self::input_text_at`]) asks the runner for a
    /// focused field containing that point, which is wrong whenever the
    /// caller named the layout around a field rather than the field:
    /// the wrapper's centre can sit on a label, and requiring the field
    /// to contain it refused every fill in an app built that way. What
    /// identifies the field is lying inside what was named.
    pub async fn input_text_in(
        &self,
        text: &str,
        rect: (f64, f64, f64, f64),
        ask: &TypedAsk,
        bounds: &ReadBounds,
        tapped: Option<&Tapped>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let field = InRect {
            focus_rect: [rect.0, rect.1, rect.2, rect.3],
        };
        self.post_input_text(
            text,
            Method::Type,
            field,
            bounds,
            AskKeys::of(ask, tapped, bounds.focus),
            true,
        )
        .await
    }

    /// `POST /input-text`, naming the field by where it was tapped.
    ///
    /// [`Self::input_text`] types into whatever holds focus, which is
    /// ambiguous straight after a focus tap: focus does not move
    /// synchronously with the tap that moves it, so the runner could
    /// still find the previously focused field and type there. Measured
    /// on emulator-5554 — a fill naming one Compose field cleared and
    /// filled another.
    ///
    /// Passing the tap point makes the request say which field it
    /// means, and the runner waits for focus to reach the field
    /// containing that point rather than for any field to have it.
    pub async fn input_text_at(
        &self,
        text: &str,
        nx: f64,
        ny: f64,
        ask: &TypedAsk,
        bounds: &ReadBounds,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let field = AtPoint {
            focus_nx: nx,
            focus_ny: ny,
        };
        self.post_input_text(
            text,
            Method::Type,
            field,
            bounds,
            AskKeys::of(ask, None, bounds.focus),
            true,
        )
        .await
    }

    /// `POST /input-text` with `method: setText` — the focused field is
    /// given what it held with `text` after it, through
    /// `ACTION_SET_TEXT`. No key goes through the keyboard, so an input
    /// method that composes Latin keys into another script cannot change
    /// the text; the field is read back as a typed one is. Android-specific.
    pub async fn set_text(
        &self,
        text: &str,
        ask: &TypedAsk,
        bounds: &ReadBounds,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        self.post_input_text(
            text,
            Method::SetText,
            Focused {},
            bounds,
            AskKeys::of(ask, None, bounds.focus),
            true,
        )
        .await
    }

    /// [`Self::set_text`], naming the field by the box it lies in, as
    /// [`Self::input_text_in`] does.
    pub async fn set_text_in(
        &self,
        text: &str,
        rect: (f64, f64, f64, f64),
        ask: &TypedAsk,
        bounds: &ReadBounds,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        self.set_text_in_tapped(text, rect, ask, bounds, None).await
    }

    /// Set text in the field named by its box and the element tapped.
    pub async fn set_text_in_tapped(
        &self,
        text: &str,
        rect: (f64, f64, f64, f64),
        ask: &TypedAsk,
        bounds: &ReadBounds,
        tapped: Option<&Tapped>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let field = InRect {
            focus_rect: [rect.0, rect.1, rect.2, rect.3],
        };
        self.post_input_text(
            text,
            Method::SetText,
            field,
            bounds,
            AskKeys::of(ask, tapped, bounds.focus),
            true,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_carries_the_budget_beside_the_field() {
        let body = serde_json::to_value(Req {
            text: "ab",
            budget_ms: 15_500,
            method: Method::Type,
            bounds: &ReadBounds::OF_THE_TABLE,
            ask: AskKeys::of(&TypedAsk::default(), None, ReadBounds::OF_THE_TABLE.focus),
            field: AtPoint {
                focus_nx: 0.5,
                focus_ny: 0.25,
            },
        })
        .unwrap();
        assert_eq!(
            body,
            serde_json::json!({"text": "ab", "budgetMs": 15_500, "method": "type", "focusNx": 0.5, "focusNy": 0.25,
                "readIntervalMs": 100, "readBoundMs": 3000, "clearBoundMs": 2000})
        );
    }

    #[test]
    fn a_set_the_runner_did_not_report_is_refused() {
        assert!(set_was_done(Method::SetText, Some("setText")).is_ok());
        assert!(set_was_done(Method::Type, None).is_ok());
        assert!(set_was_done(Method::Type, Some("setText")).is_ok());
        let old = set_was_done(Method::SetText, None).unwrap_err().to_string();
        assert!(old.contains("predates"), "{old}");
        assert!(set_was_done(Method::SetText, Some("type")).is_err());
    }

    #[test]
    fn a_set_names_its_method_and_the_runner_spells_it_the_same() {
        let body = serde_json::to_value(Req {
            text: "probe@example.test",
            budget_ms: 1,
            method: Method::SetText,
            bounds: &ReadBounds::OF_THE_TABLE,
            ask: AskKeys::of(&TypedAsk::default(), None, ReadBounds::OF_THE_TABLE.focus),
            field: Focused {},
        })
        .unwrap();
        // the Android runner's decodeInputText accepts "type" and "setText"
        assert_eq!(body["method"], "setText");
    }
}
