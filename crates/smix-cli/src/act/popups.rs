use super::*;
use crate::act::read_back::{title_of, titled};
use crate::outcome::looked;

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
/// callers can branch on it.
pub async fn cmd_system_popup_action(
    popup_id: &str,
    button_id: &str,
    port: u16,
) -> Result<(), ActError> {
    let d = SimctlDriver::new(runner_client(port));
    let listed = |popups: Vec<smix_runner_client::SystemPopup>| {
        let listed = popups.into_iter().map(|p| (p.id, p.title));
        listed.collect::<Vec<_>>()
    };
    // a list that cannot be read costs the verdict, not the press
    let before = d.system_popups(None).await.map(listed);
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
    let title = title_of(popup_id, &before);
    let after = looked::until(
        || async { d.system_popups(None).await.map(listed) },
        |after| !titled(title, after),
    )
    .await;
    let (before, after, verified) = popup_gone(popup_id, before, after);
    let mut result = changes::SYSTEM_POPUP_ACTION.done(acted_on(), verified);
    if let Some(before) = before {
        result = result.before(&before);
    }
    if let Some(after) = after {
        result = result.after(&after);
    }
    result.print();
    Ok(())
}
