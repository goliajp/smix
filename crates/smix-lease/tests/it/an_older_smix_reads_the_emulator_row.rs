//! The emulator row gained the process smix started. A 26.16 on the same
//! machine reads the same ledger files, and its parser has shipped: the
//! row must still be an emulator row to it, not a row it cannot name.

use serde::Deserialize;
use smix_lease::{ProcIdentity, Resource};

/// The rows 26.16 reads, as far as this test goes: copied from
/// `crates/smix-lease/src/lib.rs` at commit 5709f6e27, the last one whose
/// workspace version was 26.16.0 (the type and its attributes are the same
/// at 8589af6d3, the first).
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Resource2616 {
    #[serde(rename_all = "camelCase")]
    Booted { by_us: bool },
    #[serde(rename_all = "camelCase")]
    Emulator {
        avd: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        console_log: Option<String>,
    },
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum Row2616 {
    Known(Resource2616),
    Unnamed(serde_json::Value),
}

fn row(proc: Option<ProcIdentity>) -> String {
    serde_json::to_string(&Resource::Emulator {
        avd: "sim-smix-android-01".into(),
        console_log: Some("/tmp/console.log".into()),
        proc,
    })
    .expect("a row serializes")
}

#[test]
fn a_row_that_names_the_process_is_an_emulator_row_to_26_16() {
    let written = row(Some(ProcIdentity {
        pid: 4242,
        started_at: "Thu Dec 10 09:00:00 2026".into(),
        cmd: "qemu-system-aarch64-headless -avd sim-smix-android-01 -port 6554".into(),
    }));
    assert!(
        written.contains(r#""proc":{"pid":4242,"#),
        "the row under test does not carry the process: {written}"
    );
    let read: Row2616 = serde_json::from_str(&written).expect("26.16 reads the row");
    assert_eq!(
        read,
        Row2616::Known(Resource2616::Emulator {
            avd: "sim-smix-android-01".into(),
            console_log: Some("/tmp/console.log".into()),
        })
    );
}

#[test]
fn a_row_without_a_process_is_written_as_26_16_wrote_it() {
    assert_eq!(
        row(None),
        r#"{"kind":"emulator","avd":"sim-smix-android-01","consoleLog":"/tmp/console.log"}"#
    );
}
