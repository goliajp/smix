//! Every `sim` verb is classified, and the destructive ones are governed.
//!
//! `guard_sim_verb` runs once for every verb, before any of them; the
//! comment above it says why: "putting it inside the arms would mean
//! remembering it in each — and the arms that most needed it are exactly
//! the ones nobody remembered."
//!
//! `guard_destructive` — the gate §9 #1 names — is inside the arms, at
//! three of them. So on a physical device the transport gate speaks
//! first ("this command runs through simctl, and that is a phone") and
//! the governance gate never does. `v2.3-c15` and `v2.3-c10` both fail
//! on that, one root cause.
//!
//! The device is safe today, but by a routing fact rather than a rule.
//! The guard's own comment saw this coming: what stopped a phone was
//! simctl not recognising it downstream, "a property of the executor,
//! not of this guard, and it stopped holding the day a `devicectl` path
//! appeared". RFC 2.3's whole direction is making physical devices
//! reachable.
//!
//! Which verbs are destructive cannot be derived — `exec` runs an
//! arbitrary command and is at least as dangerous as `uninstall`. So
//! this does not guess. It requires every variant to be in exactly one
//! of two lists, the way the route scan does, because "not mentioned"
//! is how three routes went two major versions without reading the
//! header they needed.

use crate::source_tree::{code_only, files, one_file_with};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn cli_source() -> Vec<(PathBuf, String)> {
    files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), "rs")
}

/// Verbs that can take something away from a device somebody carries.
///
/// Each must reach `guard_destructive`.
const DESTRUCTIVE: &[&str] = &[
    "Erase",
    // Removes the simulator's PosterBoard store: its wallpaper and clock face.
    "Repair",
    "Uninstall",
    // Empties the app's files and preferences; on Android its grants too.
    "ClearData",
    "KeychainReset",
    // Removes the whole device: everything installed and stored on it.
    "Delete",
    // Runs an arbitrary command on the device. Whatever the worst thing
    // that command can do is, this verb can do it — which makes it no
    // less destructive than `uninstall`, and it was not guarded.
    "Exec",
];

/// Verbs that cannot, and why. Listed rather than assumed: silence is
/// how a new verb would arrive ungoverned.
const NOT_DESTRUCTIVE: &[(&str, &str)] = &[
    ("List", "reads"),
    (
        "Orientation",
        "turns the display; the next turn turns it back",
    ),
    ("Budget", "reads what is running"),
    (
        "Create",
        "makes a new simulator or AVD; no existing device is touched",
    ),
    ("Resolve", "reads"),
    (
        "Register",
        "writes this workspace's registry, not the device",
    ),
    ("Boot", "powering on takes nothing away"),
    (
        "Shutdown",
        "disruptive, and the device comes back with everything on it",
    ),
    ("Screenshot", "reads"),
    ("Posture", "folds the device; the next fold unfolds it"),
    ("Launch", "starts an app"),
    ("Terminate", "stops an app; its data stays"),
    (
        "Install",
        "adds; the uninstall that would remove it is guarded",
    ),
    ("Openurl", "hands a URL to the system"),
    ("Wake", "turns the screen on; it does not even unlock"),
    ("StayAwake", "a display setting the same verb sets back"),
    (
        "Permission",
        "grants or revokes one permission; `privacy_reset_all` is the \
         destructive neighbour and it is not this",
    ),
    ("Push", "hands the app a message"),
    ("Lock", "turns the screen off; waking it turns it back on"),
    ("Notification", "reads them, or opens one as a finger does"),
    ("Frontmost", "reads"),
    ("Crashes", "reads"),
    ("Log", "reads"),
    (
        "Split",
        "arranges the screen; `--exit` puts one app back over all of it",
    ),
    (
        "Reverse",
        "opens a route from the device to this machine, and closes it by \
         the same verb; nothing on the device is touched",
    ),
    (
        "Appearance",
        "light or dark, and reversible by the same verb",
    ),
    (
        "Accessibility",
        "each setting on or off, and reversible by the same verb",
    ),
    (
        "Settings",
        "each setting changed is read back and changed again by the same verb; no app data is touched",
    ),
    (
        "Navigation",
        "three-button or gesture on an emulator, and reversible by the same verb",
    ),
    (
        "Keyboard",
        "keys a hand could press, and a setting the same verb sets back",
    ),
    (
        "AllowDestructive",
        "grants the consent; gating it on consent is a circle",
    ),
    (
        "RevokeDestructive",
        "takes the consent back; it only ever makes the gate refuse more",
    ),
    ("Locale", "reversible by the same verb"),
    (
        "Unregister",
        "takes away a name, not anything on the device; another alias for \
         the same device keeps working, and re-registering restores it",
    ),
    (
        "Migrate",
        "copies records between books and removes nothing from either",
    ),
];

/// Every `SimAction` variant, read out of the enum.
fn variants() -> Vec<String> {
    let src = cli_source();
    let found = one_file_with(&src, "enum SimAction {");
    assert!(found.is_ok(), "{}", found.unwrap_err());
    let text = &found.unwrap().1;
    let body = &text[text.find("enum SimAction {").unwrap()..];
    let end = body.find("\n}\n").expect("end of SimAction");
    body[..end]
        .lines()
        .filter_map(|l| {
            let t = l.trim_end();
            let name = t.strip_prefix("    ")?;
            if !name.chars().next()?.is_ascii_uppercase() {
                return None;
            }
            let name = name.split(&[' ', '{', '(', ','][..]).next()?;
            (!name.is_empty()).then(|| name.to_string())
        })
        .collect()
}

/// The `sim` subcommands the built binary lists in its help, as variant
/// names: a second reader that does not parse the source.
fn subcommands() -> BTreeSet<String> {
    let out = super::the_smix_binary::smix()
        .args(["sim", "--help"])
        .output()
        .expect("run smix sim --help");
    assert!(out.status.success(), "smix sim --help: {out:?}");
    let help = String::from_utf8(out.stdout).expect("utf-8 help");
    help.lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(|kebab| {
            kebab
                .split('-')
                .map(|w| {
                    let mut c = w.chars();
                    c.next()
                        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

/// Each name one side has and the other lacks, as a sentence; empty when
/// the two readers agree.
fn disagreement(parsed: &BTreeSet<String>, listed: &BTreeSet<String>) -> Vec<String> {
    let missing = listed
        .difference(parsed)
        .map(|v| format!("`{v}` is in `smix sim --help` and was not parsed out of SimAction"));
    let extra = parsed.difference(listed).map(|v| {
        format!("`{v}` was parsed out of SimAction and `smix sim --help` does not list it")
    });
    missing.chain(extra).collect()
}

#[test]
fn the_parsed_enum_is_the_help_s_subcommands() {
    let parsed: BTreeSet<String> = variants().into_iter().collect();
    let gaps = disagreement(&parsed, &subcommands());
    assert!(gaps.is_empty(), "{}", gaps.join("\n"));
}

/// The comparison above, fed a parse that lost one variant: it must name it.
#[test]
fn a_variant_the_parse_dropped_is_named() {
    let mut parsed: BTreeSet<String> = variants().into_iter().collect();
    assert!(
        parsed.remove("Exec"),
        "Exec is no longer a variant — pick another"
    );
    let gaps = disagreement(&parsed, &subcommands());
    assert_eq!(
        gaps,
        ["`Exec` is in `smix sim --help` and was not parsed out of SimAction"]
    );
}

#[test]
fn every_verb_is_classified() {
    for v in &variants() {
        let d = DESTRUCTIVE.contains(&v.as_str());
        let n = NOT_DESTRUCTIVE.iter().any(|(name, _)| name == v);
        assert!(
            d != n,
            "`{v}` is in {} of the two lists. Say which it is: can it take \
             something away from a device somebody carries?",
            if d { "both" } else { "neither" }
        );
    }
}

/// The point of the whole file: a destructive verb reaches the
/// governance gate.
#[test]
fn every_destructive_verb_reaches_the_governance_gate() {
    // Comments stripped: this file's own prose names the verbs it is
    // about, and a scan reading it whole would pass on the strength of
    // the explanation. Three gates in this cycle were caught that way.
    let code: String = cli_source()
        .iter()
        .map(|(_, text)| code_only(text))
        .collect::<Vec<_>>()
        .join("\n");

    // One entry point, not one call per arm. The arms are what went
    // wrong: three had the call, the rest did not, and `guard_sim_verb`
    // sits at the entry precisely because per-arm guarding is forgotten.
    let entry = code.contains("guard_destructive_action(&action")
        || code.contains("guard_destructive_entry(&action");
    assert!(
        entry,
        "no single entry point calls the governance gate for every verb. \
         Guarding inside the arms is what left it silent on a physical \
         device — `guard_sim_verb` is at the entry for exactly this reason."
    );

    for v in DESTRUCTIVE {
        assert!(
            code.contains(&format!("SimAction::{v}")),
            "`{v}` is listed destructive and does not appear in the CLI's source — \
             renamed, or the list is stale"
        );
    }
}
