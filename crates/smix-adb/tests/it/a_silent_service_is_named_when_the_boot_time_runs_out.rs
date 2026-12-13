//! `AdbClient::wait_for_boot` hands on an emulator whose boot held but one
//! of whose services never answered once its time has run out, naming that
//! service, and not before.

use smix_adb::{AdbClient, Held, Service};
use std::process::Command;
use std::time::{Duration, Instant};

const SERIAL: &str = "emulator-5990";

/// How long the wait is given: past the ten seconds a boot has to hold.
const WITHIN: Duration = Duration::from_secs(12);

/// An adb whose emulator says it is booted from kernel `id-a`, under which
/// `silent` is never up and every other service answers with its dump.
fn stand_in_adb(dir: &std::path::Path, silent: Service) -> String {
    let path = dir.join("adb");
    let arms: String = Service::ALL
        .into_iter()
        .map(|s| {
            let said = if s == silent {
                format!("echo \"Can't find service: {}\"", s.name())
            } else {
                format!(
                    "echo '{} MANAGER (dumpsys {})'",
                    s.name().to_uppercase(),
                    s.name()
                )
            };
            format!("*'{}'*) {said}; exit 0;;\n", s.read())
        })
        .collect();
    let script = format!(
        "#!/bin/sh\n\
         case \"$*\" in\n\
         {arms}\
         *boot_id*) echo 1; echo id-a; exit 0;;\n\
         esac\n\
         exit 1\n"
    );
    // written in a child so parallel test forks cannot inherit a writer
    let wrote = Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(&path)
        .arg(script)
        .status()
        .expect("the shell can write the stand-in");
    assert!(wrote.success(), "writing the stand-in: {wrote}");
    path.display().to_string()
}

async fn held_with_silent(silent: Service) -> (Held, Duration) {
    let dir = tempfile::tempdir().expect("a temp dir is available in tests");
    let adb = AdbClient::with_binary(stand_in_adb(dir.path(), silent));
    let began = Instant::now();
    let held = adb
        .wait_for_boot(SERIAL, WITHIN)
        .await
        .expect("a boot that holds is handed on when its time runs out");
    (held, began.elapsed())
}

#[tokio::test]
async fn a_silent_power_is_named_when_the_time_runs_out() {
    let (held, took) = held_with_silent(Service::Power).await;
    assert_eq!(
        held,
        Held {
            boot_id: "id-a".into(),
            unanswered: vec![Service::Power],
        }
    );
    assert!(
        took >= WITHIN,
        "handed on after {took:?}, before {WITHIN:?}"
    );
}

#[tokio::test]
async fn a_silent_window_is_named_when_the_time_runs_out() {
    let (held, took) = held_with_silent(Service::Window).await;
    assert_eq!(
        held,
        Held {
            boot_id: "id-a".into(),
            unanswered: vec![Service::Window],
        }
    );
    assert!(
        took >= WITHIN,
        "handed on after {took:?}, before {WITHIN:?}"
    );
}
