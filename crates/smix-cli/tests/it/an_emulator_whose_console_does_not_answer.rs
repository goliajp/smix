//! An emulator whose console does not answer `emu avd name`: every command
//! that reads emulator names ends within the name read's bound, says which
//! emulator's name could not be read and why, and still answers about the
//! others.
//!
//! On a machine with one such emulator, `adb -s <serial> emu avd name` never
//! returned, and `sim shutdown`, `sim list`, `sim resolve` and `lease status`
//! each waited on it for tens of minutes.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::side_by_side::side_by_side;
use smix_adb::AVD_NAME_BOUND;
use smix_adb::listing::SHELL_READ_BOUND;
use std::process::Output;
use std::time::{Duration, Instant};

/// What a command may take beyond the bound: starting smix, the other
/// stand-in calls.
const MARGIN: Duration = Duration::from_secs(10);

/// How long the stand-in waits when asked the stalled emulator's name:
/// far past the bound and the margin, so a read without a bound shows.
const STALL_SECS: u64 = 60;

/// Two running emulators, both registered: `stalled`'s console never
/// answers, `answering`'s names its AVD. Both consoles refuse a direct
/// connection, so each name is asked of the stand-in `adb`.
struct Two {
    host: Host,
    stalled: String,
    answering: String,
    stalled_alias: String,
    answering_alias: String,
    stalled_avd: String,
    _consoles: [NobodyListens; 2],
}

impl Two {
    fn new(tag: &str) -> Self {
        Self::with(tag, "")
    }

    /// With `first`, stand-in arms tried before the usual ones.
    fn with(tag: &str, first: &str) -> Self {
        let host = Host::new(tag);
        let consoles = [nobody_listens(), nobody_listens()];
        let stalled = format!("emulator-{}", consoles[0].port());
        let answering = format!("emulator-{}", consoles[1].port());
        let run = std::process::id();
        let stalled_avd = format!("stalled-{tag}-{run}-avd");
        let answering_avd = format!("answering-{tag}-{run}-avd");
        let avds = host.dir.path().join("avd");
        std::fs::create_dir_all(&avds).expect("the temp dir is writable");
        for avd in [&stalled_avd, &answering_avd] {
            std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
        }
        // registered while adb lists neither, so registering asks no name
        host.adb("devices*) echo 'List of devices attached'; exit 0;;");
        let stalled_alias = format!("stalled-{tag}");
        let answering_alias = format!("answering-{tag}");
        for (alias, serial, avd) in [
            (&stalled_alias, &stalled, &stalled_avd),
            (&answering_alias, &answering, &answering_avd),
        ] {
            let out = host.run(&[
                "sim", "register", alias, "--device", serial, "--kind", "emulator", "--avd", avd,
            ]);
            assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        }
        host.xcrun("simctl\\ list\\ devices*) echo '{\"devices\":{}}'; exit 0;;");
        host.adb(&format!(
            "{first}\n\
             devices*) echo 'List of devices attached'; \
             echo '{stalled}\tdevice'; echo '{answering}\tdevice'; exit 0;;\n\
             *'-s {stalled} emu avd name'*) echo $$ >> '{pids}'; exec sleep {STALL_SECS};;\n\
             *'-s {answering} emu avd name'*) echo {answering_avd}; echo OK; exit 0;;",
            pids = host.at("stalled.pids"),
        ));
        Self {
            host,
            stalled,
            answering,
            stalled_alias,
            answering_alias,
            stalled_avd,
            _consoles: consoles,
        }
    }

    /// The command, which must end within the bound and the margin, and
    /// must leave no stand-in asking the stalled console behind.
    fn run(&self, args: &[&str]) -> Output {
        self.run_within(args, AVD_NAME_BOUND)
    }

    /// [`Self::run`] for a command whose bounded reads add up to `bounds`.
    fn run_within(&self, args: &[&str], bounds: Duration) -> Output {
        let began = Instant::now();
        let out = self.host.run(args);
        let took = began.elapsed();
        assert!(
            took < bounds + MARGIN,
            "`smix {}` took {took:?}, past the {bounds:?} of its bounds and the \
             {MARGIN:?} margin\n{}",
            args.join(" "),
            text(&out)
        );
        let pids = std::fs::read_to_string(self.host.at("stalled.pids")).unwrap_or_default();
        let asked: Vec<&str> = pids.lines().collect();
        assert!(
            !asked.is_empty(),
            "`smix {}` never asked the stalled console its name",
            args.join(" ")
        );
        for pid in asked {
            let alive = std::process::Command::new("kill")
                .args(["-0", pid])
                .stderr(std::process::Stdio::null())
                .status()
                .expect("kill runs")
                .success();
            assert!(!alive, "the stalled adb call of pid {pid} was left running");
        }
        out
    }

    fn reason(&self) -> String {
        format!(
            "the console of {} did not answer `emu avd name` within {}s",
            self.stalled,
            AVD_NAME_BOUND.as_secs()
        )
    }

    /// A ledger for the stalled emulator, so the departure check before
    /// every `sim` and `lease` verb reads its name.
    fn ledger(&self) {
        let leases = smix_lease::store::LeaseDir::at(self.host.machine.join("leases"));
        smix_lease::store::record_boot(&leases, &self.stalled, true)
            .expect("the ledger is writable");
    }
}

#[test]
fn sim_list_lists_the_stalled_emulator_as_unread_and_the_other_as_usual() {
    side_by_side(&[listed_in_json as fn(), listed_in_text], |look| look());
}

fn listed_in_json() {
    let two = Two::new("console-list");
    two.ledger();
    let out = two.run(&["sim", "list", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim list --json");
    let devices = said["devices"].as_array().expect("devices is an array");
    assert_eq!(devices.len(), 2, "{said}");
    let row = |id: &str| {
        devices
            .iter()
            .find(|d| d["id"] == id)
            .unwrap_or_else(|| panic!("no row for {id}: {said}"))
    };
    assert_eq!(
        row(&two.stalled)["avdUnread"],
        two.reason().as_str(),
        "{said}"
    );
    assert_eq!(row(&two.stalled)["kind"], "emulator", "{said}");
    assert!(row(&two.answering).get("avdUnread").is_none(), "{said}");
    assert_eq!(row(&two.answering)["kind"], "emulator", "{said}");
    let warned = format!(
        "warning: whether {} is still the AVD its ledger names could not be checked: {}",
        two.stalled,
        two.reason()
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&warned),
        "{}",
        text(&out)
    );
}

fn listed_in_text() {
    let two = Two::new("console-list-text");
    two.ledger();
    let out = two.run(&["sim", "list"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let rows: Vec<&str> = stdout
        .lines()
        .skip(1)
        .take_while(|l| !l.is_empty())
        .collect();
    assert_eq!(rows.len(), 2, "{stdout}");
    let row = |serial: &str, tail: &str| {
        format!("{serial:<40} {serial:<28} {:<10} Android{tail}", "device")
    };
    let unread = format!(" (AVD name unread: {})", two.reason());
    assert!(
        rows.contains(&row(&two.stalled, &unread).as_str()),
        "{stdout}"
    );
    assert!(rows.contains(&row(&two.answering, "").as_str()), "{stdout}");
}

#[test]
fn sim_resolve_names_the_serial_whose_name_could_not_be_read() {
    let resolved = [the_answering_one_resolves as fn(), the_stalled_one_is_named];
    side_by_side(&resolved, |look| look());
}

fn the_answering_one_resolves() {
    let two = Two::new("console-resolve");
    let out = two.run(&["sim", "resolve", "--device", &two.answering_alias, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        object(&out, "sim resolve --json")["id"],
        two.answering.as_str()
    );
}

fn the_stalled_one_is_named() {
    let two = Two::new("console-resolve-stalled");
    let out = two.run(&["sim", "resolve", "--device", &two.stalled_alias]);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    let said = format!(
        "{alias} names the AVD `{avd}`, and no emulator answers to that name. \
         adb lists {serial} as `device`, and {serial} did not say which AVD it runs ({why}), \
         so whether it is `{avd}` is not known.",
        alias = two.stalled_alias,
        avd = two.stalled_avd,
        serial = two.stalled,
        why = two.reason(),
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&said),
        "{}",
        text(&out)
    );
}

#[test]
fn sim_shutdown_of_the_stalled_avd_says_its_name_could_not_be_read() {
    let two = Two::new("console-shutdown");
    two.ledger();
    let out = two.run(&["sim", "shutdown", "--device", &two.stalled_alias]);
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    let said = format!(
        "adb lists {serial} as `device`, and {serial} did not say which AVD it runs ({why})",
        serial = two.stalled,
        why = two.reason(),
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&said),
        "{}",
        text(&out)
    );
}

#[test]
fn lease_status_ends_and_says_the_stalled_emulator_could_not_be_checked() {
    let two = Two::new("console-lease");
    let declared = two
        .host
        .run(&["lease", "scope", "insight", "--device", &two.answering]);
    assert_eq!(declared.status.code(), Some(0), "{}", text(&declared));
    two.ledger();
    let out = two.run(&["lease", "status", "--scope", "insight", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    object(&out, "lease status --scope insight --json");
    let warned = format!(
        "warning: whether {} is still the AVD its ledger names could not be checked: {}",
        two.stalled,
        two.reason()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.matches(&warned).count(), 1, "{}", text(&out));
}

/// Stand-in arms under which every shell read a listing makes stalls.
fn shell_stalls() -> String {
    format!(
        "*' shell getprop ro.build.version.release'*|*' shell getprop ro.build.characteristics'*) echo $$ >> \"$(dirname \"$0\")/../../stalled.pids\"; exec sleep {STALL_SECS};;"
    )
}

// red when doctor reads each device's release again (through `android_devices`)
#[test]
fn doctor_asks_no_device_its_release() {
    let two = Two::with("shell-doctor", &shell_stalls());
    let runner = super::nobody_listens::nobody_listens();
    let out = two.host.run(&["doctor", "--runner-port", &runner]);
    let asked = two.host.asked();
    assert!(
        asked.iter().any(|a| a.starts_with("devices")),
        "doctor never listed adb's devices: {asked:?}\n{}",
        text(&out)
    );
    assert!(
        !asked.iter().any(|a| a.contains("shell getprop")),
        "doctor asked a device's shell: {asked:?}"
    );
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("that field is left out of its row"),
        "{}",
        text(&out)
    );
}

#[test]
fn sim_list_lists_a_device_whose_shell_does_not_answer_and_says_so() {
    let two = Two::with("shell-list", &shell_stalls());
    let reads = AVD_NAME_BOUND + 4 * SHELL_READ_BOUND;
    let out = two.run_within(&["sim", "list", "--json"], reads);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "sim list --json");
    let devices = said["devices"].as_array().expect("devices is an array");
    assert_eq!(devices.len(), 2, "{said}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    for serial in [&two.stalled, &two.answering] {
        for question in [
            "getprop ro.build.version.release",
            "getprop ro.build.characteristics; echo @; wm size; echo @; wm density",
        ] {
            let warned = format!(
                "warning: {serial} did not answer `{question}` within {}s; that field is left out of its row",
                SHELL_READ_BOUND.as_secs()
            );
            assert_eq!(stderr.matches(&warned).count(), 1, "{}", text(&out));
        }
    }
    assert!(
        devices.iter().all(|d| d.get("formFactor").is_none()),
        "{said}"
    );
}
