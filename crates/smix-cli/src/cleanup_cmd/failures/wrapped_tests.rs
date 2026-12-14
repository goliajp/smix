//! Every origin of the three closes that wrap another crate's error: the
//! sentence it prints and whose failure it is. The rows a cleanup can be
//! driven to with a stand-in adb are driven end to end as well; these are
//! the closest check for the rest.

use super::*;
use smix_target::environment::{NotPutBack, PutFailure, ReadFailure, StepFailure, Unparsed};

const MINUTE: std::time::Duration = std::time::Duration::from_secs(60);

fn io() -> std::io::Error {
    std::io::Error::from(std::io::ErrorKind::PermissionDenied)
}

fn step(kind: u8) -> StepFailure {
    match kind {
        0 => StepFailure::NoAdb("adb at /x does not start".into()),
        1 => StepFailure::NotStarted {
            args: vec!["cmd".into(), "uimode".into()],
            error: io(),
        },
        _ => StepFailure::Answered {
            args: vec!["cmd".into(), "uimode".into()],
            stdout: "KO: no\n".into(),
            stderr: String::new(),
        },
    }
}

fn not_put_back(why: PutFailure) -> CloseFailure {
    CloseFailure::SettingsNotRestored(vec![NotPutBack {
        setting: "appearance".into(),
        before: "no".into(),
        why,
    }])
}

fn read_back(why: ReadFailure) -> CloseFailure {
    not_put_back(PutFailure::NotReadBack {
        setting: "appearance".into(),
        value: "no".into(),
        why,
    })
}

fn inventory(kind: u8) -> InventoryError {
    match kind {
        0 => InventoryError::NotRun(io()),
        1 => InventoryError::NotText(
            String::from_utf8(vec![0xff])
                .expect_err("not text")
                .utf8_error(),
        ),
        _ => InventoryError::Unread(smix_adb::AdbError::Malformed {
            subcommand: "devices".into(),
            detail: "no header".into(),
        }),
    }
}

const PUT: &str = "appearance not put back to \"no\": ";
const READ: &str = "appearance was set to \"no\" and could not be read back: ";
const DENIED: &str = "permission denied";

/// Each origin, its sentence, and its party.
fn origins() -> Vec<(CloseFailure, String, Option<Cause>)> {
    let serial = || "emulator-5998".to_string();
    vec![
        (
            not_put_back(PutFailure::NoCommand("no setting \"x\"".into())),
            format!("{PUT}no setting \"x\""),
            Some(Cause::Host),
        ),
        (
            not_put_back(PutFailure::Step(step(0))),
            format!("{PUT}adb at /x does not start"),
            Some(Cause::Host),
        ),
        (
            not_put_back(PutFailure::Step(step(1))),
            format!("{PUT}cmd uimode: {DENIED}"),
            Some(Cause::Host),
        ),
        (
            not_put_back(PutFailure::Step(step(2))),
            format!("{PUT}`cmd uimode` answered KO: no"),
            None,
        ),
        (
            not_put_back(PutFailure::ReadsBack {
                setting: "appearance".into(),
                value: "no".into(),
                now: "yes".into(),
            }),
            format!("{PUT}appearance was set to \"no\" and reads back \"yes\""),
            Some(Cause::Device),
        ),
        (
            read_back(ReadFailure::NoCommand("no setting \"x\"".into())),
            format!("{PUT}{READ}no setting \"x\""),
            Some(Cause::Host),
        ),
        (
            read_back(ReadFailure::Step(step(0))),
            format!("{PUT}{READ}adb at /x does not start"),
            Some(Cause::Host),
        ),
        (
            read_back(ReadFailure::Step(step(1))),
            format!("{PUT}{READ}cmd uimode: {DENIED}"),
            Some(Cause::Host),
        ),
        (
            read_back(ReadFailure::Step(step(2))),
            format!("{PUT}{READ}`cmd uimode` answered KO: no"),
            None,
        ),
        (
            read_back(ReadFailure::Unparsed(Unparsed::Answer {
                setting: "appearance".into(),
                answer: "?".into(),
            })),
            format!("{PUT}{READ}appearance: could not read \"?\""),
            Some(Cause::Smix),
        ),
        (
            read_back(ReadFailure::Unparsed(Unparsed::NetworkSetElsewhere)),
            format!(
                "{PUT}{READ}network: the emulator's speed or latency is already set by \
                 something else; smix will not change what it could not put back"
            ),
            Some(Cause::Device),
        ),
        (
            CloseFailure::ReverseNotRemoved(ReverseError::NoAdb("adb does not start".into())),
            "adb does not start".into(),
            Some(Cause::Host),
        ),
        (
            CloseFailure::ReverseNotRemoved(ReverseError::NotRun {
                serial: serial(),
                device_port: 8081,
                error: io(),
            }),
            format!("could not run adb -s emulator-5998 reverse --remove tcp:8081: {DENIED}"),
            Some(Cause::Host),
        ),
        (
            CloseFailure::ReverseNotRemoved(ReverseError::TimedOut {
                serial: serial(),
                device_port: 8081,
                after: MINUTE,
            }),
            "adb -s emulator-5998 reverse --remove tcp:8081 did not answer in 60 s".into(),
            Some(Cause::Host),
        ),
        (
            CloseFailure::ReverseNotRemoved(ReverseError::Refused {
                serial: serial(),
                device_port: 8081,
                stderr: "error: no".into(),
            }),
            "adb -s emulator-5998 reverse --remove tcp:8081 failed: error: no".into(),
            None,
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::NoAdb("adb does not start".into())),
            "adb does not start".into(),
            Some(Cause::Host),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::NotListed {
                serial: serial(),
                why: inventory(0),
            }),
            format!(
                "whether emulator-5998 is running is unknown: could not run `adb devices`: {DENIED}"
            ),
            Some(Cause::Host),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::NotListed {
                serial: serial(),
                why: inventory(1),
            }),
            "whether emulator-5998 is running is unknown: invalid adb inventory: invalid utf-8 \
             sequence of 1 bytes from index 0"
                .into(),
            Some(Cause::Smix),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::KillNotRun(io())),
            format!("could not run adb emu kill: {DENIED}"),
            Some(Cause::Host),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::KillTimedOut {
                serial: serial(),
                after: MINUTE,
            }),
            "adb -s emulator-5998 emu kill did not answer in 60 s, and whether emulator-5998 took \
             it is unknown"
                .into(),
            Some(Cause::Host),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::NotListedAfterKill {
                serial: serial(),
                why: InventoryError::TimedOut { after: MINUTE },
            }),
            "`emu kill` was sent to emulator-5998, and whether it stopped is unknown: `adb \
             devices` did not answer in 60 s"
                .into(),
            Some(Cause::Host),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::NotAuthorized(
                "the stop is no longer allowed".into(),
            )),
            "the stop is no longer allowed".into(),
            Some(Cause::Host),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::KillRefused {
                serial: serial(),
                stderr: "KO: no".into(),
            }),
            "adb -s emulator-5998 emu kill failed: KO: no".into(),
            None,
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::NotListedAfterKill {
                serial: serial(),
                why: inventory(2),
            }),
            "`emu kill` was sent to emulator-5998, and whether it stopped is unknown: adb \
             devices returned malformed output: no header"
                .into(),
            Some(Cause::Smix),
        ),
        (
            CloseFailure::EmulatorNotStopped(StopError::StillListed { serial: serial() }),
            "emulator-5998 was still listed by adb 60 s after `emu kill`".into(),
            Some(Cause::Device),
        ),
    ]
}

#[test]
fn a_close_that_wraps_another_crate_s_error_keeps_its_sentence_and_says_whose_it_is() {
    let mut judged = 0;
    for (why, said, party) in origins() {
        assert_eq!(why.to_string(), said);
        assert_eq!(party_of(&why), party, "{said}");
        judged += 1;
    }
    assert_eq!(judged, 25);
}

/// Several settings not put back are judged by the first, the newest.
#[test]
fn settings_not_put_back_take_the_first_one_s_party() {
    let each = |why| NotPutBack {
        setting: "appearance".into(),
        before: "no".into(),
        why,
    };
    let two = CloseFailure::SettingsNotRestored(vec![
        each(PutFailure::Step(step(2))),
        each(PutFailure::NoCommand("no".into())),
    ]);
    assert_eq!(party_of(&two), None);
    assert_eq!(
        two.to_string(),
        format!("{PUT}`cmd uimode` answered KO: no; {PUT}no")
    );
}
