//! A `runner up`, `capsule up` or `runner cycle` that fails after it
//! started something says what it leaves: the simulator it booted, the
//! runner it brought up and recorded, the capture it started, or that the
//! runner it replaced is gone.
//!
//! One test per place. Only the Android `runner up` whose ledger does not
//! read after the failure runs whole (stand-in `adb`, a ledger of the
//! test's own). The others need a booted simulator, a phone, a capture
//! server or an `xcodebuild` that comes up, so each builds the error the
//! step fails with and reads its words.
#![cfg(unix)]

use super::a_failed_android_runner_up_names_what_it_left::a_bring_up_refused_after_it_answered;
use super::every_command_answers_in_json::EMULATOR;
use smix_capsule::bring_up::BringUpError;
use smix_capsule::left::Left;
use smix_capsule::runner::{AttemptError, CycleError, UpError};

const UDID: &str = "00000000-0000-0000-0000-00000000C0DE";

/// The ten places and how each is driven; the names match the tests below.
const PLACES: [(&str, &str); 10] = [
    ("a9", "whole command"),
    ("i1", "the error the step returns"),
    ("i2", "the error the step returns"),
    ("i3", "the error the step returns"),
    ("i12", "the error the step returns"),
    ("i15", "the error the step returns"),
    ("i16", "the error the step returns"),
    ("c1", "the error the step returns"),
    ("c3", "the error the step returns"),
    ("r2", "the error the step returns"),
];

fn ends_with_what_it_left(said: &str, why: &str, left: &str) {
    assert!(
        said.starts_with(why),
        "the failure's own words come first: {said}"
    );
    assert!(said.contains(left), "{left:?} is not said in: {said}");
}

#[test]
fn place_a9_a_ledger_unread_after_the_failure_is_not_said_as_nothing_left() {
    // the stand-in's `am force-stop` writes over the ledger, so the read
    // after the failure does not parse
    let ended = a_bring_up_refused_after_it_answered(
        "up-ledger-unread",
        &format!("printf 'not a ledger' > \"$SMIX_MACHINE_DIR/leases/{EMULATOR}.json\"\nexit 0"),
    );
    let (result, said) = (&ended.result, &ended.said);
    assert!(ended.rows.is_err(), "the ledger still reads:\n{said}");
    assert_eq!(result["ok"], false, "{result}\n{said}");
    assert_eq!(result["runnerLeft"]["device"], EMULATOR, "{result}\n{said}");
    assert!(
        result["runnerLeft"]["unread"]
            .as_str()
            .is_some_and(|why| !why.is_empty()),
        "`runnerLeft` does not say the ledger did not read: {result}\n{said}"
    );
}

fn booted(error: BringUpError) -> BringUpError {
    BringUpError::Left {
        error: Box::new(error),
        left: Left::SimulatorBooted { udid: UDID.into() },
    }
}

fn runner_up() -> Left {
    Left::RunnerUpAndRecorded {
        udid: UDID.into(),
        port: 22087,
    }
}

#[test]
fn place_i1_a_ledger_unread_after_the_boot_names_the_booted_simulator() {
    let error = BringUpError::NoLedgers("no ledger directory on this machine".into());
    let why = error.to_string();
    ends_with_what_it_left(
        &booted(error).to_string(),
        &why,
        &format!("Left on {UDID}: the simulator this command booted stays booted"),
    );
}

#[test]
fn place_i2_a_preparation_that_fails_after_the_boot_names_the_booted_simulator() {
    let error =
        BringUpError::NotPrepared("capsule up: capture start failed: connection refused".into());
    let why = error.to_string();
    ends_with_what_it_left(
        &booted(error).to_string(),
        &why,
        &format!("smix sim shutdown --device {UDID}"),
    );
}

#[test]
fn place_i3_a_runner_that_does_not_come_up_names_the_booted_simulator() {
    let error = BringUpError::Runner(UpError::NoApp);
    let why = error.to_string();
    ends_with_what_it_left(&booted(error).to_string(), &why, "stays booted");
}

#[test]
fn place_i12_a_supervisor_not_recorded_names_the_runner_and_the_supervisor() {
    let error = AttemptError::Ledger("the ledger could not be written".into());
    let why = error.to_string();
    let said = AttemptError::Left {
        error: Box::new(error),
        left: Left::SupervisorUnrecorded {
            udid: UDID.into(),
            port: 22087,
            sup_pid: 4242,
        },
    }
    .to_string();
    ends_with_what_it_left(
        &said,
        &why,
        &format!("Left on {UDID}: the runner this command started, recorded on port 22087"),
    );
    assert!(
        said.contains("supervisor pid 4242, which no row records"),
        "{said}"
    );
}

#[test]
fn place_i15_a_signing_record_unread_after_the_runner_is_up_names_the_runner() {
    let why = "the build record of this runner did not read";
    let said = format!("{why}{}", runner_up());
    ends_with_what_it_left(
        &said,
        why,
        &format!("Left on {UDID}: the runner this command started, up and recorded on port 22087"),
    );
}

#[test]
fn place_i16_a_build_that_differs_after_the_runner_is_up_names_the_runner() {
    let why = "the runner there was built under dev.example, not dev.smix";
    let said = format!("{why}{}", runner_up());
    ends_with_what_it_left(&said, why, &format!("smix runner down --device {UDID}"));
}

#[test]
fn place_c1_a_capture_without_a_rollback_token_is_named() {
    let why = "runner up: xcodebuild exited before the runner answered";
    let said = format!("{why}{}", Left::CaptureNotRolledBack { udid: UDID.into() });
    ends_with_what_it_left(
        &said,
        why,
        &format!("Left on {UDID}: the capture this command started"),
    );
}

#[test]
fn place_c3_a_capsule_state_not_written_names_runner_and_capture() {
    let why = "Permission denied (os error 13)";
    let unrecorded = |capture| Left::CapsuleUnrecorded {
        udid: UDID.into(),
        port: 22087,
        capture,
    };
    let said = format!("{why}{}", unrecorded(true));
    ends_with_what_it_left(
        &said,
        why,
        &format!("Left on {UDID}: the runner on port 22087 and the capture"),
    );
    assert!(said.contains("capsule down does not find them"), "{said}");
    let no_capture = format!("{why}{}", unrecorded(false));
    assert!(!no_capture.contains("and the capture"), "{no_capture}");
}

#[test]
fn place_r2_a_cycle_that_does_not_come_back_says_the_runner_before_is_gone() {
    let error = CycleError::Up(UpError::NoApp);
    let why = error.to_string();
    let said = CycleError::Left {
        error: Box::new(error),
        left: Left::PreviousRunnerStopped {
            udid: UDID.into(),
            port: 22087,
        },
    }
    .to_string();
    ends_with_what_it_left(
        &said,
        &why,
        "the runner that was there before this command was stopped and not replaced",
    );
}

#[test]
fn every_place_has_its_test() {
    let source = include_str!("a_failed_command_names_what_it_left.rs");
    let tests: Vec<&str> = source
        .lines()
        .filter_map(|l| l.trim().strip_prefix("fn place_"))
        .filter_map(|rest| rest.split('_').next())
        .collect();
    let named: Vec<&str> = PLACES.iter().map(|(place, _)| *place).collect();
    assert_eq!(tests, named, "the tests and the table of places differ");
    assert_eq!(tests.len(), 10);
}
