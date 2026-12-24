//! What is asked of a device before this session drives it, and the lease that
//! says to everybody else that it does.

use smix_capsule::runner_android::runner_view_is_current;
use smix_lease::holder::{Caller, foreign_holder, redacted};
use smix_lease::store::LeaseDir;
use smix_sdk::App;
use smix_sdk::leased::AdmissionError;
use smix_sdk::port_owner::{Authority, Verdict, ask_android, decide};
use smix_simctl::registry::DeviceKind;

use crate::Target;

/// Hold `id`'s lease for `app` until the device is released.
///
/// # Errors
///
/// Who holds it, when somebody else does.
pub fn hold(app: &mut App, id: &str) -> Result<(), AdmissionError> {
    let Some(leases) = LeaseDir::machine() else {
        return Ok(());
    };
    let settled = app.hold_device_lease(&leases, id, &smix_capsule::reconcile::Reconciler)?;
    for report in settled {
        eprintln!("settled first: {}", report.line);
    }
    Ok(())
}

/// Whether [`take`] would be refused for whose device `id` is, asked before
/// anything is let go of for it.
///
/// # Errors
///
/// Why this session may not drive it.
pub fn could_take(kind: DeviceKind, id: &str) -> Result<(), String> {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => {
            let leases = smix_capsule::runner::machine_leases()?;
            let holder = foreign_holder(&leases, id).map_err(|e| e.refusal("smix_use"))?;
            return holder.map_or(Ok(()), |holder| {
                Err(format!(
                    "{id} is held by pid {} ({}). {}",
                    holder.pid,
                    redacted(&holder.cmd),
                    Caller::Session.left_to_do(&holder, "")
                ))
            });
        }
        DeviceKind::Emulator => smix_capsule::device_fence::check(id).map_err(String::from)?,
        // registering it was its owner's answer, which `may_reach` asks for
        DeviceKind::PhysicalAndroid => {}
    }
    let leases = smix_capsule::runner::machine_leases()?;
    smix_capsule::holder_gate::android_gate(&leases, id, false, "up").map_err(String::from)
}

/// Take the Android device `id` for `app`: whether smix answers for it and
/// whose run is on it, then its lease unless the ledger has it as this
/// session's. Asked each time: a person can give the device to somebody else
/// while `app` still remembers holding it. An iOS device is left as it is.
///
/// # Errors
///
/// Why this session may not drive it.
pub fn take(app: &mut App, kind: DeviceKind, id: &str) -> Result<(), String> {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => return Ok(()),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => could_take(kind, id)?,
    }
    if holds(app, id) {
        return Ok(());
    }
    hold(app, id).map_err(|e| e.to_string())
}

/// Whether `port` can be given to `id`, asked before anything is let go of.
/// `letting_go` is a device whose runner is stopped first: what it has on the
/// port is gone by then, and nobody else's is.
///
/// # Errors
///
/// Which other device it reaches.
pub fn port_is_free(
    kind: DeviceKind,
    port: u16,
    id: &str,
    letting_go: Option<&str>,
) -> Result<(), String> {
    let taken = match kind {
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
            a_third_s_port(port, id, letting_go, &ask_android(port))
        }
        DeviceKind::Simulator | DeviceKind::PhysicalIos => {
            let leases = smix_capsule::runner::machine_leases()?;
            another_ios_row(&leases, port, id, letting_go)
        }
    };
    taken.map_or(Ok(()), Err)
}

/// [`another_s_port`], when the other one is not `letting_go`.
fn a_third_s_port(
    port: u16,
    id: &str,
    letting_go: Option<&str>,
    asked: &Authority,
) -> Option<String> {
    another_s_port(port, id, asked)
        .filter(|_| letting_go.is_none_or(|old| another_s_port(port, old, asked).is_some()))
}

/// Why `port` cannot be `id`'s, when a runner or a forward of an iOS device
/// that is neither `id` nor `letting_go` is recorded on it and runs.
fn another_ios_row(
    leases: &LeaseDir,
    port: u16,
    id: &str,
    letting_go: Option<&str>,
) -> Option<String> {
    let on = smix_capsule::runner_rows::live_on_port_except(leases, port, id);
    on.live
        .iter()
        .chain(&on.unprobed)
        .find(|other| letting_go.is_none_or(|old| !other.device.eq_ignore_ascii_case(old)))
        .map(|other| other.up_refusal(leases, port, id))
}

/// Whether what the ledger says of `id` can be known, when `app` took its
/// lease: a ledger that does not read is no answer to whose it is now.
///
/// # Errors
///
/// Why it does not read.
pub fn ledger_reads(app: Option<&App>, id: &str) -> Result<(), String> {
    if !app.is_some_and(App::holds_device_lease) {
        return Ok(());
    }
    let leases = smix_capsule::runner::machine_leases()?;
    smix_lease::store::read(&leases, id)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Whether a live process other than this one holds `id`. A holder that could
/// not be read is not said to be one: what stops a runner asks again.
#[must_use]
pub fn is_another_s(id: &str) -> bool {
    LeaseDir::machine().is_some_and(|leases| matches!(foreign_holder(&leases, id), Ok(Some(_))))
}

/// Whether `app` holds `id`'s lease and the ledger says so still.
#[must_use]
pub fn holds(app: &App, id: &str) -> bool {
    app.holds_device_lease()
        && LeaseDir::machine()
            .and_then(|leases| smix_lease::store::read(&leases, id).ok().flatten())
            .is_some_and(|lease| lease.holder.pid == std::process::id())
}

/// Why the runner of `id`, a device this session does not hold, is left when
/// the session moves on: another live session has it, or this one has no lease on it.
#[must_use]
pub fn not_this_session_s(id: &str) -> String {
    let holder = LeaseDir::machine()
        .and_then(|leases| smix_lease::store::read(&leases, id).ok().flatten())
        .map(|lease| lease.holder)
        .filter(|holder| holder.pid != std::process::id())
        .filter(|holder| {
            smix_lease::holder::probe_checked(holder).is_ok_and(|live| live.identity_matches)
        });
    match holder {
        Some(holder) => format!(
            "another session holds {id} now (pid {}), so its runner was left as it is",
            holder.pid
        ),
        None => format!("this session does not hold {id} now, so its runner was left as it is"),
    }
}

/// Give `id`'s lease back when `app` holds it, for a device this session
/// may not reach, and say what became of the lease. Whoever drives the device
/// next is not refused for this server, and finds its runner in the ledger.
///
/// # Errors
///
/// Why the ledger still names this session.
pub fn leave(app: Option<&mut App>, id: &str) -> Result<&'static str, String> {
    match app {
        Some(app) if holds(app, id) => app
            .leave_device_lease()
            .map(|()| "this session's lease on it was given back")
            .map_err(|e| format!("this session's lease on {id} was not given back: {e}")),
        Some(_) | None => Ok("this session held no lease on it"),
    }
}

/// Whether `app` already drives `bundle` on the Android device `target`:
/// `front` says it is in front of the device, and its runner answers on its
/// port and sees it there. `false` leaves it to a bring-up to put that right.
///
/// # Errors
///
/// Why this session may not drive the device.
pub fn already_driving(
    target: &Target,
    bundle: &str,
    app: Option<&mut App>,
    front: impl FnOnce(&str) -> Option<String>,
) -> Result<bool, String> {
    let Some(app) = app else {
        return Ok(false);
    };
    let runner = app.driver().runner_client();
    if runner.and_then(|r| r.target_bundle_id()) != Some(bundle) {
        return Ok(false);
    }
    let port = target.port;
    // health-decider: whether this server is already driving the device
    // the caller named — deferred: this runner keeps no session that could
    // have died behind it; what can, its view of the device, is asked below.
    if !smix_capsule::health_ok(port) {
        return Ok(false);
    }
    take(app, target.kind, &target.id)?;
    if another_s_port(port, &target.id, &ask_android(port)).is_some() {
        return Ok(false);
    }
    Ok(
        front(&target.id).as_deref() == Some(bundle)
            && runner_view_is_current(port, bundle).is_ok(),
    )
}

/// Why `port` may not be forwarded to the device `id`, when `asked` says it
/// reaches another one: adb gives a port to whoever forwards it last.
#[must_use]
pub fn another_s_port(port: u16, id: &str, asked: &Authority) -> Option<String> {
    match decide(port, Some(id), asked) {
        Verdict::Proceed { .. } => None,
        Verdict::Refuse { reason } => Some(format!(
            "port {port} is not free for {id}: {reason} Nothing was started or changed; give \
             smix_use another `port`"
        )),
    }
}

/// What to say when the lease of `id` was refused with `why` once its runner
/// answered on `port`.
#[must_use]
pub fn left_running(why: &AdmissionError, id: &str, port: u16) -> String {
    let left = format!("{why}\nThe runner on {id} is left running on port {port}");
    match why {
        AdmissionError::InUse { .. } => {
            format!("{left}: stopping it could end the run of whoever holds the device now")
        }
        AdmissionError::HeldByRemains { .. }
        | AdmissionError::NotSettled { .. }
        | AdmissionError::Ledger(_) => left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_of_the_simulator_let_go_of_is_free_and_a_third_one_s_is_not() {
        let machine = tempfile::tempdir().expect("a temp dir");
        let leases = LeaseDir::at(machine.path());
        let proc = smix_lease::holder::identify_checked(std::process::id())
            .expect("the table answers")
            .expect("this process");
        let row = smix_lease::Resource::Runner {
            port: 22090,
            proc,
            bundle: None,
            log: None,
        };
        smix_lease::store::add_resource(&leases, "FIRST", row).expect("a runner");
        let taken = |letting_go| another_ios_row(&leases, 22090, "NEXT", letting_go);
        assert_eq!(taken(Some("FIRST")), None);
        assert!(taken(Some("THIRD")).is_some_and(|why| why.contains("FIRST")));
        assert!(taken(None).is_some_and(|why| why.contains("FIRST")));
    }

    #[test]
    fn the_port_of_the_emulator_let_go_of_is_free_and_a_third_one_s_is_not() {
        let reaches = Authority::Consulted(["emulator-6602".to_string()].into());
        let taken = |letting_go| a_third_s_port(28080, "emulator-6600", letting_go, &reaches);
        assert_eq!(taken(Some("emulator-6602")), None);
        assert!(taken(Some("emulator-6604")).is_some_and(|why| why.contains("emulator-6602")));
        assert!(taken(None).is_some_and(|why| why.contains("emulator-6602")));
    }

    #[test]
    fn a_port_that_reaches_another_device_is_not_taken_and_a_free_one_is() {
        let asked = |serials: &[&str]| {
            let held = serials.iter().map(ToString::to_string).collect();
            another_s_port(28080, "emulator-6600", &Authority::Consulted(held))
        };
        let why = asked(&["emulator-6602"]).expect("another device's");
        assert!(why.contains("port 28080 reaches emulator-6602"), "{why}");
        assert!(why.contains("Nothing was started"), "{why}");
        assert!(why.ends_with("give smix_use another `port`"), "{why}");
        assert_eq!(asked(&["emulator-6600"]), None);
        assert_eq!(asked(&[]), None);
        let unread = Authority::Unavailable { why: "x".into() };
        assert_eq!(another_s_port(28080, "emulator-6600", &unread), None);
    }

    #[test]
    fn a_lease_refused_after_the_runner_came_up_says_the_runner_is_left() {
        let left = "\nThe runner on emulator-6600 is left running on port 28080";
        let in_use = AdmissionError::InUse {
            device_id: "emulator-6600".into(),
            holder_pid: 45,
            holder_cmd: "smix run".into(),
            acquired_at: "2026-01-01T00:00:00Z".into(),
            idle_secs: None,
        };
        let said = left_running(&in_use, "emulator-6600", 28080);
        assert!(said.contains("in use by pid 45"), "{said}");
        assert!(
            said.contains(&format!("{left}: stopping it could end")),
            "{said}"
        );
        // nobody holds it: the last session left something behind
        let remains = AdmissionError::HeldByRemains {
            device_id: "emulator-6600".into(),
            holder_cmd: "smix run".into(),
        };
        let said = left_running(&remains, "emulator-6600", 28080);
        assert!(said.ends_with(left), "{said}");
    }
}
