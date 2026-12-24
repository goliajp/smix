//! `smix runner down`: which runner a teardown stops.
//!
//! A consumer with an iOS runner on 22087 and an Android one on 22089 ran
//! `runner down --device emulator-5560` and lost the iOS one: without
//! `--platform android` the device was not read at all, and the default
//! port was closed. `--device` now names the runner — its platform from
//! the device, and on iOS the port its record gives.

use crate::cmd::host_read_back::{Forward, Runner};
use crate::platform::resolve_run_platform;
use crate::{CliError, RunPlatform};
use smix_capsule::holder_gate::DownError;
use smix_error::Cause;
use smix_simctl::registry::DeviceKind;

/// Which platform's runner to stop: the one said, else the device's,
/// else iOS's, the platform whose runners are named by port alone.
pub(crate) fn down_platform(
    explicit: Option<RunPlatform>,
    device_kind: Option<DeviceKind>,
) -> Result<RunPlatform, String> {
    match (explicit, device_kind) {
        (Some(p), _) => Ok(p),
        (None, Some(k)) => resolve_run_platform(None, Some(k)),
        (None, None) => Ok(RunPlatform::Ios),
    }
}

/// What this machine records for a device on the iOS side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recorded {
    /// A runner, on this port.
    Runner(u16),
    /// A port forward on this port and no runner: what a bring-up that
    /// failed leaves.
    ForwardOnly(u16),
}

/// The port of the iOS runner driving `device`, from its record, or of
/// the forward recorded with no runner.
///
/// A port given beside the device has to be the recorded one: two that
/// disagree name two things, and stopping either one is a guess. With
/// no record, only `--include-unrecorded` with a port says which runner.
pub(crate) fn ios_down_port(
    device: &str,
    recorded: Option<Recorded>,
    flag: Option<u16>,
    include_unrecorded: bool,
) -> Result<u16, String> {
    match (recorded, flag) {
        (Some(Recorded::Runner(r)), Some(f)) if r != f => {
            Err(two_runners_named(device, r, f, "stopped", "stop"))
        }
        (Some(Recorded::ForwardOnly(r)), Some(f)) if r != f => Err(format!(
            "{device} has no runner recorded, only a port forward on port {r}, not {f} — \
             nothing was stopped. Name one: drop --runner-port to stop {device}'s port \
             forward, or drop --device to stop the runner on {f}."
        )),
        (Some(Recorded::Runner(r) | Recorded::ForwardOnly(r)), _) => Ok(r),
        (None, Some(f)) if include_unrecorded => Ok(f),
        (None, _) => Err(format!(
            "no runner is recorded for {device}, so nothing was stopped. \
             `smix status` shows which runners are up and where; a runner \
             this machine has no record of is stopped with --runner-port <port> \
             --include-unrecorded."
        )),
    }
}

/// The refusal every runner verb gives a device and a port that name two
/// runners: both are said, and so is how to name one.
fn two_runners_named(device: &str, recorded: u16, typed: u16, done: &str, verb: &str) -> String {
    format!(
        "the runner recorded for {device} is on port {recorded}, not {typed} — \
         nothing was {done}. Name one runner: drop --runner-port to {verb} \
         {device}'s. `smix status --all` shows what is recorded on port {typed} and for \
         which device: look there before dropping --device to {verb} that one."
    )
}

/// The port of the iOS runner to cycle for `device`, from its record. A
/// port typed beside the device has to be that runner's, as for `down`.
pub(crate) fn ios_cycle_port(
    device: &str,
    recorded: Option<Recorded>,
    typed: Option<u16>,
) -> Result<u16, String> {
    one_runner_s_port(device, recorded, typed, "cycled", "cycle")
}

/// The same for the runner a supervisor is started on.
pub(crate) fn ios_supervise_port(
    device: &str,
    recorded: Option<Recorded>,
    typed: Option<u16>,
) -> Result<u16, String> {
    one_runner_s_port(device, recorded, typed, "supervised", "supervise")
}

fn one_runner_s_port(
    device: &str,
    recorded: Option<Recorded>,
    typed: Option<u16>,
    done: &str,
    verb: &str,
) -> Result<u16, String> {
    match (recorded, typed) {
        (Some(Recorded::Runner(r)), Some(t)) if r != t => {
            Err(two_runners_named(device, r, t, done, verb))
        }
        (Some(Recorded::Runner(r)), _) => Ok(r),
        (Some(Recorded::ForwardOnly(r)), _) => Err(format!(
            "{device} has no runner recorded, only a port forward on port {r}, so there is \
             none to {verb}. `smix runner down --device {device}` stops the forward, and \
             `smix runner up --device {device} --app <bundle-id>` starts a runner."
        )),
        (None, _) => Err(format!(
            "no runner is recorded for {device}, so there is none to {verb}. \
             `smix runner up --device {device} --app <bundle-id>` starts one."
        )),
    }
}

/// What this machine records for `device`: its runner, else a port
/// forward a bring-up that failed left.
pub(crate) fn recorded_port(device: &str) -> Result<Option<Recorded>, CliError> {
    let udid = crate::resolve_device(device)?;
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let found = smix_capsule::runner_state::find(
        &leases,
        smix_capsule::runner_state::Lookup::Device(&udid),
    )
    // a ledger that does not list or read, a process that cannot be
    // asked whether it runs, several runners recorded on one port
    .map_err(CliError::host)?;
    if let Some(st) = found {
        return Ok(Some(Recorded::Runner(st.port)));
    }
    let android = crate::cmd::host_read_back::runner::recorded_runner(&leases, &udid);
    if let Some((port, _)) = android.map_err(CliError::host)? {
        return Ok(Some(Recorded::Runner(port)));
    }
    let forward =
        smix_capsule::runner_rows::recorded_forward(&leases, &udid).map_err(CliError::host)?;
    Ok(forward.map(|(port, _)| Recorded::ForwardOnly(port)))
}

/// What the command line and the environment said about the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PortSaid {
    /// `--runner-port` was typed.
    Typed(u16),
    /// Only `SMIX_RUNNER_PORT` gave one.
    Exported(u16),
    Neither,
}

impl PortSaid {
    pub(crate) fn new(port: Option<u16>, from_env: bool) -> Self {
        match (port, from_env) {
            (Some(p), false) => PortSaid::Typed(p),
            (Some(p), true) => PortSaid::Exported(p),
            (None, _) => PortSaid::Neither,
        }
    }

    /// The port, wherever it came from.
    pub(crate) fn said(self) -> Option<u16> {
        match self {
            PortSaid::Typed(p) | PortSaid::Exported(p) => Some(p),
            PortSaid::Neither => None,
        }
    }

    /// The port somebody typed. Beside a device the variable's port is
    /// the shell's default, not a second runner somebody named.
    pub(crate) fn typed(self) -> Option<u16> {
        match self {
            PortSaid::Typed(p) => Some(p),
            PortSaid::Exported(_) | PortSaid::Neither => None,
        }
    }
}

/// The runner a `down` with no device stops: the port typed, else the one
/// `SMIX_RUNNER_PORT` names, with the sentence that says it came from
/// there. One port is one runner; neither is no runner, never the machine.
pub(crate) fn unnamed_down_port(said: PortSaid) -> Result<(u16, Option<String>), String> {
    match said {
        PortSaid::Typed(port) => Ok((port, None)),
        PortSaid::Exported(port) => Ok((
            port,
            Some(format!(
                "runner down: no --device and no --runner-port, so this stops the \
                 runner on port {port}, from SMIX_RUNNER_PORT"
            )),
        )),
        PortSaid::Neither => Err(
            "runner down stops one runner: name it with --device <DEVICE> or \
             --runner-port <PORT>. Nothing was stopped; `smix status` shows \
             which are up, and `smix down` is the one that stops everything smix \
             started on this machine."
                .to_string(),
        ),
    }
}

/// The refusal of `--device` with `--include-unrecorded` and a typed port,
/// when nothing is recorded for the device and the port is another's: the
/// consent is for a runner no ledger knows, not for that one.
fn another_s_port(device: &str, udid: &str, port: u16) -> Result<Option<String>, CliError> {
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let on = smix_capsule::runner_rows::live_on_port_except(&leases, port, udid);
    Ok(on.row().map(|row| {
        format!(
            "no runner is recorded for {device}, and port {port} is recorded for {b}'s {what} \
             (pid {pid}) — nothing was stopped. --include-unrecorded ends a runner no device is \
             recorded for; {b}'s is stopped with smix runner down --device {b}.",
            b = row.device,
            what = row.what,
            pid = row.pid
        )
    }))
}

pub(crate) async fn run(
    platform: Option<RunPlatform>,
    device: Option<String>,
    include_unrecorded: bool,
    take_over: bool,
    port: PortSaid,
) -> Result<(), CliError> {
    crate::cmd::runner::by_kind::platform_agrees(platform, device.as_deref())?;
    let kind = device.as_deref().map(crate::device_kind_of);
    // a kind that is known always has a platform: the refusal is for none
    let platform =
        down_platform(platform, kind).map_err(|said| CliError::said(Cause::Smix, said))?;
    if platform == RunPlatform::Android {
        let serial = device.ok_or_else(|| {
            CliError::said(
                Cause::Flow,
                "runner down --platform android needs --device <adb-serial>: \
                 an adb command without one acts on whichever device is attached",
            )
        })?;
        let serial = crate::resolve_android_serial(&serial)?;
        let runner = Runner::before(Some(&serial), None);
        smix_capsule::runner_android::down_with(&serial, take_over)
            .map_err(crate::cmd::runner::whose::android_not_down)?;
        runner.stopped_on_android(&serial).await;
        return Ok(());
    }
    let (id, recorded, port) = match device {
        Some(d) => {
            let udid = crate::resolve_device(&d)?;
            let recorded = recorded_port(&d)?;
            let port = ios_down_port(&d, recorded, port.typed(), include_unrecorded)
                .map_err(|named| CliError::said(Cause::Flow, named))?;
            if recorded.is_none()
                && let Some(why) = another_s_port(&d, &udid, port)?
            {
                return Err(CliError::host(why));
            }
            (Some(udid), recorded, port)
        }
        None => {
            let (port, from_the_variable) =
                unnamed_down_port(port).map_err(|unnamed| CliError::said(Cause::Flow, unnamed))?;
            if let Some(note) = from_the_variable {
                eprintln!("{note}");
            }
            (None, None, port)
        }
    };
    let forward = Forward::before(id.as_deref(), port);
    let runner = Runner::before(id.as_deref(), Some(port));
    let down = match (&id, recorded) {
        (Some(udid), Some(Recorded::Runner(_) | Recorded::ForwardOnly(_))) => {
            smix_capsule::runner::down_device(udid, include_unrecorded, take_over)
        }
        // `ios_down_port` let a device with no row through for
        // `--include-unrecorded` alone
        (Some(udid), None) => smix_capsule::runner::down_unrecorded(udid, port),
        (None, _) if take_over => smix_capsule::runner::down_taking_over(port, include_unrecorded),
        (None, _) if include_unrecorded => smix_capsule::runner::down_including_unrecorded(port),
        (None, _) => smix_capsule::runner::down(port),
    };
    match down {
        Ok(()) => {
            forward.stopped(runner);
            Ok(())
        }
        // attempted and not finished: what is there now is still read
        Err(DownError::Failed(why)) => Err(forward.not_stopped(runner, why)),
        // another run holds the device, whose it is did not read, a process
        // nothing recorded holds the port, or the phone may not be reached
        Err(DownError::Refused { device, why }) => {
            let cause = crate::cmd::runner::whose_ios::refused_whose(device.as_deref());
            Err(CliError::said(cause, why))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_says_which_platform_s_runner_goes() {
        assert_eq!(
            down_platform(None, Some(DeviceKind::Emulator)),
            Ok(RunPlatform::Android)
        );
        assert_eq!(
            down_platform(None, Some(DeviceKind::PhysicalAndroid)),
            Ok(RunPlatform::Android)
        );
        assert_eq!(
            down_platform(None, Some(DeviceKind::Simulator)),
            Ok(RunPlatform::Ios)
        );
    }

    #[test]
    fn a_platform_said_outright_wins_and_neither_is_ios() {
        assert_eq!(
            down_platform(Some(RunPlatform::Ios), Some(DeviceKind::Emulator)),
            Ok(RunPlatform::Ios)
        );
        assert_eq!(down_platform(None, None), Ok(RunPlatform::Ios));
    }

    #[test]
    fn an_ios_device_s_runner_is_the_one_its_record_names() {
        assert_eq!(
            ios_down_port("sim-a", Some(Recorded::Runner(22091)), None, false),
            Ok(22091)
        );
        assert_eq!(
            ios_down_port("sim-a", Some(Recorded::Runner(22091)), Some(22091), false),
            Ok(22091)
        );
    }

    #[test]
    fn a_port_that_is_not_the_device_s_runner_stops_nothing() {
        let e =
            ios_down_port("sim-a", Some(Recorded::Runner(22091)), Some(22087), true).unwrap_err();
        assert!(e.contains("22091") && e.contains("22087"), "{e}");
    }

    /// The same rule `down` has: a device and a port that disagree name
    /// two runners, and cycling the device's while ignoring the port is a
    /// guess about which one was meant.
    #[test]
    fn a_port_that_is_not_the_device_s_runner_cycles_nothing() {
        let got = ios_cycle_port("sim-a", Some(Recorded::Runner(22091)), Some(22087));
        assert!(
            got.as_ref()
                .is_err_and(|e| e.contains("22091") && e.contains("22087") && e.contains("sim-a")),
            "a device on 22091 and --runner-port 22087 were both given: {got:?}"
        );
        assert_eq!(
            ios_cycle_port("sim-a", Some(Recorded::Runner(22091)), Some(22091)),
            Ok(22091)
        );
        assert_eq!(
            ios_cycle_port("sim-a", Some(Recorded::Runner(22091)), None),
            Ok(22091)
        );
        let none = ios_cycle_port("sim-a", None, Some(22087)).unwrap_err();
        assert!(none.contains("no runner is recorded for sim-a"), "{none}");
    }

    #[test]
    fn a_port_is_typed_only_when_the_command_line_gave_it() {
        assert_eq!(PortSaid::new(Some(22091), false).typed(), Some(22091));
        assert_eq!(PortSaid::new(Some(22091), true).typed(), None);
        assert_eq!(PortSaid::new(None, false), PortSaid::Neither);
    }

    #[test]
    fn a_down_with_no_device_takes_one_port_and_says_when_it_was_the_variable_s() {
        assert_eq!(unnamed_down_port(PortSaid::Typed(22091)), Ok((22091, None)));
        let (port, note) = unnamed_down_port(PortSaid::Exported(22093)).expect("one port");
        assert_eq!(port, 22093);
        let note = note.expect("says where the port came from");
        assert!(
            note.contains("port 22093") && note.contains("from SMIX_RUNNER_PORT"),
            "{note}"
        );
        let none = unnamed_down_port(PortSaid::Neither).unwrap_err();
        assert!(none.contains("Nothing was stopped"), "{none}");
    }

    #[test]
    fn a_device_with_no_runner_falls_to_no_default_port() {
        let e = ios_down_port("sim-a", None, None, false).unwrap_err();
        assert!(e.contains("no runner is recorded for sim-a"), "{e}");
        assert!(ios_down_port("sim-a", None, Some(22087), false).is_err());
        assert_eq!(ios_down_port("sim-a", None, Some(22087), true), Ok(22087));
    }

    #[test]
    fn a_forward_recorded_with_no_runner_is_called_a_forward() {
        let only = Some(Recorded::ForwardOnly(22095));
        assert_eq!(ios_down_port("a-phone", only, None, false), Ok(22095));
        assert_eq!(
            ios_down_port("a-phone", only, Some(22095), false),
            Ok(22095)
        );
        let e = ios_down_port("a-phone", only, Some(22087), false).unwrap_err();
        assert!(
            e.contains(
                "a-phone has no runner recorded, only a port forward on port 22095, not 22087"
            ),
            "{e}"
        );
        assert!(!e.contains("the runner recorded for"), "{e}");
        let e = ios_cycle_port("a-phone", only, None).unwrap_err();
        assert!(
            e.contains("only a port forward on port 22095, so there is none to cycle"),
            "{e}"
        );
    }
}
