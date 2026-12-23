//! `smix clear`, and the field a typing command names.

use super::commands::{fill_failure, in_this_surface_s_words};
use super::*;
use crate::outcome::fields;
use smix_driver::ClearRead;
use smix_runner_wire::typed::TypedAsk;

/// The field `said` names for `verb`, the focused one included; an OCR hit
/// and a point name no field.
pub(super) fn field_named(said: &str, verb: &str) -> Result<Selector, ActError> {
    if said == "focused" {
        return Ok(Selector::Focused {
            focused: smix_selector::True(true),
        });
    }
    let refused = |why| ActError::BadSelector(said.to_string(), why);
    let selector = parse_selector(said).map_err(refused)?;
    if ocr_needle(&selector).is_some() {
        return Err(refused(
            "an OCR hit is a text frame on the screen, not a field with a value — find it with `smix find ocrText:…` or tap it, then act on \
             what the tap put on screen"
                .into(),
        ));
    }
    if matches!(selector, Selector::Point { .. }) {
        return Err(refused(format!(
            "a point names a place, not an element, so there is nothing here to \
             {verb}. Only `smix tap` takes one"
        )));
    }
    Ok(selector)
}

/// `said`, the field a fill of `text` named, with a declared secret masked in
/// its value, or the whole value when that is a piece of it.
pub(super) fn field_said(said: &str, text: &str, ask: &TypedAsk) -> String {
    let unsaid = |value: &str| {
        ask.secrets(text).fold(value.to_string(), |value, secret| {
            smix_error::mask_declared_field(&value, secret)
        })
    };
    match said.split_once(':') {
        Some((kind, value)) => format!("{kind}:{}", unsaid(value)),
        None => said.to_string(),
    }
}

/// `smix clear <selector>`: empty the matched field, or the focused one.
pub async fn cmd_clear(
    selector_str: String,
    ask: TypedAsk,
    port: u16,
    platform: Platform,
) -> Result<(), ActError> {
    let selector = field_named(&selector_str, "clear")?;
    let d = driver_for(platform, port);
    let cleared = d
        .clear(&selector, &ask, None, TargetLook::usual())
        .await
        .map_err(|e| fill_failure(in_this_surface_s_words(e, platform)))?;
    println!("cleared {selector_str}");
    let verified = match &cleared.after {
        read @ ClearRead::Matched => Verified::read_as_asked(read),
        ClearRead::Unread { why, .. } => Verified::unread(why),
    };
    let mut own = fields!({});
    if let Some(focus) = cleared.focus_judged {
        own.insert("focusJudged".into(), serde_json::json!(focus));
    }
    if let Some(warning) = &cleared.warning {
        eprintln!("warning: {warning}");
        own.insert("warning".into(), warning.as_str().into());
    }
    let mut result = changes::CLEAR.done(acted_on(), verified);
    // an object of the command's own fields is never empty
    if !own.is_empty() {
        result = result.with(&own);
    }
    if let Some(before) = &cleared.before {
        result = result.before(before);
    }
    result.print();
    Ok(())
}
