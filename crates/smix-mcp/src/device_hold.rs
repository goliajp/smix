//! What is asked of a device before this session drives it, and the lease that
//! says to everybody else that it does.

use smix_capsule::runner_android::runner_view_is_current;
use smix_sdk::App;
use smix_sdk::port_owner::{Authority, Verdict, ask_android, decide};
use smix_simctl::registry::DeviceKind;

use crate::Target;

/// Hold `id`'s lease for `app` until the device is released.
///
/// # Errors
///
/// Who holds it, when somebody else does.
pub fn hold(app: &mut App, id: &str) -> Result<(), String> {
    let Some(leases) = smix_lease::store::LeaseDir::machine() else {
        return Ok(());
    };
    let settled = app
        .hold_device_lease(&leases, id, &smix_capsule::reconcile::Reconciler)
        .map_err(|e| e.to_string())?;
    for report in settled {
        eprintln!("settled first: {}", report.line);
    }
    Ok(())
}

/// Take the Android device `id` for `app`: whether smix answers for it and
/// whose run is on it, then its lease when `app` holds none. An iOS device is
/// left as it is.
///
/// # Errors
///
/// Why this session may not drive it.
pub fn take(app: &mut App, kind: DeviceKind, id: &str) -> Result<(), String> {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => return Ok(()),
        DeviceKind::Emulator => smix_capsule::device_fence::check(id).map_err(String::from)?,
        // registering it was its owner's answer
        DeviceKind::PhysicalAndroid => {}
    }
    let leases = smix_capsule::runner::machine_leases()?;
    smix_capsule::holder_gate::android_gate(&leases, id, false, "up").map_err(String::from)?;
    if app.holds_device_lease() {
        return Ok(());
    }
    hold(app, id)
}

/// Whether `app` already drives `bundle` on the Android device `target`: its
/// runner answers on its port and sees the app `front` says is in front of the
/// device. `false` leaves it to a bring-up to put that right.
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
    let front = front(&target.id).unwrap_or_default();
    Ok(runner_view_is_current(port, &front).is_ok())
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

/// What to say when the lease of `id` was refused with `why` after its runner
/// came up on `port`.
#[must_use]
pub fn left_running(why: &str, id: &str, port: u16) -> String {
    format!(
        "{why}\nThe runner just started on {id} is left running on port {port}, recorded in the \
         device's ledger: stopping it could end the run of whoever holds the device now"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let said = left_running("in use by pid 45", "emulator-6600", 28080);
        assert!(said.starts_with("in use by pid 45\n"), "{said}");
        assert!(
            said.contains("started on emulator-6600 is left running on port 28080, recorded"),
            "{said}"
        );
    }
}
