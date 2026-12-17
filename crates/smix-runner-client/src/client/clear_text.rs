use crate::typed_answer::{
    AskKeys, FIELD_NOT_EMPTY, FOCUS_NOT_IN_TARGET, TypedAnswer, without_runner_text,
};
use crate::*;
use smix_runner_wire::typed::{Tapped, TypedAsk};

impl HttpRunnerClient {
    /// What every `/clear-text` answer looks like, and what it means.
    ///
    /// `ok` is the runner's own answer about the field; `status` is the
    /// older spelling of the same thing, kept for a runner built before
    /// `ok` existed. A field left full and a focus seen outside what was
    /// tapped are answers about the field, handed to the driver; any other
    /// answer that is not a clear is refused here, by the name the runner
    /// gave, or without one when it gave none.
    pub(crate) fn clear_text_verdict(
        res: TypedAnswer,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let cleared = res
            .ok
            .unwrap_or_else(|| res.status.as_deref() == Some("ok"));
        // the word in `status` is about the field only with a count of what
        // is in it: `held: -1` is a runner that found no field to count
        let about_the_field = matches!(
            res.error.as_deref(),
            Some(FIELD_NOT_EMPTY | FOCUS_NOT_IN_TARGET)
        ) || (res.status.as_deref() == Some(FIELD_NOT_EMPTY)
            && (res.held.is_some_and(|h| h > 0) || res.held_length.is_some_and(|h| h > 0)));
        if cleared || about_the_field {
            return Ok(res);
        }
        Err(match res.status.clone().filter(|s| s != "ok") {
            Some(kind) => RunnerTransportError::RefusedNaming {
                endpoint: "/clear-text".to_string(),
                saw: res.saw.clone().unwrap_or_else(|| {
                    format!(
                        "method={} held={}",
                        res.method.as_deref().unwrap_or("unknown"),
                        res.held
                            .map_or_else(|| "unknown".to_string(), |h| h.to_string())
                    )
                }),
                kind,
            },
            None => RunnerTransportError::refused("/clear-text"),
        })
    }

    async fn post_clear_text<F: Serialize>(
        &self,
        field: F,
        bounds: &ReadBounds,
        ask: AskKeys<'_>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a, F: Serialize> {
            #[serde(rename = "clearBoundMs", serialize_with = "crate::paced_fill::in_ms")]
            clear_bound: Duration,
            #[serde(flatten)]
            ask: AskKeys<'a>,
            #[serde(flatten)]
            field: F,
        }
        let secret = ask.secret();
        let per = ask.per_request();
        // the focus bound sent is the wait the route has always made for
        // the focus, which the table's wait already holds
        let mut body: TypedAnswer = self
            .json_post_within_recorded(
                "/clear-text",
                &Req {
                    clear_bound: bounds.clear,
                    ask,
                    field,
                },
                None,
                REQUEST_TIMEOUT,
                per,
            )
            .await
            .map_err(|e| without_runner_text(e, secret))?;
        if secret {
            body.saw = None;
        }
        Self::clear_text_verdict(body)
    }

    /// `POST /clear-text`, naming the field by the box it lies in.
    /// See [`Self::input_text_in`].
    pub async fn clear_text_in(
        &self,
        rect: (f64, f64, f64, f64),
        ask: &TypedAsk,
        bounds: &ReadBounds,
        tapped: Option<&Tapped>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        #[derive(Serialize)]
        struct Field {
            #[serde(rename = "focusRect")]
            focus_rect: [f64; 4],
        }
        let field = Field {
            focus_rect: [rect.0, rect.1, rect.2, rect.3],
        };
        self.post_clear_text(field, bounds, AskKeys::of(ask, tapped, bounds.focus))
            .await
    }

    /// `POST /clear-text` — empty the focused field, Android only.
    ///
    /// The answer says how the runner did it (`method`): `set-text` is
    /// exact, `key-events` deleted a bounded number of characters.
    ///
    /// The host used to send fifty `/press-key DELETE` posts instead —
    /// fifty sequential round trips over the adb forward, on every
    /// fill once fill began clearing first, and still wrong for a
    /// field longer than fifty characters.
    pub async fn clear_text(
        &self,
        ask: &TypedAsk,
        bounds: &ReadBounds,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        #[derive(Serialize)]
        struct Field {}
        self.post_clear_text(Field {}, bounds, AskKeys::of(ask, None, bounds.focus))
            .await
    }

    /// `POST /clear-text`, naming the field by where it was tapped.
    ///
    /// The clear that precedes a fill needs the same target as the
    /// typing, or it empties whichever field happened to hold focus.
    /// See [`Self::input_text_at`].
    pub async fn clear_text_at(
        &self,
        nx: f64,
        ny: f64,
        ask: &TypedAsk,
        bounds: &ReadBounds,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        #[derive(Serialize)]
        struct Field {
            #[serde(rename = "focusNx")]
            focus_nx: f64,
            #[serde(rename = "focusNy")]
            focus_ny: f64,
        }
        let field = Field {
            focus_nx: nx,
            focus_ny: ny,
        };
        self.post_clear_text(field, bounds, AskKeys::of(ask, None, bounds.focus))
            .await
    }
}
