//! `smix tree`: read the runner's tree and print it.

use crate::act::ActError;
use smix_driver::{SimctlDriver, bring_up};

/// `smix tree [--json]` — print the runner's current accessibility tree.
/// `--json` emits the wire-format JSON (large — typically 100KB+ for a
/// typical app screen); default emits an indented text outline keyed by
/// id + label per node.
/// Which reader `smix tree` asks. See the CLI's own enum for why a
/// caller would name one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeReader {
    Auto,
    Probe,
    A11y,
}

pub async fn cmd_tree(
    json: bool,
    port: u16,
    keyboard: bool,
    reader: TreeReader,
    ios: bool,
    device: Option<&str>,
) -> Result<(), ActError> {
    // The client rather than the driver, because the driver's `tree` hands
    // back the root alone and the source is the half a reader needs most
    // when the answer looks thin. A screen the accessibility reader has
    // gone blind on and a screen with nothing on it print identically
    // otherwise.
    let client = crate::runner_target::runner_client(port).with_probe_touch_areas(true);
    let mut perceived = match reader {
        TreeReader::Auto => client.get_tree(None).await,
        TreeReader::Probe => client.semantics_tree_only().await,
        TreeReader::A11y => client.accessibility_tree_only(None).await,
    }
    .map_err(ActError::transport)?;
    if !keyboard {
        collapse_keyboards(&mut perceived.root);
    }
    perceived.root = smix_screen::masked(&perceived.root);
    if json {
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Read<'a> {
            #[serde(flatten)]
            tree: &'a smix_runner_client::PerceivedTree,
            /// `null` for a tree that is not a window stack
            application_windows: Option<u32>,
            units_per_point: serde_json::Value,
        }
        impl crate::outcome::Fields for Read<'_> {}
        let units_per_point = units_per_point(&client, ios).await?.into();
        crate::outcome::print_read(
            true,
            &Read {
                tree: &perceived,
                application_windows: smix_screen::application_windows(&perceived.root),
                units_per_point,
            },
        );
    } else {
        // The accessibility reader's blind spot is a Compose dialog, and
        // the way out is an Android dependency: on iOS the note is noise.
        // Nor is it the story when the system's window is in front.
        crate::tree_note::centres_off_screen_hidden(&mut perceived.root);
        // a tree without the app's window says so first, in place of the
        // reader's caveat: what is missing is the app, not a dialog of it
        let unread = (reader != TreeReader::Probe)
            .then(|| smix_screen::unread_note(&perceived.root))
            .flatten();
        if let Some(note) = &unread {
            println!("# {note}");
        }
        if let Some(front) = crate::tree_note::system_in_front(&perceived.root, device) {
            println!("# {front}");
        } else if unread.is_none()
            && !ios
            && let Some(caveat) = perceived.caveat()
        {
            println!("# {caveat}");
        }
        print_tree_outline(&perceived.root, 0);
    }
    Ok(())
}

/// How many of `bounds`' units make one point (iOS) or dp (Android).
///
/// The iOS runner's tree is in points and it has no `/display`; Android's
/// readers report pixels, and its runner says the density. A runner smix
/// only assumed to be iOS (no registered kind, just a port) is still
/// asked, so an Android one reached that way is not reported as points.
async fn units_per_point(
    client: &smix_runner_client::HttpRunnerClient,
    ios: bool,
) -> Result<f64, ActError> {
    match client.display().await {
        Ok(d) => Ok(d.pixels_per_point),
        Err(smix_runner_client::RunnerTransportError::NonSuccessStatus { status: 404, .. })
            if ios =>
        {
            Ok(1.0)
        }
        Err(e) => Err(ActError::transport_saying(&e, no_density(&e))),
    }
}

/// Only the Android runner answers 501 `not_implemented`, to a path it does
/// not serve: one from before the route. Any other failure keeps its words.
fn no_density(e: &smix_runner_client::RunnerTransportError) -> String {
    match e {
        smix_runner_client::RunnerTransportError::NonSuccessStatus {
            status: 501, body, ..
        } if body.contains("not_implemented") => format!(
            "/display: {e} — the tree's bounds are in pixels and this runner does not say its \
             density; {} brings up a runner that does",
            bring_up::REPLACE_RUNNER_ANDROID
        ),
        _ => format!(
            "/display: {e} — whether the tree's bounds are in pixels or points was not read, \
             so the tree is not printed"
        ),
    }
}

/// Drop the keys under every keyboard, recording how many there were.
///
/// The keyboard node stays, and the outline prints the count next to
/// it, so the reader is told what was left out and can ask for it with
/// `--keyboard`. In `--json` the keys are simply absent — the keyboard
/// node's presence is the signal there.
pub(crate) fn collapse_keyboards(node: &mut smix_screen::A11yNode) -> usize {
    if smix_screen::is_keyboard(node) {
        let keys = smix_screen::subtree_len(node) - 1;
        node.children.clear();
        return keys;
    }
    node.children.iter_mut().map(collapse_keyboards).sum()
}

/// Helper for authoring subcommand to fetch the a11y
/// tree as raw JSON (bypasses print_tree_outline).
pub async fn fetch_tree_json(port: u16) -> Result<serde_json::Value, ActError> {
    let d = SimctlDriver::new(crate::runner_target::runner_client(port));
    let tree = d.tree(None).await.map_err(ActError::line)?;
    serde_json::to_value(&tree)
        .map_err(|e| ActError::said(smix_error::Cause::Smix, format!("serialize tree: {e}")))
}

pub(crate) fn outline_line(node: &smix_screen::A11yNode, depth: usize) -> String {
    let indent = "  ".repeat(depth);
    let id = node.identifier.as_deref().unwrap_or("");
    let label = node.label.as_deref().unwrap_or("");
    let text = node.text.as_deref().unwrap_or("");
    let visible = if node.visible { "✓" } else { "·" };
    let note = if smix_screen::is_keyboard(node) && node.children.is_empty() {
        "  (keys collapsed — --keyboard to include them)"
    } else if node.hittable == Some(false) {
        // on the screen, under something drawn over it: a sheet, a card
        "  (covered — a touch does not reach it)"
    } else {
        ""
    };
    // Print text only when it carries something. iOS puts its semantics in
    // label/value/title and leaves text empty; Android puts it in text with
    // label often empty. Appending unconditionally would fill iOS output
    // with `text=""` noise; the guard keeps iOS unchanged and surfaces
    // Android's text (the ⑤ that made SUBMIT invisible in the human tree).
    let text_field = if text.is_empty() {
        String::new()
    } else {
        format!(" text={text:?}")
    };
    format!("{indent}{visible} id={id:?} label={label:?}{text_field}{note}")
}

pub(crate) fn print_tree_outline(node: &smix_screen::A11yNode, depth: usize) {
    println!("{}", outline_line(node, depth));
    for child in &node.children {
        print_tree_outline(child, depth + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runner_with_no_density_is_replaced_by_the_command_for_its_platform() {
        let e = smix_runner_client::RunnerTransportError::NonSuccessStatus {
            endpoint: "/display".into(),
            status: 501,
            body: r#"{"error":"not_implemented"}"#.into(),
        };
        let said = no_density(&e);
        let android = "`smix runner down --device <device>`, then `smix runner up --device \
                       <device> --platform android --app <bundle-id>` brings up a runner that does";
        assert!(said.ends_with(android), "{said}");
        for (status, body) in [(503, "busy"), (501, "a server of somebody else's")] {
            let said = no_density(
                &smix_runner_client::RunnerTransportError::NonSuccessStatus {
                    endpoint: "/display".into(),
                    status,
                    body: body.into(),
                },
            );
            assert!(said.ends_with("so the tree is not printed"), "{said}");
            assert!(!said.contains("runner up"), "{said}");
        }
    }
}
