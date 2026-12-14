use super::*;
use crate::act::read_back::{title_of, titled};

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
    timeout_ms: u64,
    port: u16,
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
    let title = title_of(popup_id, &before);
    let after = looked::until(
        || async { d.system_popups(None).await.map(listed) },
        |after| !titled(title, after),
    )
    .await;
    let took = after.as_ref().ok().map(|after| after.took);
    let after = after.map(|after| after.read);
    let (before, after, verified) = popup_gone(popup_id, before, after);
    let mut result = changes::SYSTEM_POPUP_ACTION
        .done(acted_on(), verified)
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
