use super::*;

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
    let d = driver_for(platform, port);
    let (outcome, captured) = smix_sdk::tap_then_capture_with(d.as_ref(), &selector)
        .await
        .map_err(|e| ActError::Transport(e.to_prompt()))?;
    // Only now: a tap that failed returned above, so nothing on disk can
    // be mistaken for a picture of something that happened.
    std::fs::write(out, &captured.png)
        .map_err(|e| ActError::Transport(format!("write {}: {e}", out.display())))?;
    println!(
        "tapped: {selector_str} — frame via {} {} ms later, {} bytes to {}",
        captured.via,
        captured.gap_ms,
        captured.png.len(),
        out.display()
    );
    if let smix_driver::ActVerdict::Unconfirmable(why) = &outcome.verdict {
        println!("  not verified: {why}");
    }
    Ok(())
}

pub async fn cmd_tap(
    selector_str: String,
    port: u16,
    platform: Platform,
    ocr_locales: Vec<String>,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    let d = driver_for(platform, port);
    if let Some(needle) = ocr_needle(&selector) {
        return match ocr_frame(d.as_ref(), needle, &ocr_locales).await? {
            Some(f) => {
                d.tap_at_norm_coord(f.mid_x(), f.mid_y())
                    .await
                    .map_err(|e| ActError::Transport(e.to_prompt()))?;
                println!(
                    "tapped: ocrText={needle} at ({:.3}, {:.3}) — not verified: an OCR hit is a text frame, not a resolved element",
                    f.mid_x(),
                    f.mid_y()
                );
                Ok(())
            }
            None => Err(ActError::Timeout {
                selector: format!("ocrText:{needle}"),
                timeout_ms: 0,
            }),
        };
    }
    if let Selector::Point { nx, ny } = selector {
        return crate::drag_cmd::tap_point(d.as_ref(), nx, ny).await;
    }
    let outcome = d
        .tap(&selector, None)
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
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
    if let smix_driver::ActVerdict::Unconfirmable(why) = &outcome.verdict {
        println!("  not verified: {why}");
    }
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
    let node = d
        .find_one(&selector, None)
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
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
    port: u16,
    platform: Platform,
    set: bool,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    if ocr_needle(&selector).is_some() {
        return Err(ActError::BadSelector(
            selector_str.clone(),
            "an OCR hit is a text frame on the screen, not a field with a value — find it with `smix find ocrText:…` or tap it, then act on \
             what the tap put on screen"
                .into(),
        ));
    }
    if matches!(selector, Selector::Point { .. }) {
        return Err(ActError::BadSelector(
            selector_str.clone(),
            "a point names a place, not an element, so there is nothing here to \
             fill. Only `smix tap` takes one"
                .into(),
        ));
    }
    let d = driver_for(platform, port);
    // Same rule as the SDK: a named field is replaced, the focused one
    // is typed into. See `App::fill`.
    let names_a_field = !matches!(selector, smix_selector::Selector::Focused { .. });
    let entered = if set {
        d.set_text(&selector, &text, None, names_a_field).await
    } else {
        d.fill(&selector, &text, None, names_a_field).await
    };
    entered
        // Same refusal, same sentence, one definition of it — see
        // `smix_sdk::focused_fill_refusal`.
        .map_err(|e| {
            if names_a_field {
                e
            } else {
                smix_sdk::focused_fill_refusal(e)
            }
        })
        // a runner's refusal quotes what it typed and what the field held
        .map_err(|e| ActError::Transport(format!("{}", e.without_secret(&text))))?;
    // The value never comes back out. smix's output is a transcript that
    // persists and is read by an AI, so a password typed through here
    // would live in the record forever — and it did: a staging account's
    // password reached a session log on 2026-08-09 because this line
    // echoed what the caller had deliberately kept in a shell variable.
    //
    // Not a `--secret` flag and not secure-field detection: a default
    // that protects you only when you remember to ask for it is not a
    // default, and detection fails open on the fields it cannot read.
    // The length is confirmation enough — the caller already knows the
    // value, and what they need to know is that it arrived whole.
    let how = if set {
        ", set without the keyboard"
    } else {
        ""
    };
    println!(
        "filled {selector_str} ({} chars{how})",
        text.chars().count()
    );
    Ok(())
}

/// `smix press-key <key-name>` — press a key named as a flow's
/// `pressKey` names it ([`KeyName::from_name`]).
pub async fn cmd_press_key(key_str: String, port: u16, platform: Platform) -> Result<(), ActError> {
    let key = KeyName::from_name(&key_str)
        .map_err(|e| ActError::BadSelector(format!("key:{key_str}"), e.to_string()))?;
    let d = driver_for(platform, port);
    d.press_key(key)
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
    println!("pressed key:{key_str}");
    Ok(())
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
    .map_err(|e| ActError::Transport(format!("{e}")))?;
    println!("scrolled {direction_str} to {selector_str}");
    Ok(())
}

/// Swipe between two normalised points.
///
/// The authorised coordinate escape hatch for swipe (§9 #3), on the
/// same grounds as tap's: a screen with nothing nameable to swipe
/// between leaves a flow author with no other move. Two points rather
/// than one, because a swipe is a path — tap's single-point shape does
/// not describe it.
pub async fn cmd_swipe_between(
    from: &str,
    to: &str,
    port: u16,
    platform: Platform,
) -> Result<(), ActError> {
    // The same parser the `point:` selector uses, so `50%,80%` and
    // `0.5,0.8` mean the same thing here as everywhere else and pixels
    // are refused with the same sentence.
    let from_pt = smix_selector::point_from_str(from)
        .map_err(|why| ActError::BadSelector(format!("--from {from}"), why))?;
    let to_pt = smix_selector::point_from_str(to)
        .map_err(|why| ActError::BadSelector(format!("--to {to}"), why))?;
    let d = driver_for(platform, port);
    d.swipe_at_norm_coord(from_pt, to_pt)
        .await
        .map_err(|e| crate::swipe_cmd::refused(e, from_pt, to_pt))?;
    println!(
        "swiped ({:.3}, {:.3}) → ({:.3}, {:.3})",
        from_pt.0, from_pt.1, to_pt.0, to_pt.1
    );
    Ok(())
}

/// `smix swipe --direction <direction>` — one swipe across the middle of
/// the screen, the finger travelling `direction`: the gesture a flow's
/// `swipe: { direction }` sends, on either platform.
pub async fn cmd_swipe(
    direction_str: String,
    port: u16,
    platform: Platform,
) -> Result<(), ActError> {
    let direction = parse_direction(&direction_str).ok_or_else(|| {
        ActError::BadSelector(
            format!("direction:{direction_str}"),
            "expected up / down / left / right".into(),
        )
    })?;
    let d = driver_for(platform, port);
    let (from, to) = direction.finger_path();
    d.swipe_at_norm_coord(from, to)
        .await
        .map_err(|e| crate::swipe_cmd::refused(e, from, to))?;
    println!("swiped {direction_str}");
    Ok(())
}

/// What `smix system-popups --json` prints beside `ok`: the list the runner
/// gave, under `popups`.
pub(crate) fn popups_fields<T: serde::Serialize>(
    popups: &[T],
) -> serde_json::Map<String, serde_json::Value> {
    crate::outcome::fields!({ "popups": popups })
}

/// `smix system-popups [--json]` — print the runner's current SpringBoard
/// system-popup list (camera permission alerts, "Open in `<App>`?", etc.).
/// `--json` emits the wire JSON; default emits a pretty-printed Debug
/// summary keyed by popup id + buttons.
pub async fn cmd_system_popups(json: bool, port: u16) -> Result<(), ActError> {
    let d = SimctlDriver::new(runner_client(port));
    let popups = d
        .system_popups(None)
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
    if json {
        crate::outcome::print_read(true, &popups_fields(&popups));
    } else {
        if popups.is_empty() {
            println!("(no system popups in scope)");
        } else {
            println!("{popups:#?}");
        }
    }
    Ok(())
}

/// `smix system-popup-action` — press a named button on a SpringBoard
/// popup. Both ids come from `smix system-popups` output. Exit is an
/// error when the runner reports no such popup/button (404), so shell
/// callers can branch on it.
pub async fn cmd_system_popup_action(
    popup_id: &str,
    button_id: &str,
    port: u16,
) -> Result<(), ActError> {
    let d = SimctlDriver::new(runner_client(port));
    let pressed = d
        .system_popup_action(popup_id, button_id)
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
    if !pressed {
        return Err(ActError::Transport(format!(
            "no popup {popup_id:?} with button {button_id:?} — list current \
             popups via `smix system-popups`"
        )));
    }
    println!("pressed: {button_id} on {popup_id}");
    Ok(())
}

/// `smix hide-keyboard` — dismiss the soft keyboard if visible.
pub async fn cmd_hide_keyboard(port: u16, platform: Platform) -> Result<(), ActError> {
    let d = driver_for(platform, port);
    let how = d
        .hide_keyboard_saying()
        .await
        .map_err(|e| ActError::Transport(format!("{e}")))?;
    match how {
        Some(how) => println!("keyboard hidden — {how}"),
        None => println!("keyboard hidden"),
    }
    Ok(())
}
