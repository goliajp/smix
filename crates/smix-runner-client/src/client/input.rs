use crate::typed_answer::{AskKeys, TypedAnswer, without_runner_text};
use crate::*;
use smix_runner_wire::typed::{Tapped, TypedAsk};

impl HttpRunnerClient {
    /// `POST /find` — boolean existence quick-probe.
    pub async fn find(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<bool, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            selector: &'a Selector,
        }
        #[derive(Deserialize)]
        struct Resp {
            /// Wire field name. iOS SmixRunner emits `found`.
            #[serde(default)]
            found: bool,
            /// Legacy alias — historical wire used `exists`.
            #[serde(default)]
            exists: bool,
        }
        // Previously read `exists || ok`, but `ok` is the transport-
        // level "runner responded 200" flag that is TRUE for both
        // found and not-found. That short-circuited the `find`
        // predicate to always-true, defeating when-visible logic.
        // SmixRunner emits `found`; historical wire had `exists`.
        // Accept either; do NOT fall back to `ok`.
        let r: Resp = self.json_post("/find", &Req { selector }, include).await?;
        Ok(r.found || r.exists)
    }

    /// `POST /find` with `requireOnScreen: true`. Like
    /// [`Self::find`] but `found` additionally requires the LIVE
    /// element frame to intersect the app frame. Used by the driver's
    /// on-screen confirmation pass: iOS 26.5 + RN Fabric SNAPSHOT
    /// frames drift for below-the-fold elements (stale in-viewport
    /// coords with visible=true), so tree-tier visibility can
    /// false-green a wait that the subsequent tap then honestly
    /// fails. The live query re-resolves current layout. Frame ∩
    /// viewport is checked instead of `isHittable` deliberately —
    /// hittability is false under floating overlays (QA bubbles),
    /// which are genuinely visible and assertable.
    pub async fn find_on_screen(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
    ) -> Result<bool, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            selector: &'a Selector,
            #[serde(rename = "requireOnScreen")]
            require_on_screen: bool,
        }
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            found: bool,
            #[serde(default)]
            exists: bool,
        }
        let r: Resp = self
            .json_post(
                "/find",
                &Req {
                    selector,
                    require_on_screen: true,
                },
                include,
            )
            .await?;
        Ok(r.found || r.exists)
    }

    /// `POST /fill` — fill text into focused / matched input.
    ///
    /// `clear_first` empties the field before typing. A runner too old
    /// to know the field ignores it and appends, which is what it did
    /// before this existed — the flag is additive on the wire.
    pub async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        // the daemon's full speed, which is what the runner types at
        // when it is told no pace
        self.fill_paced(
            selector,
            text,
            &TypedAsk::default(),
            &ReadBounds::OF_THE_TABLE,
            include,
            clear_first,
            200,
            None,
        )
        .await
    }

    /// `POST /clear` — clear focused / matched input, and read it back.
    pub async fn clear(
        &self,
        selector: &Selector,
        ask: &TypedAsk,
        bounds: &ReadBounds,
        include: Option<IncludeScope>,
        tapped: Option<&Tapped>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            selector: &'a Selector,
            #[serde(flatten)]
            bounds: &'a ReadBounds,
            #[serde(flatten)]
            ask: AskKeys<'a>,
        }
        let ask = AskKeys::of(ask, tapped, bounds.focus);
        let secret = ask.secret();
        let per = ask.per_request();
        let wait = crate::route_limits::wait_for_request(
            "/clear",
            crate::clear_budget(bounds.clear, ask.focus_bound()),
            self.auto_activate,
        )?;
        self.json_post_within_recorded(
            "/clear",
            &Req {
                selector,
                bounds,
                ask,
            },
            include,
            wait,
            per,
        )
        .await
        .map_err(|e| without_runner_text(e, secret))
    }

    /// `POST /press-key` — press named key (Return/Tab/Delete/etc.).
    ///
    /// Reads `ok`, which for a key press means the event was injected.
    /// [`RunnerKeyboardResult`] has no room for it — it carries a tree
    /// and timings — so a refusal used to deserialize cleanly into a
    /// result with both of those absent and reach the caller as
    /// success. The Android runner has answered that field since 10.2;
    /// a runner that does not send it is unchanged by this.
    ///
    /// [`KeyName::Back`] is not a keystroke: it goes to `POST /back`,
    /// the route that answers whether anything went back, and comes
    /// back with no tree or timings. Here rather than in each caller
    /// because the bindings reach this client without a driver.
    pub async fn press_key(
        &self,
        key: KeyName,
    ) -> Result<RunnerKeyboardResult, RunnerTransportError> {
        if key == KeyName::Back {
            self.back().await?;
            return Ok(RunnerKeyboardResult::default());
        }
        #[derive(Serialize)]
        struct Req {
            key: KeyName,
        }
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            ok: Option<bool>,
            // A key the device has no button for is refused by name,
            // with the reason in `saw` — an iOS simulator's lock and
            // volume keys. Dropping them left the caller "refused" and
            // nothing about why.
            #[serde(default)]
            error: Option<String>,
            #[serde(default)]
            saw: Option<String>,
            #[serde(flatten)]
            result: RunnerKeyboardResult,
        }
        let body: Resp = self.json_post("/press-key", &Req { key }, None).await?;
        OkEnvelope {
            ok: body.ok,
            error: body.error,
            saw: body.saw,
        }
        .require_ok("/press-key")?;
        Ok(body.result)
    }

    /// `POST /swipe-once {direction}` — single swipe, no probe.
    pub async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), RunnerTransportError> {
        #[derive(Serialize)]
        struct Req {
            direction: SwipeDirection,
        }
        let body: OkEnvelope = self
            .json_post("/swipe-once", &Req { direction }, None)
            .await?;
        body.require_ok("/swipe-once")?;
        Ok(())
    }

    /// `POST /foreground {bundleId}` — bring app to foreground.
    pub async fn foreground(&self, bundle_id: &str) -> Result<(), RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            #[serde(rename = "bundleId")]
            bundle_id: &'a str,
        }
        let body: OkEnvelope = self
            .json_post("/foreground", &Req { bundle_id }, None)
            .await?;
        body.require_ok("/foreground")?;
        Ok(())
    }

    /// [`Self::foreground`] on the Android runner, which answers `ok: false`
    /// both for a package it could not start (`no_launcher`, an error) and
    /// for a start made while another package stayed current, which is
    /// `Ok(Some(saw))` with what the runner read: the start was made, and
    /// what is in front is for a read of the front to say.
    pub async fn foreground_started(
        &self,
        bundle_id: &str,
    ) -> Result<Option<String>, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            #[serde(rename = "bundleId")]
            bundle_id: &'a str,
        }
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            status: Option<String>,
            #[serde(flatten)]
            envelope: OkEnvelope,
        }
        let body: Answer = self
            .json_post("/foreground", &Req { bundle_id }, None)
            .await?;
        let envelope = body.envelope;
        if envelope.ok == Some(false)
            && envelope.error.is_none()
            && body.status.as_deref() == Some("not_in_foreground")
        {
            return Ok(Some(
                envelope.saw.unwrap_or_else(|| "no detail given".to_owned()),
            ));
        }
        envelope.require_ok("/foreground")?;
        Ok(None)
    }

    /// `POST /back` — back gesture.
    pub async fn back(&self) -> Result<(), RunnerTransportError> {
        self.back_settled().await.map(|_| ())
    }

    /// [`Self::back`], and which of the runner's readings decided that the
    /// screen had moved (`settledBy`); `None` from a runner that does not
    /// say. An `ok` answer is not by itself a screen seen to change: the
    /// iOS runner answers `noIdentity` after waiting without looking.
    pub async fn back_settled(&self) -> Result<Option<String>, RunnerTransportError> {
        /// `ok`, plus which branch of the runner's settle decided.
        ///
        /// The branch is why this exists. `back` reporting success while
        /// the departing screen was still up made one corpus run in ten
        /// fail, and eighty isolated navigations reproduced it zero
        /// times — the conditions that matter only occur deep in a
        /// batch, where a probe cannot follow. So the value is read
        /// where the failure actually happens.
        #[derive(serde::Deserialize)]
        struct BackEnvelope {
            #[serde(default)]
            ok: Option<bool>,
            #[serde(default, rename = "settledBy")]
            settled_by: Option<String>,
            /// What the runner's own readings were, present only when
            /// it refused. `gaveUp` names no branch — it covers "there
            /// was no back button", "it was tapped and the title never
            /// moved" and "the edge gesture did nothing" with one word,
            /// which is why four red CI runs on
            /// `portable-nav-detail-and-back` could not be aimed at.
            #[serde(default)]
            saw: Option<String>,
        }
        let body: BackEnvelope = self
            .json_post("/back", &serde_json::json!({}), None)
            .await?;
        // stderr, unconditionally: `smix run` already writes its step
        // lines there and the corpus captures them per flow, so the
        // branch lands in the log beside the failure it explains
        // instead of in a facility someone has to switch on before the
        // one run in ten that matters.
        if let Some(why) = body.settled_by.as_deref() {
            match body.saw.as_deref() {
                Some(saw) => eprintln!("smix: back settled by {why} — saw {saw}"),
                None => eprintln!("smix: back settled by {why}"),
            }
        }
        // The branch travels with the refusal: `gaveUp` is a screen that
        // was read and never moved, `couldNotSee` a screen nobody could
        // read, and a flow's `optional:` may skip the first only.
        OkEnvelope {
            ok: body.ok,
            error: body.settled_by.clone(),
            saw: body.saw,
        }
        .require_ok("/back")?;
        Ok(body.settled_by)
    }
}
