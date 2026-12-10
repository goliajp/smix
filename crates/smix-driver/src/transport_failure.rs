use crate::*;
use smix_error::Cause;

/// The /tap, /double-tap and /long-press routes decode ONLY a plain
/// literal `selector.text` — the Swift side has no resolver for id /
/// label / role / regex forms, and silently drops modifiers. Reject
/// those here, before the wire: they used to go out anyway, 400, and
/// then burn the full 5s transport-retry budget before surfacing an
/// unrelated-looking error (or, for a modifier, tap the wrong element).
/// Forms the runner-side routes can resolve on their own.
///
/// Named for what it admits rather than what it refuses: the old name
/// said "plain text" while the set was always narrower than that
/// phrase and is now wider. text / id / label are exactly what the
/// runner's NSPredicate expresses directly.
///
/// Everything else stays host-side deliberately. Regex needs the
/// pattern semantics, roles need the rawType→Role table, and spatial
/// or index modifiers need the tree walk — putting any of them behind
/// this wire would mean one contract with two implementations, one of
/// them inside XCUITest where it cannot be tested the same way.
///
/// Public so a gate can ask this rule directly instead of restating
/// it. A restatement would drift the first time the set widened, which
/// is how the actions guide came to document a pairing this had always
/// refused. Not part of the supported surface — hidden from the docs
/// and free to change with the routes it guards.
#[doc(hidden)]
pub fn require_runner_resolvable_selector(
    selector: &Selector,
    route: &str,
) -> Result<(), ExpectationFailure> {
    let default_modifiers = smix_selector::Modifiers::default();
    let ok = match selector {
        Selector::Text { text, modifiers } => {
            matches!(text, smix_selector::Pattern::Text(_)) && *modifiers == default_modifiers
        }
        Selector::Id { modifiers, .. } | Selector::Label { modifiers, .. } => {
            *modifiers == default_modifiers
        }
        _ => false,
    };
    if ok {
        return Ok(());
    }
    Err(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!(
            "{route} resolves text, id and label selectors runner-side; it \
             does not take regex patterns, roles, or spatial/index modifiers. \
             Those resolve against the full tree, which only the host has — \
             use the default tap (host-side resolve) for them."
        ),
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    }))
}

/// The code for a runner that could not snapshot the app, by the cause it
/// read from `XCUIApplication.state`: the app gone, or not in front, is a
/// fact about the app; any other category, known or not, is the reading
/// failing.
fn code_for_unavailable(category: Option<&str>) -> FailureCode {
    match category {
        Some("not-running" | "crashed-during-init") => FailureCode::AppNotRunning,
        Some("in-background") => FailureCode::AppNotInForeground,
        _ => FailureCode::DriverError,
    }
}

const NO_RUNNER_ON_THE_PORT: &str = "start one with `smix runner up --device <device>`; if one is up on another port, set SMIX_RUNNER_PORT to that port";

/// Whose failure a runner call that did not come back is, as far as the
/// error itself says. Nothing answering the port and a wait this side
/// gave up on are the machine's; a step too long for one request is the
/// flow's; a runner that hung up or named a refusal does not say whose.
pub fn transport_cause(e: &RunnerTransportError) -> Cause {
    match e {
        RunnerTransportError::Unreachable { .. } => Cause::Host,
        RunnerTransportError::FetchFailed { source, .. } if source.is_connect() => Cause::Host,
        RunnerTransportError::OutlastsTheRunner { .. } => Cause::Flow,
        RunnerTransportError::SentWithoutAnswer { .. } => {
            if e.unanswered_because_the_host_stopped_waiting() == Some(true) {
                Cause::Host
            } else {
                Cause::Unknown
            }
        }
        RunnerTransportError::RefusedNaming { .. } => Cause::Unknown,
        RunnerTransportError::AppUnavailable { category, .. } => {
            code_for_unavailable(category.as_deref()).usual_cause()
        }
        // the enum is non_exhaustive: a body that could not be read, a
        // status nobody named and whatever comes later are smix not
        // understanding its own runner
        _ => FailureCode::DriverError.usual_cause(),
    }
}

/// Whether `e` is the runner client saying no runner ever answered on the
/// port: the one error a command exits 6 for.
pub fn no_runner_answered(e: &RunnerTransportError) -> bool {
    match e {
        RunnerTransportError::Unreachable { .. } => true,
        // the enum is non_exhaustive: every other error, and one added
        // later, is of a runner that answered or of a request not sent,
        // and exits 1
        _ => false,
    }
}

/// The start of a failure built from a runner client's error: whose it
/// is, and whether it is of a runner that never answered. A site that
/// says the error in its own words spreads this under them, so the type
/// of the error outlives the sentence.
pub fn transport_init(e: &RunnerTransportError) -> FailureInit {
    FailureInit {
        no_runner_answered: no_runner_answered(e),
        ..FailureInit::caused_by(transport_cause(e))
    }
}

/// What a transport error means to a caller, in one place.
///
/// Exported rather than copied: a second translation of the same errors
/// drifts from this one, and the thing that drifts first is the hint —
/// which is the half a reader acts on.
pub fn transport_to_failure(e: RunnerTransportError) -> ExpectationFailure {
    let never = no_runner_answered(&e);
    let (code, hint) = match &e {
        RunnerTransportError::Unreachable { .. } => (
            FailureCode::DriverError,
            Some(NO_RUNNER_ON_THE_PORT.to_string()),
        ),
        // The runner could not snapshot the target app. When it said
        // why, that answer wins: it read `XCUIApplication.state` and
        // this side is guessing from a category string.
        //
        // The guess used to print regardless: against `not-running` its
        // three fixes are all wrong, and a reader following them re-sends a
        // header, adds `--activate` and foregrounds an app that is not
        // there, while the runner's own hint ("launch it again") sat above.
        RunnerTransportError::AppUnavailable {
            target,
            reason,
            category,
            hint,
            ..
        } => (
            code_for_unavailable(category.as_deref()),
            Some(match (category.as_deref(), hint.as_deref()) {
                (Some(cat), Some(h)) if cat != "unknown" => {
                    format!("the runner says {cat}: {h}")
                }
                _ => format!(
                    "runner reports snapshot_unavailable — target={} reason={}. \
                     Fix by (a) `smix run --app <BUNDLE>` so the client sends \
                     App-Bundle-Id header, or (b) `smix run --activate` so the runner \
                     auto-activates the target before snapshot, or (c) foreground the \
                     target app before invocation.",
                    target.as_deref().unwrap_or("<unknown>"),
                    reason.as_deref().unwrap_or("<no reason>"),
                ),
            }),
        ),
        // The runner answering "I looked and it is not there" is not the
        // transport failing, and the two want opposite fixes. It reached
        // callers as DRIVER_ERROR carrying the wire body verbatim —
        // `{"ok":false,"error":"not_found","selector":{"text":"_focused_"}}`
        // — which is an internal spelling shown to someone who cannot act
        // on it, under a code that says something is broken. Android has
        // always answered ELEMENT_NOT_FOUND to the same situation.
        //
        // Narrow on purpose: a 404 whose body does NOT say `not_found` is
        // a route this runner does not have, which is a version mismatch
        // and genuinely a driver error.
        RunnerTransportError::NonSuccessStatus { status, body, .. }
            if *status == 404 && body.contains("\"not_found\"") =>
        {
            (FailureCode::ElementNotFound, None)
        }
        // Nothing answered the port. Said plainly, because the shape a
        // reader meets is seven steps in a row each reporting
        // `error sending request for url (http://127.0.0.1:22089/tree)`
        // — which reads as seven problems and is one: the runner is not
        // there any more. A consumer spent a while on that before
        // finding the real cause (an AVD with 500 MB free; the system
        // killed the instrumentation).
        //
        // Narrow on purpose. `is_connect` is the connection being
        // refused or reset; a timeout or a half-read body is a runner
        // that IS there and struggling, and telling that reader to
        // restart it would send them the wrong way.
        RunnerTransportError::FetchFailed { endpoint, source } if source.is_connect() => (
            FailureCode::DriverError,
            Some(format!(
                "nothing is listening for {endpoint} any more. The runner answered \
                 earlier in this run, so it went away mid-flight — on Android the \
                 usual cause is the system killing the instrumentation under memory \
                 pressure (check `adb logcat` for `binderDied`, and the emulator's \
                 RAM). Bring it back with `smix runner up`; every step after this \
                 one will report the same thing until you do."
            )),
        ),
        // The runner took the request and no answer came in time. It was
        // not sent again — a second copy of a tap or of typing is a second
        // action — so the step may be on the screen already, and "retry
        // it" by hand is how the text gets typed twice.
        // Refused before it was sent, so nothing happened on the device: the
        // step is too long for one request and has to be split.
        RunnerTransportError::OutlastsTheRunner { .. } => (
            FailureCode::DriverError,
            Some(
                "nothing was sent to the device. This step would take longer than the \
                 runner lets one request run — split it: type the text in two or more \
                 `inputText` steps, or use fewer taps per `repeat`."
                    .to_string(),
            ),
        ),
        e @ RunnerTransportError::SentWithoutAnswer { .. } => (
            FailureCode::DriverError,
            Some(
                if e.unanswered_because_the_host_stopped_waiting() == Some(true) {
                    "the runner took this step and did not answer in time, so it may \
                     already have happened on the device. It was not sent again, because a \
                     second tap or a second round of typing is not the same as one. Look at \
                     the screen before running it again; a device this slow to answer is \
                     usually a busy host."
                } else {
                    "the runner took this step and closed the connection without \
                     answering, so it may already have happened on the device and it was \
                     not sent again. A runner that hangs up mid-request has usually \
                     stopped or restarted: check that it is still up (`smix runner \
                     list`) and look at the screen before running the step again."
                }
                .to_string(),
            ),
        ),
        // The runner named its refusal, so the hint can name the next
        // step — and the two keyboard cases send a reader in opposite
        // directions, which is the whole reason the name exists.
        // Back went in and every look afterwards read the screen it
        // left: a judgement about the screen, and the one refusal of
        // `/back` a flow's `optional:` may skip. `couldNotSee` and
        // `notInjected` say nothing about the screen and stay below.
        RunnerTransportError::RefusedNaming { endpoint, kind, .. }
            if endpoint == "/back" && kind == "gaveUp" =>
        {
            (
                FailureCode::Timeout,
                Some(
                    "the back key went in and the screen read the same for the whole \
                     wait — the `saw` above holds the readings before and after. If the \
                     screenshot shows the screen did go back, the change was below what \
                     the runner reads; if not, the app kept the key (a dialog, a \
                     handler that swallows back)."
                        .to_string(),
                ),
            )
        }
        RunnerTransportError::RefusedNaming { kind, saw, .. } => (
            FailureCode::DriverError,
            Some(refusal_hint::hint(kind, saw)),
        ),
        _ => (FailureCode::DriverError, absent_route::hint_unasked(&e)),
    };
    // the runner's sentence names the app, its state and what is in front
    let (message, hint) = match (&e, code) {
        (
            RunnerTransportError::AppUnavailable { hint: Some(h), .. },
            FailureCode::AppNotInForeground,
        ) => (h.clone(), None),
        _ => (format!("{e}"), hint),
    };
    let cause = if code == FailureCode::DriverError {
        transport_cause(&e)
    } else {
        code.usual_cause()
    };
    ExpectationFailure::new(FailureInit {
        code: Some(code),
        message,
        hint,
        no_runner_answered: never,
        ..FailureInit::caused_by(cause)
    })
}

/// Extract the base text or id pattern from a Selector for suggestion
/// generation. Returns the literal string of the base form's pattern, or
/// None for selectors whose base doesn't have a literal target (anchor,
/// role-only, focused).
pub(crate) fn base_text_or_id(selector: &Selector) -> Option<String> {
    match selector {
        Selector::Text { text, .. } => match text {
            Pattern::Text(s) => Some(s.clone()),
            Pattern::Regex { regex, .. } => Some(regex.clone()),
        },
        Selector::Id { id, .. } => Some(id.clone()),
        Selector::Label { label, .. } => Some(label.clone()),
        Selector::Role { name, .. } => name.as_ref().map(|p| match p {
            Pattern::Text(s) => s.clone(),
            Pattern::Regex { regex, .. } => regex.clone(),
        }),
        Selector::Focused { .. } | Selector::Anchor { .. } => None,
        // LocalizedText should be desugared to Selector::Text at the
        // adapter layer before reaching the driver. Return None here
        // as the suggestion-hint fallback.
        Selector::LocalizedText { localized_text, .. } => {
            // Best-effort: return the "en" entry as a hint for AI-readable
            // suggestion output if available; else first table entry.
            localized_text
                .get("en")
                .or_else(|| localized_text.values().next())
                .cloned()
        }
        // The OcrText adapter dispatches OCR + tap_at_coord directly
        // and does not go through the driver host-resolve path.
        // base_text_or_id still returns ocr_text as an AI-readable
        // suggestion hint (e.g. for fallback-chain error reports).
        Selector::OcrText { ocr_text, .. } => Some(ocr_text.clone()),
        // AnchorRelative is an escape hatch family; the
        // adapter dispatches directly. Recurse into the anchor
        // sub-selector for the hint.
        Selector::AnchorRelative { anchor, .. } => base_text_or_id(anchor),
        // Point has no element text; report None (the suggestion hint
        // will look elsewhere).
        Selector::Point { .. } => None,
        Selector::Fallback { fallback } => fallback.first().and_then(base_text_or_id),
    }
}

// Only Text selectors with no spatial / index modifiers ride the runner
// `/find` route. Everything else (Id / Label / Role / Focused / Anchor,
// or Text augmented with below / near / nth / first / last / ancestor /
// ...) falls back to host-resolve in `find()` above. The ancestor
// modifier is included here — Apple element query has no parent-chain
// semantic, so ancestor-bearing selectors must host-resolve.
pub(crate) fn can_use_find_route(selector: &Selector) -> bool {
    let Selector::Text { text, modifiers } = selector else {
        return false;
    };
    // Regex patterns serialize as `{"regex": …, "flags": …}`
    // objects, which the runner /find route's decode (expecting
    // `selector.text` as a plain string) rejects with 400. A regex
    // Text selector dispatched here would therefore burn the full
    // transport-retry budget (~8 s) and surface a DriverError instead
    // of evaluating. Only literal patterns ride the live route; regex
    // falls back to host-resolve like every other complex shape.
    if !matches!(text, Pattern::Text(_)) {
        return false;
    }
    // `Modifiers::is_empty`, not a list of fields to exclude, because
    // that shape opts a new modifier IN by saying nothing — and `and`
    // (selector conjunction, v3.0) was opted in that way. The runner's
    // `/find` decodes `selector.text` and discards the rest, so
    // `text:Submit` conjoined with `id:save` would have matched on the
    // text alone and answered `found:true` with the conjunction never
    // evaluated. A wrong answer, delivered calmly. Three emitters held
    // their own copy of the same list and had drifted further.
    modifiers.is_empty()
}
