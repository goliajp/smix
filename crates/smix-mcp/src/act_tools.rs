use crate::*;
use smix_mcp::read_back::{self, ReadBack};
use smix_mcp::{bounded, key_report, timeout};
use smix_runner_wire::ReadValue;
use smix_sdk::looked::ReadOnceAt;

#[tool_router(router = act_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = timeout::TAP.describe("Tap an element. Name it with exactly one of id / text / label / role / ocrText — prefer id, which survives copy changes and localization. In a fallback chain, the earlier layer wins when two are there at the same look, and a trailing point is the last resort after the bound. The bound covers finding and re-aiming at the element. An ocrText selector OCRs the screen and taps the matched text's center. Answers verified: true when the touch was checked to land on the element, also for the layer of a fallback chain that answered; verified: false with the reason for a point or an ocrText hit, or when the hit check could not compare the touch with the element. Needs smix_use, then smix_launch_app.")
    )]
    /// CLI: smix tap
    async fn smix_tap(
        &self,
        Parameters(params): Parameters<SelectorParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.to_selector()?;
        let look = timeout::TAP.bound(params.timeout_ms, &sel)?;
        let app = self.bound_app().await?;
        match bounded::tap(&app, &sel, look)
            .await
            .map_err(bounded::Failed::into_error)?
        {
            bounded::Tapped::Chain(tapped) => {
                let read = match &tapped.verdict {
                    Some(verdict) => ReadBack::of_touch(verdict),
                    None => ReadBack::unread(read_back::NO_TARGET),
                };
                let said = format!("tapped: {}", tapped.hit.said());
                Ok(tap_report::with_chain(
                    tap_report::acted("smix_tap", said, &read)?,
                    &smix_driver::chain::Ended::Hit(tapped.hit),
                    smix_sdk::target_looked::fields(look.bound(), tapped.spent),
                ))
            }
            bounded::Tapped::One(outcome, screen) => {
                let report = tap_report::tapped(&sel, &outcome, screen);
                tap_report::acted("smix_tap", report, &ReadBack::of_touch(&outcome.verdict))
            }
        }
    }

    #[tool(
        description = timeout::FILL.describe("Type text into a field, replacing what it holds. Names the field like smix_tap, except ocrText — an OCR hit is a text frame, not a focusable element. Tap the field first if it is not already focused. The bound covers finding and focusing the field. Filling the same field twice leaves the second value, not both. Fails when the field, read after typing, holds other text than was typed at two reads in a row: the error says what a plain field reads, and only the length for a field that masks or when secret is true. reads names what a field that rewrites its input will hold. verified: false means the field could not be read, not that it is wrong. On iOS forceKeyEvents sends the keys even when the focus is not seen in the field; they can then go to another field, and the old text may remain. On Android it changes how the characters are sent, not whether the focus is checked. Needs smix_use, then smix_launch_app.")
    )]
    /// CLI: smix fill
    async fn smix_fill(
        &self,
        Parameters(params): Parameters<FillParams>,
    ) -> Result<CallToolResult, McpError> {
        let sel = params.target.to_selector()?;
        if chain_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "typing needs one field, and a chain is several ways to name one thing. Find it with smix_find first, then fill what you found",
                None,
            ));
        }
        if point_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "a point names a place, not a field with a value — the schema says so and now this does too. Name the \
                 element with id / text / label / role / ocrText, or tap the \
                 point and act on what the tap put on screen.",
                None,
            ));
        }
        if ocr_text_of(&sel).is_some() {
            return Err(McpError::invalid_params(
                "ocrText cannot name a fill target — an OCR hit is a text frame on \
                 the screen, not a focusable accessibility element, so there is \
                 nothing to type into. Name the field with id / text / label / role; \
                 if the field is invisible to the accessibility tree, smix_tap it via \
                 ocrText to focus it, then smix_fill the field the tree does expose",
                None,
            ));
        }
        let look = timeout::FILL.bound(params.target.timeout_ms, &sel)?;
        let app = self.bound_app().await?;
        let ask = smix_sdk::TypedAsk {
            reads: params.reads,
            secret: params.secret.unwrap_or_default(),
            key_events: params.force_key_events,
        };
        let read = bounded::fill(&app, &sel, &params.text, &ask, look)
            .await
            .map_err(bounded::Failed::into_error)?;
        let field = ask
            .secrets(&params.text)
            .fold(smix_selector::describe_selector(&sel), |said, secret| {
                smix_sdk::mask_declared_secret(&said, secret)
            });
        let said = format!("filled {field} ({} chars)", params.text.chars().count());
        tap_report::acted("smix_fill", said, &ReadBack::of_typed(&read))
    }

    #[tool(
        description = "Launch an app by bundle id as it is: an app already running is launched again where it is, never stopped first. Reads whether it is in front, then points the other tools at it without bringing it forward again: on iOS it opens the runner session they drive through, on Android it names the app to the runner — call this before smix_describe / smix_tap / etc. Answers verified: true when the app is read in front. On iOS, XCUITest sees it there and the simulator's launchd lists its process; a system alert over the app does not take it out of front. On Android, the activity manager says its task is in front and the runner lists a window of it that can be read; a permission dialog inside that task is the app in front, and after.over names the dialog's package. verified: false with the reason when the front could not be read (on iOS, XCUITest did not answer or answered not-running or unknown, or the process list was not read; on Android, the activity manager or the window list was not read, system UI held the focus, or whose task is in front was not told). The structured result carries after: what the read told (running, front, readThrough, over). Fails when the app has no process after the launch, or when it is read behind something else: on iOS, XCUITest sees it in the background (cause device, read \"running-background\"); on Android, another app's task stays in front, or no activity is resumed (read says which): the error's data says ok: false, cause, readOutcome: differs, verb, read and why. A launch that could not be made fails with ok, cause and verb in the data. Needs a device bound with smix_use."
    )]
    /// CLI: smix sim launch
    async fn smix_launch_app(
        &self,
        Parameters(params): Parameters<BundleParams>,
    ) -> Result<CallToolResult, McpError> {
        const VERB: &str = "smix_launch_app";
        let mut app = self.bound_app_mut().await?;
        let launched = app
            .start_and_read(&params.bundle_id)
            .await
            .map_err(|e| failure(VERB, &e))?;
        // after the read and not activated: bringing the app forward again would show the next tool a screen the read did not see
        app.attach_in_place(&params.bundle_id, false)
            .await
            .map_err(|e| failure(VERB, &e))?;
        let after = launched.read.told();
        let read = ReadBack::from_verdict(launched.read.verdict).looked(Some(launched.read.took));
        let said = std::iter::once(format!("launched: {}", params.bundle_id))
            .chain(launched.warnings)
            .collect::<Vec<_>>()
            .join("\n");
        let answered = tap_report::with_after(tap_report::acted(VERB, said, &read)?, after);
        Ok(if launched.read.read_once {
            tap_report::read_once(
                answered,
                &read,
                ReadOnceAt::McpLaunchApp,
                app.driver().platform(),
            )
        } else {
            answered
        })
    }

    #[tool(
        description = "Terminate an app by bundle id. Already-stopped is a no-op success. Answers verified: true when no process of the app is listed any more, by the simulator's launchd on iOS and by pidof and ps on Android; it is read for up to 3 s after the stop, and lookedMs says how long. A process still listed at the last look fails, with the error's data naming what was read; a stop that could not be made fails with ok, cause and verb in the data. Needs a device bound with smix_use."
    )]
    /// CLI: smix sim terminate
    async fn smix_stop_app(
        &self,
        Parameters(params): Parameters<BundleParams>,
    ) -> Result<CallToolResult, McpError> {
        const VERB: &str = "smix_stop_app";
        let app = self.bound_app().await?;
        if app.udid().is_none() {
            return Err(missing_udid_error());
        }
        let stopped = app
            .stop_and_read(&params.bundle_id)
            .await
            .map_err(|e| failure(VERB, &e))?;
        let read = ReadBack::from_verdict(stopped.verdict).looked(Some(stopped.took));
        let said = tap_report::acted(VERB, format!("stopped: {}", params.bundle_id), &read)?;
        Ok(if stopped.read_once {
            tap_report::read_once(
                said,
                &read,
                ReadOnceAt::SimTerminate,
                app.driver().platform(),
            )
        } else {
            said
        })
    }

    #[tool(
        description = "Press a named key (return, delete, back, home, volume up, tab, escape, the arrows, maestro's spellings) or a combination (shift+tab, cmd+a). On an iPhone or iPad simulator the key goes where the device's keyboard state says: with a hardware keyboard set on through `smix sim settings --device <udid> hardware-keyboard=on` and reported connected, every key and combination is a hardware key; without that setting, whatever the device reports, return, space and delete are the software keyboard's, and tab, escape, the arrows and combinations are refused naming that setting. A key press never connects a keyboard. There, tab, return and shift+tab are read until the focus moves: verified: true when the focused element read after the key is another one than before, verified: false with the reason when it stayed, and lookedMs says how long it was read. back goes through the runner's back on either platform, which looks at the screen after it: verified: true when the runner saw the title or the screen change, verified: false with the runner's word when it settled another way, or when it did not say. Every other key answers at once, verified: false, with a why naming its kind of key. On Android, and on an Apple device whose runner reports no keyboard state, nothing is read around any key but back. Needs smix_use, then smix_launch_app."
    )]
    /// CLI: smix press-key
    async fn smix_press_key(
        &self,
        Parameters(params): Parameters<PressKeyParams>,
    ) -> Result<CallToolResult, McpError> {
        let asked: KeyAsked = params
            .key
            .parse()
            .map_err(|e: String| McpError::invalid_params(e, None))?;
        let app = self.bound_app().await?;
        key_report::press(&app, &asked, &params.key).await
    }
}

/// The error of `verb` whose act could not be made: its message, and the
/// data every failing tool gives; a failure that carries what it read
/// gives that reading too, with its why.
pub(crate) fn failure(verb: &str, e: &smix_sdk::ExpectationFailure) -> McpError {
    let data = match e.read.clone() {
        Some(read) => differed(verb, e, read),
        None => Some(serde_json::Value::Object(read_back::failed_data(
            verb, e.cause, None,
        ))),
    };
    McpError::internal_error(e.to_prompt(), data)
}

/// The data of `e`, which read `read`: the keys of a reading that differs.
fn differed(
    verb: &str,
    e: &smix_sdk::ExpectationFailure,
    read: ReadValue,
) -> Option<serde_json::Value> {
    read_back::differs_data(verb, &ReadBack::differs(e.cause, read, &*e.message))
}

/// `secret` may be left out of a call that types one: no text is said.
impl std::fmt::Debug for FillParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let FillParams {
            target,
            text: _,
            reads,
            secret,
            force_key_events,
        } = self;
        f.debug_struct("FillParams")
            .field("target", target)
            .field("text", &format_args!(".."))
            .field("reads", &reads.as_ref().map(|_| format_args!("..")))
            .field("secret", secret)
            .field("force_key_events", force_key_events)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use crate::FillParams;
    use smix_runner_wire::ReadValue;
    use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

    #[test]
    fn a_failure_that_read_something_gives_its_reading_and_why() {
        let mut e = ExpectationFailure::new(FailureInit {
            message: "stopping com.example.app: still has a process".into(),
            ..FailureInit::caused_by(smix_sdk::Cause::Device)
        });
        e.read = Some(ReadValue::flag(true));
        let data = super::failure("smix_launch_app", &e)
            .data
            .expect("the error's data");
        let keys: Vec<&str> = data
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            ["cause", "ok", "read", "readOutcome", "verb", "why"],
            "{data}"
        );
        assert_eq!(data["readOutcome"], "differs", "{data}");
        assert_eq!(data["read"], serde_json::json!(true), "{data}");
        assert_eq!(data["why"], e.message, "{data}");
        let mut unread = e.clone();
        unread.read = None;
        let data = super::failure("smix_launch_app", &unread)
            .data
            .expect("the error's data");
        assert_eq!(
            data.as_object().map(serde_json::Map::len),
            Some(3),
            "{data}"
        );
    }

    #[test]
    fn a_fill_printed_for_debugging_says_its_field_and_not_its_text() {
        for secret in [true, false] {
            let given: FillParams = serde_json::from_value(serde_json::json!({
                "target": { "id": "password-field" },
                "text": "hunter2-secret",
                "reads": "hunter2-secret",
                "secret": secret,
                "forceKeyEvents": true,
            }))
            .expect("a fill");
            let said = format!("{given:?}");
            assert!(!said.contains("hunter2"), "{said}");
            for other in [
                "password-field",
                "text",
                "reads: Some(",
                &format!("secret: Some({secret})"),
                "force_key_events: true",
            ] {
                assert!(said.contains(other), "{other} is missing: {said}");
            }
        }
    }
}
