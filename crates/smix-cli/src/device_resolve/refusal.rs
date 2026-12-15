//! What to say when an emulator alias cannot be turned into a device.

use crate::CliError;
use smix_simctl::registry::{EmulatorAddress, RegisteredSim, Unanswering};

/// One wording, read by both the driving path and `sim boot`: they refuse
/// for the same reasons, and two copies of a sentence drift.
///
/// Only an AVD with no emulator on this machine is told to start one. An
/// emulator that is here and not answering adb is said as that: starting
/// a second one for the same AVD is not what it needs.
pub(crate) fn emulator_address_refusal(
    device_ref: &str,
    sim: &RegisteredSim,
    addr: EmulatorAddress,
) -> CliError {
    use smix_error::Cause;
    let cause = match &addr {
        // the device the alias names is not up, or is up and not answering
        EmulatorAddress::NotRunning { .. } | EmulatorAddress::NotAnswering { .. } => Cause::Device,
        // this machine's record of the device has no name to find it by
        EmulatorAddress::NoIdentityRecorded { .. } => Cause::Host,
        // an answer that was asked for as a refusal
        EmulatorAddress::At { .. } | EmulatorAddress::MovedTo { .. } => Cause::Smix,
    };
    let said = match addr {
        EmulatorAddress::NotRunning {
            avd,
            slot_now: Some(other),
        } => format!(
            "{device_ref} names the AVD `{avd}`, which is not running. {} is running \
             `{other}` — a different device that happens to hold the port this alias \
             was registered on. Start yours with `smix sim boot --device {device_ref}`.",
            sim.udid
        ),
        EmulatorAddress::NotRunning {
            avd,
            slot_now: None,
        } => format!(
            "{device_ref} names the AVD `{avd}`, which is not running. \
             Start it with `smix sim boot --device {device_ref}`."
        ),
        EmulatorAddress::NotAnswering { avd, seen } => not_answering(device_ref, &avd, seen),
        EmulatorAddress::NoIdentityRecorded { serial } => format!(
            "{device_ref} records the port {serial} and nothing else, and a port is \
             whichever emulator booted into it first — it may be somebody else's \
             today. Register it once while yours is running and the AVD name is \
             kept: `smix sim register {device_ref} --device {serial} --kind emulator`."
        ),
        // Both of these are answers, not refusals; the callers take them
        // before ever asking for a sentence.
        EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } => format!(
            "{device_ref} resolves to {serial}; this is not a refusal and nothing \
             should have asked for one"
        ),
    };
    CliError::said(cause, said)
}

pub(crate) fn not_answering(device_ref: &str, avd: &str, seen: Unanswering) -> String {
    match seen {
        Unanswering::Listed { serial, state } => format!(
            "{device_ref} names the AVD `{avd}`, whose emulator is on this machine and is \
             not answering adb: adb lists {serial} as `{state}`, not `device`. Whether it is \
             starting, restarting or shutting down was not read. Run the command again once \
             `adb devices` lists {serial} as `device`."
        ),
        Unanswering::Unnamed {
            serial,
            state,
            pid,
            unread,
        } => {
            let process = pid.map_or_else(String::new, |pid| {
                format!(" The emulator process started for `{avd}` (pid {pid}) took that port.")
            });
            let why = unread.map_or_else(String::new, |why| format!(" ({why})"));
            format!(
                "{device_ref} names the AVD `{avd}`, and no emulator answers to that name. \
                 adb lists {serial} as `{state}`, and {serial} did not say which AVD it \
                 runs{why}, so whether it is `{avd}` is not known.{process} Run the command \
                 again once it says (`adb -s {serial} emu avd name`); if it names another \
                 AVD, yours is not running and `smix sim boot --device {device_ref}` \
                 starts it."
            )
        }
        Unanswering::Unlisted { pid, serial } => {
            let started = serial.map_or_else(
                || format!("pid {pid}"),
                |serial| format!("pid {pid}, started as {serial}"),
            );
            format!(
                "{device_ref} names the AVD `{avd}`, whose emulator process is running \
                 ({started}) and adb lists no device for it. Whether it is starting, \
                 restarting or shutting down was not read. Run the command again once \
                 `adb devices` lists it as `device`."
            )
        }
    }
}

/// What to say when no device answers to `device_ref`. A name nothing
/// registered is the caller's only when the registry was read: one that
/// does not open holds nothing, and every name is unknown to it.
pub(crate) fn unaddressed(device_ref: &str, e: &smix_target::TargetError) -> CliError {
    use smix_target::TargetError as E;
    if matches!(e, E::Unknown { .. } | E::NotAddressable(_))
        && let Some(unread) = unread_registry(device_ref)
    {
        return unread;
    }
    // the caller turned the errors that are judged elsewhere into their own
    CliError::said(whose(e).unwrap_or(smix_error::Cause::Smix), e.to_string())
}

/// The failure of a registry that does not open, for the device that was
/// looked up in it; `None` when it opens, or when this machine keeps none.
fn unread_registry(device_ref: &str) -> Option<CliError> {
    let host = crate::host::host();
    let (book, why) = host.registry().unread()?;
    let said = smix_sdk::consent::unread_registry(book, device_ref, why);
    Some(CliError::host(said))
}

/// Whose failure it is that a device could not be addressed; `None` where
/// the error does not say.
pub(crate) fn whose(e: &smix_target::TargetError) -> Option<smix_error::Cause> {
    use smix_error::Cause;
    use smix_target::TargetError as E;
    match e {
        // the caller named a device nobody registered, or a port that is none
        E::Unknown { .. } | E::NotAddressable(_) | E::MissingPort { .. } | E::BadEnvPort(_) => {
            Some(Cause::Flow)
        }
        // a ledger of this machine, or its simctl or adb, did not answer
        E::PortUnreadable { .. } | E::SimctlUnanswered { .. } | E::AdbUnanswered { .. } => {
            Some(Cause::Host)
        }
        // these two are judged where they are turned into an error of their own
        E::Registry(_) | E::Emulator { .. } => None,
        // the port answers for another device of this machine's, or for none it can name
        E::PortOwner { .. } => Some(Cause::Host),
        // a device nothing knows, or no device named where the port has two
        E::NoPlatform(e) => Some(crate::cmd::runner::whose::no_platform_cause(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_not_addressed_is_the_caller_s_naming_or_the_machine_s_silence() {
        use smix_error::Cause;
        use smix_target::TargetError;
        let no_port = TargetError::MissingPort {
            endpoint: "host".into(),
        };
        assert_eq!(whose(&no_port), Some(Cause::Flow));
        let silent = TargetError::SimctlUnanswered {
            device: "made-up".into(),
            why: "timed out".into(),
        };
        assert_eq!(whose(&silent), Some(Cause::Host));
        let unknown = TargetError::NoPlatform(smix_target::NoPlatform::Device("made-up".into()));
        assert_eq!(whose(&unknown), Some(Cause::Flow));
    }

    #[test]
    fn an_emulator_alias_that_is_not_a_device_today_says_whose_failure_it_is() {
        use smix_error::Cause;
        let sim: RegisteredSim = serde_json::from_value(serde_json::json!({
            "deviceName": "Pixel", "kind": "emulator", "udid": "emulator-6610",
            "runtime": "", "deviceType": "", "avdName": "pixel_avd",
        }))
        .expect("a registry row");
        let avd = || "pixel_avd".to_string();
        let serial = || "emulator-6610".to_string();
        let seen = Unanswering::Unlisted {
            pid: 4242,
            serial: None,
        };
        let cases = [
            (
                EmulatorAddress::NotRunning {
                    avd: avd(),
                    slot_now: None,
                },
                Cause::Device,
            ),
            (
                EmulatorAddress::NotAnswering { avd: avd(), seen },
                Cause::Device,
            ),
            (
                EmulatorAddress::NoIdentityRecorded { serial: serial() },
                Cause::Host,
            ),
            (EmulatorAddress::At { serial: serial() }, Cause::Smix),
        ];
        assert_eq!(cases.len(), 4);
        for (addr, cause) in cases {
            assert_eq!(emulator_address_refusal("pixel", &sim, addr).whose(), cause);
        }
    }

    fn said(addr: EmulatorAddress) -> String {
        let sim: RegisteredSim = serde_json::from_value(serde_json::json!({
            "deviceName": "Pixel", "kind": "emulator", "udid": "emulator-6610",
            "runtime": "", "deviceType": "", "avdName": "pixel_avd",
        }))
        .expect("a registry row");
        emulator_address_refusal("pixel", &sim, addr).to_string()
    }

    fn not_answering(seen: Unanswering) -> String {
        said(EmulatorAddress::NotAnswering {
            avd: "pixel_avd".into(),
            seen,
        })
    }

    const START_IT: &str = "Start it with `smix sim boot --device pixel`";

    #[test]
    fn only_an_avd_with_no_emulator_here_is_told_to_start_one() {
        let absent = said(EmulatorAddress::NotRunning {
            avd: "pixel_avd".into(),
            slot_now: None,
        });
        assert!(
            absent.contains("which is not running") && absent.contains(START_IT),
            "{absent}"
        );
        let here = [
            not_answering(Unanswering::Listed {
                serial: "emulator-6610".into(),
                state: "offline".into(),
            }),
            not_answering(Unanswering::Unlisted {
                pid: 4242,
                serial: Some("emulator-6610".into()),
            }),
        ];
        for sentence in &here {
            assert!(
                !sentence.contains("not running") && !sentence.contains("smix sim boot"),
                "{sentence}"
            );
        }
        assert_eq!(here.len(), 2);
    }

    #[test]
    fn an_emulator_adb_lists_in_another_state_is_said_with_that_state() {
        let sentence = not_answering(Unanswering::Listed {
            serial: "emulator-6610".into(),
            state: "offline".into(),
        });
        assert!(
            sentence.contains("adb lists emulator-6610 as `offline`, not `device`")
                && sentence.contains("`pixel_avd`"),
            "{sentence}"
        );
    }

    #[test]
    fn an_emulator_that_did_not_say_its_avd_is_not_said_to_be_this_one_or_another() {
        let sentence = not_answering(Unanswering::Unnamed {
            serial: "emulator-6612".into(),
            state: "device".into(),
            pid: None,
            unread: None,
        });
        assert!(!sentence.contains("pid"), "{sentence}");
        assert!(
            sentence.contains("adb lists emulator-6612 as `device`")
                && sentence.contains("did not say which AVD it runs")
                && sentence.contains("whether it is `pixel_avd` is not known"),
            "{sentence}"
        );
        assert!(!sentence.contains(START_IT), "{sentence}");
    }

    #[test]
    fn an_unnamed_emulator_on_the_port_this_avd_s_process_took_is_said_with_its_pid() {
        let sentence = not_answering(Unanswering::Unnamed {
            serial: "emulator-6612".into(),
            state: "device".into(),
            pid: Some(4242),
            unread: None,
        });
        assert!(
            sentence
                .contains("The emulator process started for `pixel_avd` (pid 4242) took that port"),
            "{sentence}"
        );
    }

    #[test]
    fn a_live_emulator_process_adb_does_not_list_is_said_with_its_pid() {
        let with_port = not_answering(Unanswering::Unlisted {
            pid: 4242,
            serial: Some("emulator-6610".into()),
        });
        assert!(
            with_port.contains("(pid 4242, started as emulator-6610)")
                && with_port.contains("adb lists no device for it"),
            "{with_port}"
        );
        let without = not_answering(Unanswering::Unlisted {
            pid: 4242,
            serial: None,
        });
        assert!(without.contains("(pid 4242)"), "{without}");
    }
}
