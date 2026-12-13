//! `smix sim boot` hands an emulator on only once the system services
//! its first commands go through answer, under the kernel that held the
//! boot: `dumpsys power` and `dumpsys window`. A kernel that says it has
//! booted, and holds, may still be bringing them up.

use super::a_boot_is_held_before_smix_s_own_calls::{
    an_own_call, assert_held, readings_before_own_call,
};
use super::a_boot_is_said_last::boots_then;
use super::a_device_change_is_read_back::{Host, listed, result};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use smix_adb::Service;

/// The arm of an emulator found running whose console names its AVD.
pub(super) const NAMES_ITS_AVD: &str = "*emu\\ avd\\ name*) echo found-avd; echo OK; exit 0;;";

/// The arm under which `service` answers with its own dump.
fn answers(service: Service) -> String {
    format!(
        "*'{}'*) echo '{} MANAGER (dumpsys {})'; exit 0;;\n",
        service.read(),
        service.name().to_uppercase(),
        service.name()
    )
}

/// The arms under which every service the boot waits on answers. A
/// stand-in puts them ahead of its own `dumpsys` arms, which would
/// otherwise take the services' reads.
pub(super) fn services_answer() -> String {
    Service::ALL.map(answers).concat()
}

/// The arm under which `service` is not up until it has been asked
/// `from` times, counted in the file `count`.
fn answers_from(service: Service, count: &str, from: usize) -> String {
    format!(
        "*'{read}'*) echo x >> '{count}'; \
         if [ \"$(wc -l < '{count}')\" -ge {from} ]; then echo '{upper} MANAGER (dumpsys {name})'; \
         else echo \"Can't find service: {name}\"; fi; exit 0;;",
        read = service.read(),
        upper = service.name().to_uppercase(),
        name = service.name(),
    )
}

/// Where in `asked` `service` was asked.
fn asks_of(asked: &[String], service: Service) -> Vec<usize> {
    asked
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains(&service.read()))
        .map(|(at, _)| at)
        .collect()
}

/// Where in `asked` smix made its first own call after the boot.
fn first_own_call(asked: &[String]) -> usize {
    asked
        .iter()
        .position(|l| an_own_call(l))
        .unwrap_or_else(|| panic!("smix made no call of its own after the boot: {asked:?}"))
}

/// How many times the late service is asked before it answers: more than
/// the ten seconds of readings a boot has to hold, so its answer comes
/// after the hold is over.
const LATE: usize = 15;

/// `dumpsys power` is not up until it has been asked `LATE` times, after
/// the emulator has held its boot: the boot is said, and verified, only
/// once it answered, and it is not asked again after that.
#[test]
fn a_boot_is_verified_only_after_dumpsys_power_answered() {
    let host = Host::new("boot-power-late");
    host.adb(&format!(
        "{NAMES_ITS_AVD}\n{}\n{}\n{}",
        listed(),
        answers_from(Service::Power, &host.at("power-asked"), LATE),
        boots_then(&host.at("gone"), ":")
    ));
    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    let asked = host.asked();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let power = asks_of(&asked, Service::Power);
    assert_eq!(
        power.len(),
        LATE,
        "`dumpsys power` was asked {} times, not until it answered at the {LATE}th: {asked:?}",
        power.len()
    );
    assert!(
        power[LATE - 1] < first_own_call(&asked),
        "smix made a call of its own before `dumpsys power` answered: {asked:?}"
    );
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
}

/// An emulator found running and booted whose `dumpsys power` answers
/// only from its third ask: smix asks the services at once, finds power
/// not up, and waits for the boot as for one it started, until the boot
/// held and power answered, before any call of its own.
#[test]
fn an_emulator_found_running_whose_power_is_not_up_is_waited_for() {
    const ANSWERS_AT: usize = 3;
    let host = Host::new("found-power-late");
    let gone = host.at("gone");
    host.adb(&format!(
        "{NAMES_ITS_AVD}\n{}\n{}\n{}",
        listed(),
        answers_from(Service::Power, &host.at("power-asked"), ANSWERS_AT),
        boots_then(&gone, ":")
    ));
    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    let asked = host.asked();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let own_call = first_own_call(&asked);
    let power = asks_of(&asked, Service::Power);
    assert_eq!(
        power.iter().filter(|at| **at < own_call).count(),
        ANSWERS_AT,
        "`dumpsys power` was not asked until it answered at the {ANSWERS_AT}rd ask: {asked:?}"
    );
    let readings: Vec<usize> = asked
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains("boot_id"))
        .map(|(at, _)| at)
        .collect();
    assert!(
        readings.len() >= 2 && power[0] < readings[1],
        "the services were not asked right after the first reading of an emulator \
         found booted: {asked:?}"
    );
    assert_held(&gone, readings_before_own_call(&asked), &asked);
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
}
