//! The lock-screen credential reaches the device's `input text` exactly and
//! stands in no argument list on this machine: every process here can read
//! those while adb runs.
//!
//! The `adb` is a stand-in that writes down every argument it was given and
//! runs the line for the device in a real shell of this machine, where
//! `input`, `dumpsys` and `wm` are stand-ins too; `input` writes down what
//! it was told to type. The check that no list holds the credential stands
//! beside the one that the device got it.
#![cfg(unix)]

use smix_adb::{AdbClient, Unlock, UnlockError};
use std::path::{Path, PathBuf};

/// A PIN, and passwords with every character a shell or `input` reads as
/// something else.
const CREDENTIALS: [&str; 7] = [
    "1357",
    "abc XYZ 09",
    " both sides ",
    "$(id) `id` $HOME",
    "it's \"q\" \\ \\n",
    "100%s%s %d%%s",
    "*?[a]{b};&|<>~#!",
];

/// Written by a child: a file this process opens for writing is also held
/// open, until its exec, by any child another test's thread forks in the
/// meantime, and Linux refuses to exec a file that is open for writing.
fn executable(path: &Path, script: &str) {
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .arg(script)
        .status()
        .unwrap();
    assert!(wrote.success(), "{wrote}");
}

/// A locked emulator whose lock screen goes once Enter is pressed. `input
/// text` ends with `typed`.
fn emulator(dir: &Path, shell: &str, typed: &str) -> AdbClient {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let d = dir.display();
    executable(
        &bin.join("input"),
        &format!(
            "#!/bin/sh\ncat > /dev/null\ncase \"$1 $2\" in\n\
             text*) printf '%s\\n' \"$2\" >> '{d}/typed'; {typed};;\n\
             *KEYCODE_ENTER) : > '{d}/entered';;\nesac\n"
        ),
    );
    executable(
        &bin.join("dumpsys"),
        &format!(
            "#!/bin/sh\n[ -e '{d}/entered' ] && s=UNLOCKED k=false || s=LOCKED k=true\n\
             case \"$1\" in\n\
             user) echo \"  Started users state: [0=RUNNING_$s]\";;\n\
             window) echo \"    isKeyguardShowing=$k\";;\n\
             lock_settings) echo '    CredentialType: PASSWORD';;\n\
             activity) echo '      isBouncerShowing(): true';;\nesac\n"
        ),
    );
    executable(&bin.join("wm"), "#!/bin/sh\n");
    let adb = dir.join("adb");
    // zsh reads a .zshenv before its command: the home's may set PATH anew
    executable(
        &adb,
        &format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\0' \"$a\"; done >> '{d}/argv'\n\
             [ \"$1 $2 $3\" = '-s handset shell' ] || exit 90\nshift 3\n\
             PATH='{}':\"$PATH\" ZDOTDIR='{d}'; export PATH ZDOTDIR\nexec {shell} -c \"$*\"\n",
            bin.display()
        ),
    );
    AdbClient::with_binary(adb.to_str().unwrap())
}

/// The shells of this machine the script is run in.
fn shells() -> Vec<PathBuf> {
    let found: Vec<PathBuf> = ["/bin/sh", "/bin/bash", "/bin/zsh", "/bin/dash"]
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    assert!(found.len() >= 2, "only {found:?} on this machine");
    found
}

fn holds(list: &[u8], credential: &str) -> bool {
    list.windows(credential.len())
        .any(|w| w == credential.as_bytes())
}

#[tokio::test]
async fn the_device_types_the_credential_and_no_argument_list_holds_it() {
    let mut typed = 0;
    for shell in shells() {
        for credential in CREDENTIALS {
            let what = format!("{credential:?} in {}", shell.display());
            let dir = tempfile::tempdir().unwrap();
            let adb = emulator(dir.path(), shell.to_str().unwrap(), "exit 0");
            let done = adb.unlock_user("handset", Some(credential)).await;
            assert_eq!(done.unwrap(), Unlock::Entered, "{what}");

            // `input text` is asked in pieces only where `%s` would be a space
            let lines = std::fs::read_to_string(dir.path().join("typed")).unwrap();
            assert!(!lines.contains("%s"), "{what}: {lines:?}");
            assert_eq!(lines.replace('\n', ""), credential, "{what}");

            // joined as adb sends them, so a credential split over arguments shows
            let mut argv = std::fs::read(dir.path().join("argv")).unwrap();
            argv.iter_mut().filter(|b| **b == 0).for_each(|b| *b = b' ');
            assert!(holds(&argv, "dumpsys user"), "{what}: no list was read");
            assert!(holds(&argv, "input text"), "{what}: nothing was typed");
            assert!(
                !holds(&argv, credential),
                "{what}: {}",
                String::from_utf8_lossy(&argv)
            );
            typed += 1;
        }
    }
    assert!(typed >= 2 * CREDENTIALS.len(), "{typed}");
}

/// An `input` that fails ends the unlock with its exit status, and neither
/// the status nor what `input` said brings the credential into the error.
#[tokio::test]
async fn a_failed_typing_says_its_status_and_not_the_credential() {
    let dir = tempfile::tempdir().unwrap();
    let adb = emulator(dir.path(), "/bin/sh", "echo \"bad: $2\" >&2; exit 37");
    let failed = adb.unlock_user("handset", Some("13%s57")).await;
    let error = failed.expect_err("input failed");
    assert!(
        matches!(&error, UnlockError::Typing { code: 37, .. }),
        "{error:?}"
    );
    let said = format!("{error} {error:?}");
    assert!(!said.contains("13") && !said.contains("57"), "{said}");
    // the piece after the one that failed is not typed
    let lines = std::fs::read_to_string(dir.path().join("typed")).unwrap();
    assert_eq!(lines, "13%\n");
}
