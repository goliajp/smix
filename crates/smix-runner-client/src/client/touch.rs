use crate::*;

impl HttpRunnerClient {
    /// `POST /system-popup-action`. Tap a button
    /// on a previously enumerated popup. `popup_id` and `button_id` are
    /// the `Popup.id` / `PopupButton.id` strings returned by
    /// [`Self::system_popups`]; the runner walks the same scan order so
    /// the round-trip does not need a host-side id map.
    ///
    /// Returns `Ok(true)` when the runner matched both ids and dispatched
    /// the tap, `Ok(false)` when the runner returned a 404 not_found
    /// (popup id, button id, or synthesize dispatch missed). Transport
    /// errors and non-2xx-non-404 statuses surface as
    /// [`RunnerTransportError`].
    pub async fn system_popup_action(
        &self,
        popup_id: &str,
        button_id: &str,
    ) -> Result<bool, RunnerTransportError> {
        let url = self.url("/system-popup-action", None);
        let body = SystemPopupActionRequest {
            popup_id: popup_id.to_string(),
            button_id: button_id.to_string(),
        };
        let res = self
            .send_with_retry("/system-popup-action", Replay::ActsOnDevice, |c| {
                c.post(&url).json(&body)
            })
            .await?;
        let status = res.status();
        if status.as_u16() == 404 {
            return Ok(false);
        }
        if !status.is_success() {
            let body = self.body_of("/system-popup-action", res).await?;
            return Err(RunnerTransportError::NonSuccessStatus {
                endpoint: "/system-popup-action".to_string(),
                status: status.as_u16(),
                body: error_body(&body),
            });
        }
        let resp: SystemPopupActionResponse =
            res.json()
                .await
                .map_err(|source| RunnerTransportError::NonJsonBody {
                    endpoint: "/system-popup-action".to_string(),
                    source,
                })?;
        Ok(resp.ok)
    }

    /// `POST /tap` — selector → element tap. Errors:
    /// - 404 → [`TapNotFoundError`] returned via `Err(.. Other ..)`. We
    ///   keep the simple `RunnerTransportError + body inspection`
    ///   pattern. Driver layer wraps with ExpectationFailure.
    pub async fn tap(
        &self,
        selector: &Selector,
        mode: TapMode,
        include: Option<IncludeScope>,
    ) -> Result<TapResult, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            selector: &'a Selector,
            mode: TapMode,
        }
        self.json_post("/tap", &Req { selector, mode }, include)
            .await
    }

    /// `POST /clear-text`, naming the field by the box it lies in.
    /// See [`Self::input_text_in`].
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
                None => RunnerTransportError::Refused {
                    endpoint: "/clear-text".to_string(),
                    saw: None,
                },
            });
        }
        Ok(res.method.unwrap_or_else(|| "unknown".to_string()))
    }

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

    /// `POST /tap-by-id` — `XCUIElement.tap()` via the XCTest
    /// gesture-recognizer chain. Drives SwiftUI `.sheet` / `.alert` /
    /// `.confirmationDialog` / `.fullScreenCover` dismiss bindings that the
    /// default host-HID-at-coord path can't trigger. Returns
    /// `Ok(true)` when the element was found and tapped, `Ok(false)` when
    /// the runner reported `ok=false` (element not found / NSException
    /// surfaced through `smixGuarded`). Parallel to
    /// `tap_at_norm_coord`; the existing `/tap` envelope stays untouched.
    pub async fn tap_by_id(&self, id: &str) -> Result<bool, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            id: &'a str,
        }
        #[derive(Deserialize)]
        struct Resp {
            ok: bool,
        }
        let resp: Resp = self.json_post("/tap-by-id", &Req { id }, None).await?;
        Ok(resp.ok)
    }

    /// `POST /find-text-by-ocr` — Apple Vision OCR over the
    /// current XCUIScreen screenshot. Returns the matching text
    /// observation's bounding box normalized to `[0, 1]` in UIKit coord
    /// space (top-left origin, y-down). `Ok(None)` when no observation
    /// matches the keyword. Sense layer covering "lib without testID
    /// but with visible text" scenarios.
    ///
    /// `locales` are BCP-47 language subtags (e.g. `["en"]` / `["ja"]`);
    /// empty defaults to `["en"]` on the swift side. `recognition_level`
    /// is `"accurate"` (default, slower + higher accuracy) or `"fast"`.
    pub async fn find_text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
        recognition_level: &str,
    ) -> Result<Option<OcrFrame>, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            text: &'a str,
            locales: &'a [String],
            recognition_level: &'a str,
        }
        #[derive(Deserialize)]
        struct Resp {
            found: bool,
            frame: Option<[f64; 4]>,
            // a platform with no text recognition refuses by name
            #[serde(flatten)]
            refusal: OkEnvelope,
        }
        let resp: Resp = self
            .json_post(
                "/find-text-by-ocr",
                &Req {
                    text,
                    locales,
                    recognition_level,
                },
                None,
            )
            .await?;
        resp.refusal.require_ok("/find-text-by-ocr")?;
        if !resp.found {
            return Ok(None);
        }
        match resp.frame {
            Some([nx, ny, w, h]) => Ok(Some(OcrFrame { nx, ny, w, h })),
            None => Ok(None),
        }
    }

    /// Eval JS against app-side WKWebView bridge. Does NOT use the
    /// XCUITest runner — POSTs directly to the app-side debug bridge on
    /// the host loopback the simulator shares. Returns the JS eval
    /// result as JSON Value or runtime error from the bridge.
    ///
    /// **Scope**: works for any app that exposes the
    /// `SmixWebViewBridge`. The port defaults to
    /// [`DEFAULT_WEBVIEW_BRIDGE_PORT`] and is overridable via
    /// `SMIX_WEBVIEW_BRIDGE_PORT` or
    /// [`with_webview_bridge_port`]; it used to be a literal, which
    /// meant a bridge on any other port was unreachable.
    ///
    /// [`with_webview_bridge_port`]: Self::with_webview_bridge_port
    pub async fn webview_eval(&self, js: &str) -> Result<serde_json::Value, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            js: &'a str,
        }
        #[derive(Deserialize)]
        struct Resp {
            result: serde_json::Value,
            error: String,
        }
        let url = webview_bridge_url(self.webview_bridge_port);
        let resp = reqwest::Client::new()
            .post(url)
            .json(&Req { js })
            .send()
            .await
            .map_err(|e| RunnerTransportError::Unreachable {
                endpoint: "webview-bridge".into(),
                message: format!("webview-bridge POST: {e}"),
            })?;
        let status = resp.status();
        let body: Resp = resp
            .json()
            .await
            .map_err(|e| RunnerTransportError::Unreachable {
                endpoint: "webview-bridge".into(),
                message: format!("webview-bridge JSON decode (status {status}): {e}"),
            })?;
        if !body.error.is_empty() {
            return Err(RunnerTransportError::Unreachable {
                endpoint: "webview-bridge".into(),
                message: format!("webview-bridge JS error: {}", body.error),
            });
        }
        Ok(body.result)
    }

    /// Eval JS via the RUNNER's `/webview-eval` proxy (Android: the
    /// Kotlin runner forwards to the app's shim on :28081, because the
    /// emulator's loopback is not the host's). Same `{js}` request and
    /// `{result, error}` response contract as the direct iOS bridge.
    pub async fn webview_eval_via_runner(
        &self,
        js: &str,
    ) -> Result<serde_json::Value, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            js: &'a str,
        }
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            result: serde_json::Value,
            #[serde(default)]
            error: String,
        }
        let resp: Resp = self.json_post("/webview-eval", &Req { js }, None).await?;
        if !resp.error.is_empty() {
            return Err(RunnerTransportError::Refused {
                endpoint: "/webview-eval".to_string(),
                saw: None,
            });
        }
        Ok(resp.result)
    }

    /// `POST /swipe-at-norm-coord` — Apple native UI event from-to
    /// swipe. Sibling of [`Self::tap_at_norm_coord`] under the same
    /// normalized-coordinate escape hatch.
    pub async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), RunnerTransportError> {
        #[derive(Serialize)]
        struct Req {
            #[serde(rename = "fromNx")]
            from_nx: f64,
            #[serde(rename = "fromNy")]
            from_ny: f64,
            #[serde(rename = "toNx")]
            to_nx: f64,
            #[serde(rename = "toNy")]
            to_ny: f64,
        }
        let body: OkEnvelope = self
            .json_post(
                "/swipe-at-norm-coord",
                &Req {
                    from_nx: from.0,
                    from_ny: from.1,
                    to_nx: to.0,
                    to_ny: to.1,
                },
                None,
            )
            .await?;
        body.require_ok("/swipe-at-norm-coord")?;
        Ok(())
    }
}
