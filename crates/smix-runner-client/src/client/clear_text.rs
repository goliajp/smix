use crate::*;

#[derive(Deserialize)]
pub(crate) struct ClearTextRes {
    #[serde(default)]
    pub(crate) ok: Option<bool>,
    #[serde(default)]
    pub(crate) status: Option<String>,
    #[serde(default)]
    pub(crate) method: Option<String>,
    #[serde(default)]
    pub(crate) saw: Option<String>,
    #[serde(default)]
    pub(crate) held: Option<i64>,
}

impl HttpRunnerClient {
    /// What every `/clear-text` answer looks like, and what it means.
    ///
    /// Three call sites declared this type and this check, letter for
    /// letter: the whole-field clear, the one aimed at a rectangle, and
    /// the one aimed at a point. Three copies of a verdict drift apart
    /// one edit at a time — C6 put `ok` on this wire and none of the
    /// three began reading it, because whoever changed the runner had
    /// no single place here to change.
    ///
    /// `ok` is the runner's own answer about the field; `status` is the
    /// older spelling of the same thing, kept for a runner built before
    /// `ok` existed. A payload with neither is a runner that did not
    /// answer the question.
    pub(crate) fn clear_text_verdict(res: ClearTextRes) -> Result<String, RunnerTransportError> {
        let cleared = res
            .ok
            .unwrap_or_else(|| res.status.as_deref() == Some("ok"));
        if !cleared {
            // A runner that names why — the field kept text, no field had
            // focus, the route ran out of its own time — is passed through;
            // one that names nothing, or says "ok" while `ok` is false, is
            // refused without a reason it did not give.
            return Err(match res.status.filter(|s| s != "ok") {
                Some(kind) => RunnerTransportError::RefusedNaming {
                    endpoint: "/clear-text".to_string(),
                    saw: res.saw.unwrap_or_else(|| {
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
            });
        }
        Ok(res.method.unwrap_or_else(|| "unknown".to_string()))
    }

    /// `POST /clear-text`, naming the field by the box it lies in.
    /// See [`Self::input_text_in`].
    pub async fn clear_text_in(
        &self,
        rect: (f64, f64, f64, f64),
    ) -> Result<String, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req {
            #[serde(rename = "focusRect")]
            focus_rect: [f64; 4],
        }
        let body: ClearTextRes = self
            .json_post(
                "/clear-text",
                &Req {
                    focus_rect: [rect.0, rect.1, rect.2, rect.3],
                },
                None,
            )
            .await?;
        Self::clear_text_verdict(body)
    }

    /// `POST /clear-text` — empty the focused field, Android only.
    ///
    /// Returns how the runner did it: `set-text` is exact, `key-events`
    /// deleted a bounded number of characters and can leave a longer
    /// field partly filled. The caller is told which because the two
    /// are not equally trustworthy.
    ///
    /// The host used to send fifty `/press-key DELETE` posts instead —
    /// fifty sequential round trips over the adb forward, on every
    /// fill once fill began clearing first, and still wrong for a
    /// field longer than fifty characters.
    pub async fn clear_text(&self) -> Result<String, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req {}
        let body: ClearTextRes = self.json_post("/clear-text", &Req {}, None).await?;
        Self::clear_text_verdict(body)
    }

    /// `POST /clear-text`, naming the field by where it was tapped.
    ///
    /// The clear that precedes a fill needs the same target as the
    /// typing, or it empties whichever field happened to hold focus.
    /// See [`Self::input_text_at`].
    pub async fn clear_text_at(&self, nx: f64, ny: f64) -> Result<String, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req {
            #[serde(rename = "focusNx")]
            focus_nx: f64,
            #[serde(rename = "focusNy")]
            focus_ny: f64,
        }
        let body: ClearTextRes = self
            .json_post(
                "/clear-text",
                &Req {
                    focus_nx: nx,
                    focus_ny: ny,
                },
                None,
            )
            .await?;
        Self::clear_text_verdict(body)
    }
}
