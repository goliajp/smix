use super::*;

pub(super) fn summarize_on_screen_step(step: &Step) -> String {
    match step {
        Step::RepeatTap(crate::RepeatTapArgs { times, .. }) => format!("repeatTap x{times}"),
        Step::Drag(crate::DragArgs {
            from, to, hold_ms, ..
        }) => format!(
            "drag {} → {} (hold {hold_ms} ms)",
            smix_sdk::describe_selector(from),
            smix_sdk::describe_selector(to)
        ),
        Step::Pinch(crate::PinchArgs { spans, pan, .. }) => {
            let (a, b, unit) = match spans {
                smix_input::PinchSpans::Scales { from, to } => (*from, *to, "x"),
                smix_input::PinchSpans::Spans { from, to } => (*from, *to, " span"),
            };
            let drag = if pan.is_some() { " then drag" } else { "" };
            format!("pinch {a}{unit} → {b}{unit}{drag}")
        }
        Step::SwipeOver(crate::SwipeOverArgs { from, to, .. }) => format!(
            "swipe over element {:.0}%,{:.0}% → {:.0}%,{:.0}%",
            from.0 * 100.0,
            from.1 * 100.0,
            to.0 * 100.0,
            to.1 * 100.0
        ),
        Step::TapOn(crate::TapOnArgs { optional, .. }) => {
            if *optional {
                "tapOn (optional)".into()
            } else {
                "tapOn".into()
            }
        }
        Step::TapAtPoint(crate::TapAtPointArgs { nx, ny }) => {
            format!("tapAtPoint ({nx:.3}, {ny:.3})")
        }
        Step::WebViewEval(crate::WebViewEvalArgs { js, .. }) => {
            let preview = if js.len() > 40 { &js[..40] } else { js };
            format!("webview_eval `{preview}`")
        }
        Step::WaitForAnimationToEnd(..) => "waitForAnimationToEnd".into(),
        Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs { timeout_ms, .. }) => {
            format!("extendedWaitUntil (timeout {timeout_ms}ms)")
        }
        Step::AssertVisible(..) => "assertVisible".into(),
        Step::InputText(s) => format!("inputText ({} chars)", s.chars().count()),
        Step::InputSecret(crate::InputSecretArgs { selector, env, .. }) => match selector {
            Some(sel) => format!(
                "inputText secret {env} into {}",
                smix_sdk::describe_selector(sel)
            ),
            None => format!("inputText secret {env}"),
        },
        Step::InputTextInto(crate::InputTextIntoArgs { selector, text }) => {
            format!(
                "inputText into {selector:?} ({} chars)",
                text.chars().count()
            )
        }
        Step::SetText(crate::SetTextArgs { selector, text }) => match selector {
            Some(selector) => format!(
                "inputText into {selector:?}, set ({} chars)",
                text.chars().count()
            ),
            None => format!("inputText, set ({} chars)", text.chars().count()),
        },
        Step::PressKey(k) => format!("pressKey {k}"),
        Step::PressKeyCombo(c) => format!("pressKey {c}"),
        Step::ScrollUntilVisible(crate::ScrollUntilVisibleArgs {
            direction, opts, ..
        }) => {
            format!("scrollUntilVisible ({direction}){}", block_label(opts))
        }
        Step::EraseText(n) => format!("eraseText ({n} chars)"),
        Step::Swipe(crate::SwipeArgs { from, to }) => format!("swipe {from:?} -> {to:?}"),
        Step::AssertCondition(crate::AssertConditionArgs { condition }) => {
            format!("assertCondition {condition:?} [AI]")
        }
        Step::ExtractWithAI(crate::ExtractWithAIArgs { into, fields }) => {
            format!(
                "extractWithAI → {into} ({} field{}) [AI]",
                fields.len(),
                if fields.len() == 1 { "" } else { "s" }
            )
        }
        Step::Scroll => "scroll".into(),
        Step::HideKeyboard => "hideKeyboard".into(),
        Step::HoverOn(crate::HoverOnArgs { selector }) => {
            format!("hoverOn {}", smix_sdk::describe_selector(selector))
        }
        Step::HoverAway => "hoverAway".into(),
        Step::RightClickOn(crate::RightClickOnArgs { selector }) => {
            format!("rightClickOn {}", smix_sdk::describe_selector(selector))
        }
        Step::MouseWheel(crate::MouseWheelArgs {
            selector,
            up,
            notches,
            ctrl,
        }) => format!(
            "mouseWheel {} {} {notches}{}",
            smix_sdk::describe_selector(selector),
            if *up { "up" } else { "down" },
            if *ctrl { " ctrl" } else { "" }
        ),
        Step::MouseDrag(crate::MouseDragArgs { from, to }) => match to {
            crate::MouseDragTo::Element(sel) => format!(
                "mouseDrag {} to {}",
                smix_sdk::describe_selector(from),
                smix_sdk::describe_selector(sel)
            ),
            crate::MouseDragTo::ByDp((x, y)) => format!(
                "mouseDrag {} by {x},{y} dp",
                smix_sdk::describe_selector(from)
            ),
        },
        Step::AssertNotVisible(..) => "assertNotVisible".into(),
        Step::Back(_) => "back".to_string(),
        Step::SetClipboard(s) => format!("setClipboard ({} chars)", s.chars().count()),
        Step::PasteText(crate::PasteTextArgs { text }) => match text {
            Some(s) => format!("pasteText ({} chars)", s.chars().count()),
            None => "pasteText (from clipboard)".into(),
        },
        Step::CopyTextFrom(..) => "copyTextFrom".into(),
        Step::RememberBounds(..) => "rememberBounds".into(),
        Step::AssertBoundsUnchanged(..) => "assertBoundsUnchanged".into(),
        Step::NeverVisible(..) => "neverVisible".into(),
        Step::Stays(crate::StaysArgs {
            condition, span, ..
        }) => match span {
            crate::Span::For(ms) => format!("stays {} (for {ms}ms)", condition.key()),
            crate::Span::During(steps) => {
                format!("stays {} (during {} steps)", condition.key(), steps.len())
            }
        },
        Step::ExtendedWaitUntilShown(crate::ExtendedWaitUntilShownArgs { timeout_ms, .. }) => {
            format!("extendedWaitUntil shown (timeout {timeout_ms}ms)")
        }
        Step::DoubleTapOn(..) => "doubleTapOn".into(),
        Step::LongPressOn(crate::LongPressOnArgs { duration_ms, .. }) => {
            format!("longPressOn ({duration_ms}ms)")
        }
        Step::AssertTrue(..) => "assertTrue".into(),
        Step::ExpectSignal(crate::ExpectSignalArgs {
            regex, timeout_ms, ..
        }) => format!("expect.signal /{regex}/ timeoutMs={timeout_ms}"),
        Step::ExpectSignals(crate::ExpectSignalsArgs {
            signals,
            order,
            timeout_ms,
            ..
        }) => format!(
            "expect.signals ({} matcher{}, order={:?}) timeoutMs={timeout_ms}",
            signals.len(),
            if signals.len() == 1 { "" } else { "s" },
            order
        ),
        Step::ExpectLogClean => "expect.logClean".into(),
        _ => unreachable!("summarize_on_screen_step routed a step it does not take"),
    }
}
