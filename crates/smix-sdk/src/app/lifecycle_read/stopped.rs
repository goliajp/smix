//! The stop read: looked at until the app has no process, answered at the
//! first look that reads none. A process the app runs under another name
//! of its package, or one run for another user, is not told as either.

use smix_driver::looked::{self, Unverified};
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::registry::DeviceKind;
use tokio::time::Instant;

use super::{Asked, LifecycleReads, StopRead};

const LAUNCHD: &str = "the simulator's launchd";
const PIDOF: &str = "adb pidof";
const RUNNER: &str = "the runner";

pub(super) async fn stopped(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> StopRead {
    let began = Instant::now();
    let (verdict, read_through) = match asked.kind {
        DeviceKind::Simulator => (on_a_simulator(asked, reads).await, LAUNCHD),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
            (on_android(asked, reads).await, PIDOF)
        }
        DeviceKind::PhysicalIos => (
            Err(Unverified::unread(
                "a physical iPhone's stop is read by its runner as it ends the app",
            )),
            RUNNER,
        ),
    };
    StopRead {
        read_once: verdict.is_ok(),
        verdict,
        read_through,
        took: began.elapsed(),
    }
}

fn still_running(app: &str, device: &str, through: &str) -> Unverified {
    Unverified::differs(
        Cause::Device,
        ReadValue::flag(true),
        looked::for_the_bound(format_args!(
            "{app} still has a process on {device} ({through}),"
        )),
    )
}

async fn on_a_simulator(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> Result<(), Unverified> {
    let (app, device) = (asked.launched, asked.device);
    match looked::until(|| reads.has_process(device, app), |is| !*is).await {
        Ok(looked::Looked { read: false, .. }) => Ok(()),
        Ok(_) => Err(still_running(app, device, LAUNCHD)),
        Err(e) => Err(Unverified::unread(format!(
            "whether {app} still has a process was not read ({LAUNCHD}): {e}"
        ))),
    }
}

async fn on_android(asked: &Asked<'_>, reads: &dyn LifecycleReads) -> Result<(), Unverified> {
    let (app, serial) = (asked.launched, asked.device);
    let pids = match looked::until(|| reads.pids(serial, app), Vec::is_empty).await {
        Ok(looked) => looked.read,
        Err(e) => {
            return Err(Unverified::unread(format!(
                "whether {app} still has a process was not read: {e}"
            )));
        }
    };
    let Some(&pid) = pids.first() else {
        return match reads.processes_named(serial, &format!("{app}:")).await {
            Ok(names) if names.is_empty() => Ok(()),
            Ok(names) => Err(Unverified::unread(format!(
                "{app} has no process of its own name; {} is still listed",
                names.join(", ")
            ))),
            Err(e) => Err(Unverified::unread(format!(
                "{app} has no process of its own name, and its other names were not read: {e}"
            ))),
        };
    };
    let of = reads.user_of(serial, pid).await;
    let user = reads.current_user(serial).await;
    match (of, user) {
        (Ok(Some(of)), Ok(Some(user))) if of == user => Err(still_running(app, serial, PIDOF)),
        (Ok(Some(of)), Ok(Some(user))) => Err(Unverified::unread(format!(
            "{app} still has process {pid}, run for user {of}, and the stop was for user {user}"
        ))),
        (of, user) => Err(Unverified::unread(format!(
            "{app} still has process {pid}, and whose it is was not read (process: {}, user in \
             front: {})",
            said(of),
            said(user)
        ))),
    }
}

fn said(read: Result<Option<u32>, String>) -> String {
    match read {
        Ok(Some(user)) => format!("user {user}"),
        Ok(None) => "no user".to_owned(),
        Err(e) => e,
    }
}
