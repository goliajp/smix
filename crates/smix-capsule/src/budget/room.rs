//! Whether one named device has room to boot beside what runs.

use super::running::{booted, counted_home, emulators, listed, with_ledgers};
use super::{Class, RoomError, Running, Verdict, avd_class, decide, limits, machine, running};
use smix_simctl::DeviceControlError;
use smix_simctl::registry::{DeviceKind, is_emulator_serial};
use smix_target::Host;

/// What a look for room found.
#[derive(Debug)]
pub struct Room<'h> {
    /// Whether the device may boot.
    pub verdict: Verdict,
    /// What stopped simctl, when the running simulators could not be
    /// counted for an emulator's boot: simctl has no part in starting one,
    /// so its failure leaves them out of the count and does not refuse it.
    pub simulators_unread: Option<&'h DeviceControlError>,
}

/// The device adds nothing to weigh: it is already running, it is a
/// physical device, or nothing resolves it (the boot itself then says so).
const NOTHING_TO_WEIGH: Room<'static> = Room {
    verdict: Verdict::Boot,
    simulators_unread: None,
};

/// Weigh a new boot against the host inventory. A running target adds no weight.
pub fn check_boot<'h>(host: &'h Host, device_ref: &str) -> Result<Room<'h>, RoomError<'h>> {
    let kind = match host.registered(device_ref) {
        Some(sim) => sim.kind,
        None if is_emulator_serial(device_ref) => DeviceKind::Emulator,
        None => DeviceKind::Simulator,
    };
    match kind {
        DeviceKind::Simulator => for_a_simulator(host, device_ref),
        DeviceKind::Emulator => for_an_emulator(host, device_ref),
        DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => Ok(NOTHING_TO_WEIGH),
    }
}

fn for_a_simulator<'h>(host: &'h Host, device_ref: &str) -> Result<Room<'h>, RoomError<'h>> {
    let up = running(host)?;
    let udid = host
        .registered(device_ref)
        .map_or(device_ref, |s| s.udid.as_str());
    if up.iter().any(|r| r.id.eq_ignore_ascii_case(udid)) {
        return Ok(NOTHING_TO_WEIGH);
    }
    let target = listed(host.simulators())
        .map_err(RoomError::Unlisted)?
        .iter()
        .find(|d| d.udid.eq_ignore_ascii_case(udid));
    match target {
        None => Ok(NOTHING_TO_WEIGH),
        Some(d) => weigh(Class::of_device_type(&d.device_type_identifier), &up, None),
    }
}

/// The simulators are listed only for an emulator that is off: they hold
/// memory it would have to share.
fn for_an_emulator<'h>(host: &'h Host, device_ref: &str) -> Result<Room<'h>, RoomError<'h>> {
    let (emulators, _) = emulators(counted_home()?.as_deref());
    let Some(avd) = host.registered(device_ref).and_then(|s| s.avd_name()) else {
        return Ok(NOTHING_TO_WEIGH);
    };
    if emulators.iter().any(|r| r.avd.as_deref() == Some(avd)) {
        return Ok(NOTHING_TO_WEIGH);
    }
    let (up, unread) = beside(booted(host), emulators);
    weigh(avd_class(avd), &with_ledgers(up), unread)
}

/// What an emulator shares the machine with, and what stopped simctl when
/// the simulators are missing from it.
fn beside<E>(
    simulators: Result<Vec<Running>, E>,
    emulators: Vec<Running>,
) -> (Vec<Running>, Option<E>) {
    let (mut up, unread) = match simulators {
        Ok(up) => (up, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    up.extend(emulators);
    (up, unread)
}

fn weigh<'h>(
    target: Class,
    up: &[Running],
    simulators_unread: Option<&'h DeviceControlError>,
) -> Result<Room<'h>, RoomError<'h>> {
    let m = machine();
    Ok(Room {
        verdict: decide(target, up, m, limits(m.total_gib)?),
        simulators_unread,
    })
}

/// Explain a refused boot with the same recovery steps at every entry point.
pub fn refusal(why: &str) -> String {
    format!(
        "not booting: {why}.\n  shut one down (`smix status` lists them, \
             `smix cleanup --owner <task>` takes a task's), or wait with --wait-ms <ms>"
    )
}

/// Require room before starting a simulator through an entry point without a wait option.
pub fn require_room(host: &Host, device: &str) -> Result<(), String> {
    match check_boot(host, device).map_err(|e| e.to_string())?.verdict {
        Verdict::Boot => Ok(()),
        Verdict::Refuse(why) => Err(refusal(&why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{Limits, Machine};

    fn up(id: &str, class: Class) -> Running {
        Running {
            id: id.into(),
            serial_known: true,
            avd: None,
            class,
            owner: None,
            since: None,
        }
    }

    /// The verdict on an Android phone beside these simulators.
    fn phone_beside(simulators: Result<Vec<Running>, &str>) -> (Verdict, Option<&str>) {
        let emulators = vec![up("emulator-5996", Class::AndroidPhone)];
        let (up, unread) = beside(simulators, emulators);
        assert!(up.iter().any(|r| r.id == "emulator-5996"), "{up:?}");
        let machine = Machine {
            total_gib: Some(64),
            pressure_level: Some(1),
            free_percent: Some(60),
        };
        let limits = Limits {
            budget_gib: 38,
            heavy_alone: true,
        };
        let verdict = decide(Class::AndroidPhone, &up, machine, limits);
        (verdict, unread)
    }

    #[test]
    fn an_emulator_is_weighed_beside_the_simulators_simctl_listed() {
        let tv = phone_beside(Ok(vec![up("SIM-TV", Class::Tv)]));
        assert!(
            matches!(&tv, (Verdict::Refuse(w), None) if w.contains("SIM-TV") && w.contains("runs alone")),
            "{tv:?}"
        );
        let phones = ["SIM-1", "SIM-2", "SIM-3"].map(|id| up(id, Class::Phone));
        let full = phone_beside(Ok(phones.to_vec()));
        assert!(
            matches!(&full, (Verdict::Refuse(w), None) if w.contains("SIM-3") && w.contains("about 34 of a 38 GiB")),
            "{full:?}"
        );
        assert_eq!(phone_beside(Ok(Vec::new())), (Verdict::Boot, None));
    }

    #[test]
    fn a_list_that_failed_leaves_the_emulators_and_says_why() {
        assert_eq!(
            phone_beside(Err("timed out")),
            (Verdict::Boot, Some("timed out"))
        );
    }
}
