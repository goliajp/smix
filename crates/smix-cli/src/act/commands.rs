use super::*;
use crate::outcome::{Fields, fields};
use smix_driver::looked::Unverified;
use smix_runner_wire::typed::{Held, TypedAsk, TypedRead};
use smix_runner_wire::{READ, READ_OUTCOME, ReadOutcome};
use smix_selector_resolver::failure::{ExpectationFailure, typed_without_secret};

/// `smix tap <selector>` — host-resolve + tap_at_norm_coord on the running
/// runner. Routes through `SimctlDriver::tap` so id/label/role selectors
/// resolve via the /tree path (swift /tap only supports text selectors).
/// `smix tap <selector> --then-screenshot <out>`.
///
/// The tap and the frame in one command, in that order. What this saves
/// is not wire time — a tap is about 336 ms and a frame from the runner
/// about 88 ms, and a UI that hides itself after three seconds outlives
/// both. It saves the gap between two commands, which is where the
/// seconds actually went for the consumer who asked for it.
pub async fn cmd_tap_then_screenshot(
    selector_str: String,
    port: u16,
    platform: Platform,
    out: &std::path::Path,
    timeout_ms: Option<u64>,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    if ocr_needle(&selector).is_some() {
        return Err(ActError::BadSelector(
            selector_str,
            "--then-screenshot needs a selector the tree can resolve. An \
             ocrText hit is a text frame rather than a resolved element, \
             so there would be nothing to say about where the touch \
             landed — which is why this command takes no --ocr-locale"
                .to_string(),
        ));
    }
    let bound = tap_look::bound(&selector_str, &selector, timeout_ms)?;
    let d = driver_for(platform, port);
    let began = std::time::Instant::now();
    let (outcome, captured) = smix_sdk::tap_then_capture_with(d.as_ref(), &selector, bound)
        .await
        .map_err(|e| tap_look::not_there(ActError::prompt(e), bound, began.elapsed()))?;
    // Only now: a tap that failed returned above, so nothing on disk can
    // be mistaken for a picture of something that happened.
    std::fs::write(out, &captured.png).map_err(|e| {
        ActError::said(
            smix_error::Cause::Host,
            format!("write {}: {e}", out.display()),
        )
    })?;
    println!(
        "tapped: {selector_str} — frame via {} {} ms later, {} bytes to {}",
        captured.via,
        captured.gap_ms,
        captured.png.len(),
        out.display()
    );
    changes::TAP
        .done(acted_on(), hit_check(&outcome.verdict))
        .print();
    Ok(())
}

pub async fn cmd_tap(
    selector_str: String,
    port: u16,
    platform: Platform,
    ocr_locales: Vec<String>,
    timeout_ms: Option<u64>,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    let bound = tap_look::bound(&selector_str, &selector, timeout_ms)?;
    let d = driver_for(platform, port);
    if let Some(needle) = ocr_needle(&selector) {
        return tap_look::tap_ocr(d.as_ref(), needle, &ocr_locales, bound).await;
    }
    let began = std::time::Instant::now();
    if let Selector::Point { nx, ny } = selector {
        return crate::drag_cmd::tap_point(d.as_ref(), nx, ny).await;
    }
    let outcome = d
        .tap_for(&selector, None, bound)
        .await
        .map_err(|e| tap_look::not_there(ActError::line(e), bound, began.elapsed()))?;
    // Say what the touch landed on, not just that one was sent.
    //
    // A consumer hit "the step is green and the app did nothing" three
    // times in one effort, and all three times the touch HAD arrived —
    // the fault was downstream, in a counter, a no-op navigate, and an
    // inter-tap window. Each time the green step was read as "smix did
    // not deliver it" and sent them upstream first, ~13 rounds in
    // total. A pass that shows its evidence points the other way.
    println!("tapped {selector_str}");
    if !outcome.observed.is_empty() {
        let inside: Vec<String> = outcome
            .in_front()
            .map(|e| {
                if !e.identifier.is_empty() {
                    e.identifier.clone()
                } else if !e.label.is_empty() {
                    format!("{:?}", e.label)
                } else {
                    "<unnamed>".to_string()
                }
            })
            .collect();
        // "aimed", not "landed". What the runner computed is geometry —
        // every named element whose frame contains the point, as the
        // snapshot describes it. A landscape screen returns exactly this
        // line for a touch that never moves a pixel: the point is worked
        // out in the app's space and delivered stamped with the device's.
        println!("  aimed inside: {}", inside.join(" < "));
    }
    changes::TAP
        .done(acted_on(), hit_check(&outcome.verdict))
        .print();
    Ok(())
}

/// What `smix find --json` prints beside `ok`. Not finding the element is
/// an answer, so `ok` does not follow `exists`. `reachable` is whether a
/// tap would get to it, null when the reader that found it cannot say.
pub(crate) fn find_fields(
    selector: &str,
    exists: bool,
    reachable: Option<bool>,
) -> serde_json::Map<String, serde_json::Value> {
    crate::outcome::fields!({ "exists": exists, "selector": selector, "reachable": reachable })
}

fn said_whether_it_exists(selector: &str, exists: bool, reachable: Option<bool>) {
    if crate::outcome::json() {
        crate::outcome::print_read(true, &find_fields(selector, exists, reachable));
    }
    println!("exists={exists}");
    if reachable == Some(false) {
        println!(
            "reachable=false  it is on screen and something is on top of it; \
             a tap here would be refused"
        );
    }
}

/// `smix find <selector>` — boolean existence probe. Same routing path as
/// `smix tap`: text → swift /find shortcut, anything else → /tree resolve.
pub async fn cmd_find(
    selector_str: String,
    port: u16,
    platform: Platform,
    ocr_locales: Vec<String>,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    if matches!(selector, Selector::Point { .. }) {
        return Err(ActError::BadSelector(
            selector_str.clone(),
            "a point names a place, not an element, so there is nothing here to \
             find. Only `smix tap` takes one"
                .into(),
        ));
    }
    let d = driver_for(platform, port);
    if let Some(needle) = ocr_needle(&selector) {
        let exists = ocr_frame(d.as_ref(), needle, &ocr_locales).await?.is_some();
        said_whether_it_exists(&selector_str, exists, None);
        return Ok(());
    }
    // Existence and reach are two facts, and `find` answers the first.
    //
    // It keeps answering `exists=true` for a control behind a modal,
    // because it IS there — changing that would be a different lie. What
    // it adds is the second fact, so a reader is not left to discover it
    // from a tap that gets refused a moment later.
    // A miss on a screen without the app is no answer: it is looked at
    // again, and fails `SCREEN_NOT_READ` when the app does not come back.
    let node = match smix_driver::absence::found_now(d.as_ref(), &selector).await {
        Ok(node) => node,
        Err(e) if e.code == smix_error::FailureCode::ScreenNotRead => {
            let unread = e.unread_looks.unwrap_or(0);
            return Err(ActError::prompt(e).with_own("unreadLooks", unread.into()));
        }
        Err(e) => return Err(ActError::line(e)),
    };
    let reachable = node.as_ref().and_then(|n| n.hittable);
    said_whether_it_exists(&selector_str, node.is_some(), reachable);
    Ok(())
}

/// `smix fill <selector> --text <text>` — type `text` into the matched field.
/// Mirrors maestro `inputText:`. `set` puts it in without the keyboard,
/// as a flow's `method: setText` does.
pub async fn cmd_fill(
    selector_str: String,
    text: String,
    ask: TypedAsk,
    port: u16,
    platform: Platform,
    set: bool,
) -> Result<(), ActError> {
    let selector = field_named(&selector_str, "fill")?;
    let d = driver_for(platform, port);
    // Same rule as the SDK: a named field is replaced, the focused one
    // is typed into. See `App::fill`.
    let names_a_field = !matches!(selector, smix_selector::Selector::Focused { .. });
    let look = TargetLook::usual();
    let entered = if set {
        d.set_text(&selector, &text, &ask, None, names_a_field, look)
            .await
    } else {
        d.fill_for(&selector, &text, &ask, None, names_a_field, look)
            .await
    };
    let read = entered.map_err(|e| {
        let e = if names_a_field {
            e
        } else {
            smix_sdk::focused_fill_refusal(e)
        };
        let e = in_this_surface_s_words(e, platform);
        // smix never quotes the input itself; only a differing read from a
        // plain field may be shown, and either environment flag hides it
        let e = e.without_typed(&text);
        let secrets: Vec<&str> = ask.secrets(&text).collect();
        let e = secrets.iter().fold(e, |e, secret| e.without_secret(secret));
        fill_failure(e.without_what_is_left(&secrets))
    })?;
    let read = ask.secrets(&text).fold(read, typed_without_secret);
    let selector_said = super::clear::field_said(&selector_str, &text, &ask);
    let how = if set {
        ", set without the keyboard"
    } else {
        ""
    };
    let chars = text.chars().count();
    println!("filled {selector_said} ({chars} chars{how})");
    print_fill(&read);
    Ok(())
}

impl Fields for Held {}

fn fill_fields(read: &TypedRead) -> serde_json::Map<String, serde_json::Value> {
    let mut own = fields!({ "identifiedBy": read.identified_by() });
    if let Some(focus) = read.focus_judged() {
        own.insert("focusJudged".into(), serde_json::json!(focus));
    }
    if let Some(by) = read.cleared_by() {
        own.insert("clearedBy".into(), serde_json::json!(by));
    }
    own
}

fn print_fill(read: &TypedRead) {
    let verified = match read.read_outcome() {
        ReadOutcome::Matched => Verified::read_as_asked(read),
        ReadOutcome::Unread => {
            let why = read.why().unwrap_or_default();
            match read.last_reads() {
                Some([older, newer]) => {
                    Verified::from(Unverified::still_changing(why, older, newer))
                }
                None => Verified::unread(why),
            }
        }
        ReadOutcome::Differs => unreachable!("the driver returns a differing read as a failure"),
    };
    let mut own = fill_fields(read);
    if let Some(warning) = read.warning() {
        eprintln!("warning: {warning}");
        own.insert("warning".into(), warning.into());
    }
    let mut result = changes::FILL.done(acted_on(), verified).with(&own);
    if let Some(before) = read.before() {
        result = result.before(before);
    }
    result.after_read(read.after()).print();
}

/// `failure` with the hint naming the flag of this surface; made before
/// anything is masked in it.
pub(super) fn in_this_surface_s_words(
    failure: ExpectationFailure,
    platform: Platform,
) -> ExpectationFailure {
    smix_sdk::key_events_hint(failure, platform, Some("pass --force-key-events"))
}

pub(super) fn fill_failure(failure: ExpectationFailure) -> ActError {
    let Some(read) = failure.typed.as_ref() else {
        return ActError::line(failure);
    };
    let mut own = fill_fields(read);
    // a failure that carries the value read prints its reading itself
    let said_here = failure.read.is_none();
    if said_here {
        own.insert(READ_OUTCOME.into(), serde_json::json!(read.read_outcome()));
    }
    own.extend(fields!({ "before": read.before() }));
    if let Some(value) = read.read_value().filter(|_| said_here) {
        own.insert(READ.into(), serde_json::json!(value));
    }
    let after = read.remains().or(read.after()).cloned();
    ActError::Failed {
        said: failure.to_string(),
        failure: Box::new(failure),
        after: None,
        own,
    }
    .read_after(after.as_ref())
}

/// `smix scroll <selector> --direction <up|down|left|right>` — swipe
/// until the selector's target is wholly in view. `ocrText:` works: the
/// loop reads the tree and then OCR after every swipe.
pub async fn cmd_scroll(
    selector_str: String,
    direction_str: String,
    port: u16,
    platform: Platform,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    if matches!(selector, Selector::Point { .. }) {
        return Err(ActError::BadSelector(
            selector_str.clone(),
            "a point names a place, not an element, so there is nothing here to \
             scroll to. Only `smix tap` takes one"
                .into(),
        ));
    }
    let direction = parse_direction(&direction_str).ok_or_else(|| {
        ActError::BadSelector(
            format!("direction:{direction_str}"),
            "expected up / down / left / right".into(),
        )
    })?;
    let d = driver_for(platform, port);
    smix_driver::scroll_until(
        d.as_ref(),
        &selector,
        direction,
        &smix_driver::ScrollUntil::default(),
    )
    .await
    .map_err(ActError::line)?;
    println!("scrolled {direction_str} to {selector_str}");
    let verified = scrolled_to(ocr_needle(&selector).is_some());
    changes::SCROLL.done(acted_on(), verified).print();
    Ok(())
}

/// `smix hide-keyboard` — dismiss the soft keyboard if visible.
pub async fn cmd_hide_keyboard(port: u16, platform: Platform) -> Result<(), ActError> {
    let d = driver_for(platform, port);
    let how = match d.hide_keyboard_saying().await {
        Ok(how) => how,
        // refused: what the tree holds now is what the refusal is about
        Err(e) => {
            let read = keyboard_now(d.as_ref()).await;
            return Err(ActError::line(e).read_after(read.as_ref()));
        }
    };
    match how {
        Some(how) => println!("keyboard hidden — {how}"),
        None => println!("keyboard hidden"),
    }
    let (after, verified) =
        keyboard_left(d.as_ref(), smix_driver::keyboard_left::LEAVES_WITHIN).await;
    changes::HIDE_KEYBOARD
        .done(acted_on(), verified)
        // a bare port is driven as iOS whatever is there, and either platform reads once
        .read_at_on(
            crate::outcome::read_once::ReadOnceAt::HideKeyboard,
            platform,
        )
        .after_read(after.as_ref())
        .print();
    Ok(())
}
