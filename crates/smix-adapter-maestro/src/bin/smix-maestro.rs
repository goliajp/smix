//! `smix-maestro` ran a flow as `smix run` does and is gone in smix 27: it
//! runs nothing, says what to write instead and exits 2.

use std::ffi::OsString;
use std::process::ExitCode;

/// Each option of `smix-maestro test`, and what `smix run` calls it.
const FLAGS: &[(&str, &str)] = &[
    ("--udid", "--device"),
    ("--bundle-id", "--app"),
    ("--runner-port", "--runner-port"),
    ("--no-launch", "--no-launch"),
    ("--platform", "--platform"),
    ("--apps-config", "--apps-config"),
];

/// The variables `smix run` does not read under this name.
const VARIABLES: &[(&str, &str)] = &[
    ("SMIX_UDID", "SMIX_DEVICE"),
    ("SMIX_BUNDLE_ID", "smix run --app"),
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    for line in said(&args, |name| std::env::var_os(name)) {
        eprintln!("{line}");
    }
    ExitCode::from(2)
}

/// The command first, then each option and variable the caller used.
fn said(args: &[String], variable: impl Fn(&str) -> Option<OsString>) -> Vec<String> {
    let given = |flag: &str| {
        args.iter()
            .any(|arg| arg.split('=').next().is_some_and(|name| name == flag))
    };
    let command = "error: smix-maestro test <FLOW> is gone in smix 27; use smix run <FLOW>, \
                   smix-maestro was the legacy alias of smix run";
    let flags = FLAGS
        .iter()
        .filter(|(old, _)| given(old))
        .map(|(old, now)| {
            format!(
                "error: smix-maestro test {old} is gone in smix 27; use smix run {now}, \
             smix run takes every flag this did"
            )
        });
    let variables = VARIABLES
        .iter()
        .filter(|(old, _)| variable(old).is_some())
        .map(|(old, now)| {
            format!(
                "error: {old} for smix-maestro is gone in smix 27; use {now}, \
                 smix run does not read {old}"
            )
        });
    std::iter::once(command.to_string())
        .chain(flags)
        .chain(variables)
        .collect()
}
