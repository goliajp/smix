//! `smix sim terminate --signal KILL`.

use crate::CliError;
use crate::not_for_this_kind::Typed;
use crate::outcome::{Failure, Verified, changes, fields};
use crate::sim_read_back;
use serde_json::{Map, Value, json};
use smix_adb::exit_info::{ExitRecord, IN_FRONT};
use smix_error::{Cause, FailureCode};
use smix_sdk::android_signal::{self, NotKilled, Then};
use smix_simctl::registry::DeviceKind;

pub(super) async fn kill(device: &str, kind: DeviceKind, app: &str) -> Result<(), CliError> {
    if let Some(why) = not_here(device, kind) {
        // a name nothing knows is taken for a simulator's
        if kind == DeviceKind::Simulator {
            crate::resolve_device(device)?;
        }
        return Err(CliError::not_for_this_kind(Typed::TerminateSignal, why));
    }
    let serial = crate::resolve_android_serial(device)?;
    let killed = android_signal::kill(&smix_adb::AdbClient::new(), &serial, app)
        .await
        .map_err(|e| failed(&e))?;
    for record in &killed.records {
        println!(
            "killed: {app} on {serial}, {}",
            android_signal::describe(record)
        );
    }
    let pids: Vec<u32> = killed.records.iter().map(|r| r.pid).collect();
    changes::SIM_TERMINATE
        .done(
            sim_read_back::device(device, &serial),
            Verified::read_as_asked(&killed.records),
        )
        .after(&exits(&killed.records))
        .looked(Some(killed.took))
        .with(&signalled(&pids))
        .print();
    Ok(())
}

/// Why this kind of device is sent no signal; `None` for the one that is.
fn not_here(device: &str, kind: DeviceKind) -> Option<String> {
    let what = match kind {
        DeviceKind::Emulator => return None,
        // the crash reports smix reads of a simulator's apps are not known
        // to hold one for an app ended by SIGKILL
        DeviceKind::Simulator => {
            return Some(format!(
                "--signal is for Android emulators, and {device} is an iOS Simulator; nothing was \
                 sent to it. The command says what the system recorded of the signal, and smix has \
                 not established that a simulator keeps such a record, so it could not say whether \
                 the signal ended the app"
            ));
        }
        DeviceKind::PhysicalIos => "a physical iPhone or iPad",
        DeviceKind::PhysicalAndroid => "a physical Android device",
    };
    Some(format!(
        "--signal is for Android emulators, and {device} is {what}; nothing was sent to it"
    ))
}

/// The pids the signal is known to have been sent to, said by a result and a failure alike.
fn signalled(pids: &[u32]) -> Map<String, Value> {
    fields!({ "signalled": pids })
}

/// What the system recorded, as `after` says it.
fn exits(records: &[ExitRecord]) -> Map<String, Value> {
    let exits: Vec<Value> = records
        .iter()
        .map(|r| {
            json!({
                "pid": r.pid,
                "reason": r.reason,
                "reasonName": r.reason_name,
                "status": r.status,
                "importance": r.importance,
                "inFront": r.importance == IN_FRONT,
            })
        })
        .collect();
    fields!({ "exits": exits })
}

fn failed(e: &NotKilled) -> CliError {
    let said = e.to_string();
    let own = signalled(e.sent());
    let (cause, code, read) = match e {
        NotKilled::Unasked(adb)
        | NotKilled::Unsent { error: adb, .. }
        | NotKilled::After {
            then: Then::Unread(adb),
            ..
        } => return CliError::adb_said(adb, said).beside(own),
        NotKilled::NotRunning { .. } => (Cause::App, FailureCode::AppNotRunning, None),
        // the device answered, and smix does not know the answer's shape
        NotKilled::PidsUnread { .. }
        | NotKilled::BeforeUnread { .. }
        | NotKilled::After {
            then: Then::RecordUnread { .. },
            ..
        } => (Cause::Smix, FailureCode::DriverError, None),
        NotKilled::After {
            then: Then::Otherwise { all, .. },
            ..
        } => (Cause::Device, FailureCode::DriverError, Some(exits(all))),
        NotKilled::NoRoot { .. }
        | NotKilled::After {
            then: Then::NoRecord(_) | Then::StillRunning(_),
            ..
        } => (Cause::Device, FailureCode::DriverError, None),
    };
    CliError::Failed {
        failure: Box::new(
            Failure::said(cause, code, said.clone())
                .with(own)
                .after(read),
        ),
        said,
    }
}
