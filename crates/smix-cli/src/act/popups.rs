use super::*;
use crate::act::read_back::{title_of, titled};
use crate::outcome::looked::Stayed;
use crate::outcome::read_once::{self, ReadOnceAt as At};
use smix_runner_wire::ReadValue;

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
    let popups = d.system_popups(None).await.map_err(ActError::line)?;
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
/// callers can branch on it. `said` is the platform the command line names:
/// it stands in for the device's own where the device is not known.
pub async fn cmd_system_popup_action(
    popup_id: &str,
    button_id: &str,
    timeout_ms: u64,
    port: u16,
    said: Option<Platform>,
) -> Result<(), ActError> {
    let d = SimctlDriver::new(runner_client(port));
    let listed = |popups: Vec<smix_runner_client::SystemPopup>| {
        let listed = popups.into_iter().map(|p| (p.id, p.title));
        listed.collect::<Vec<_>>()
    };
    // a list that cannot be read costs the verdict, not the press, and
    // ends the looking as a list without the popup in it would not
    let before = super::target_wait::target(
        timeout_ms,
        || async { Ok::<_, std::convert::Infallible>(d.system_popups(None).await.map(listed)) },
        |read| {
            read.as_ref()
                .map_or(true, |l| l.iter().any(|(id, _)| id == popup_id))
        },
    )
    .await
    .unwrap_or_else(|never| match never {});
    let pressed = d
        .system_popup_action(popup_id, button_id)
        .await
        .map_err(ActError::line)?;
    if !pressed {
        // the line names a popup or a button the screen does not have
        return Err(ActError::said(
            smix_error::Cause::Flow,
            format!(
                "no popup {popup_id:?} with button {button_id:?} — list current \
                 popups via `smix system-popups`"
            ),
        ));
    }
    println!("pressed: {button_id} on {popup_id}");
    // the popup leaves a moment after the press that dismissed it
    let title = title_of(popup_id, &before).map(str::to_owned);
    let device = acted_on();
    let on = device
        .as_ref()
        .map(|d| read_once::platform(d.kind))
        .or(said);
    let look = || async { d.system_popups(None).await.map(listed) };
    let gone = |after: &Vec<_>| !titled(title.as_deref(), after);
    let (after, took, lost) = if read_once::stays(At::SystemPopupAction, on) {
        // an app that asks again puts the popup back within a quarter second
        let (read, took) = looked::apart(looked::until_it_stays(look, gone).await);
        match read {
            Ok((list, Stayed::Lost(times))) => (Ok(list), took, Some(times)),
            Ok((list, Stayed::Stayed | Stayed::Never)) => (Ok(list), took, None),
            Err(e) => (Err(e), took, None),
        }
    } else {
        let (read, took) = looked::apart(looked::until(look, gone).await);
        (read, took, None)
    };
    let (before, after, mut verified) = popup_gone(popup_id, before, after);
    if let (Some(times), Some(title)) = (lost, title) {
        let was =
            format_args!("the popup titled {title:?} was read gone after {popup_id} was pressed");
        let now = format_args!("it is listed again");
        let why = looked::and_did_not_stay(was, times, now);
        verified = Verified::differs(smix_error::Cause::Device, ReadValue::flag(true), why);
    }
    let result = changes::SYSTEM_POPUP_ACTION.done(device, verified);
    let mut result = match on {
        Some(on) => result.read_at_on(At::SystemPopupAction, on),
        None => result.read_at(At::SystemPopupAction),
    }
    .looked(took);
    if let Some(before) = before {
        result = result.before(&before);
    }
    if let Some(after) = after {
        result = result.after(&after);
    }
    result.print();
    Ok(())
}
