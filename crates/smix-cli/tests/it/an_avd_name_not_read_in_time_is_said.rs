//! A running emulator whose console does not answer `emu avd name` within
//! the bound: `sim register` refuses it and says the emulator itself may
//! be fine, what adb read of it then, and that the same command may be run
//! again; `sim boot` of it boots and says the AVD was not read, in its
//! result and on stderr.
//!
//! Before the bound, `sim register` waited up to five minutes on such a
//! console, and `sim boot` dropped the name without a word.

use super::a_boot_is_said_last::boots_then;
use super::a_device_change_is_read_back::{Host, result};
use super::a_scope_is_taken_in_turn::text;
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::side_by_side::side_by_side;
use smix_adb::AVD_NAME_BOUND;
use std::process::Output;
use std::time::{Duration, Instant};

/// What a command may take beyond the bound: starting smix, the other
/// stand-in calls.
const MARGIN: Duration = Duration::from_secs(10);

/// What the stand-in answers to `get-state`: a word adb uses, and not the
/// one a running emulator usually gives, so the sentence shows it was read.
const STATE: &str = "offline";

/// A running emulator, listed by adb, whose console refuses a direct
/// connection and whose `adb emu avd name` never returns.
struct Silent {
    host: Host,
    serial: String,
    _console: NobodyListens,
}

impl Silent {
    /// With `boots`, the emulator also answers as booted from kernel `id-a`.
    fn new(tag: &str, boots: bool) -> Self {
        let host = Host::new(tag);
        let more = if boots {
            boots_then(&host.at("gone"), ":")
        } else {
            String::new()
        };
        let console = nobody_listens();
        let serial = format!("emulator-{}", console.port());
        host.adb(&format!(
            "*'-s {serial} emu avd name'*) echo $$ >> '{pids}'; exec sleep 60;;\n\
             *'-s {serial} get-state'*) echo {STATE}; exit 0;;\n\
             devices*) echo 'List of devices attached'; echo '{serial}\tdevice'; exit 0;;\n\
             {more}",
            pids = host.at("stalled.pids"),
        ));
        Self {
            host,
            serial,
            _console: console,
        }
    }

    /// The command, which must end past the bound and within the margin,
    /// having asked the console once and left no adb call behind.
    fn run(&self, args: &[&str]) -> Output {
        let began = Instant::now();
        let out = self.host.run(args);
        let took = began.elapsed();
        assert!(
            took >= AVD_NAME_BOUND && took < AVD_NAME_BOUND + MARGIN,
            "`smix {}` took {took:?}, not within {AVD_NAME_BOUND:?} and the {MARGIN:?} margin\n{}",
            args.join(" "),
            text(&out)
        );
        let pids = std::fs::read_to_string(self.host.at("stalled.pids")).unwrap_or_default();
        let asked: Vec<&str> = pids.lines().collect();
        assert_eq!(asked.len(), 1, "`emu avd name` asked {asked:?}");
        let alive = std::process::Command::new("kill")
            .args(["-0", asked[0]])
            .stderr(std::process::Stdio::null())
            .status()
            .expect("kill runs")
            .success();
        assert!(
            !alive,
            "the stalled adb call of pid {} was left running",
            asked[0]
        );
        std::fs::remove_file(self.host.at("stalled.pids")).expect("it was written");
        out
    }

    /// The reason the client gives for the read that ran out.
    fn timed_out(&self) -> String {
        smix_adb::AdbError::TimedOut {
            subcommand: "emu avd name".into(),
            serial: Some(self.serial.clone()),
            after: AVD_NAME_BOUND,
        }
        .to_string()
    }
}

// red when the refusal leaves out what get-state read, the bound, that the
// emulator may be fine, or that the command can be run again
#[test]
fn sim_register_refused_at_the_bound_says_the_emulator_may_be_fine() {
    let silent = Silent::new("register-silent", false);
    let serial = &silent.serial;
    let out = silent.run(&[
        "sim", "register", "silent", "--device", serial, "--kind", "emulator",
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = format!(
        "the console of {serial} did not answer `emu avd name` within {} s, so which AVD it \
         runs is not known and it is not registered. The emulator itself may be fine: \
         `adb -s {serial} get-state` read \"{STATE}\" at that moment. Running the same \
         `smix sim register` again may succeed once its console answers",
        AVD_NAME_BOUND.as_secs()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.matches(&said).count(), 1, "{}", text(&out));
    let asked = silent.host.asked();
    let state_reads = asked.iter().filter(|a| a.contains(" get-state")).count();
    assert_eq!(state_reads, 1, "{asked:?}");
}

// red when `sim boot` drops the name without saying so, in the result or
// on stderr
#[test]
fn sim_boot_of_an_emulator_whose_name_is_not_read_says_so() {
    // a host of its own each: the first boot's ledger row would have the
    // departure check ask the console once more
    side_by_side(&[booted_in_json as fn(), booted_in_text], |boot| boot());
}

fn warned(silent: &Silent) -> String {
    format!(
        "warning: which AVD {0} runs was not read ({1}), so the device ledger records this \
         boot without the AVD's name and cannot tell it from another AVD started later on \
         {0}'s port",
        silent.serial,
        silent.timed_out()
    )
}

fn booted_in_json() {
    let silent = Silent::new("boot-silent", true);
    let serial = silent.serial.clone();
    let out = silent.run(&["sim", "boot", "--device", &serial, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = result(&out, "smix sim boot --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "bootId": "id-a", "avdUnread": silent.timed_out() }),
        "{said}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stderr.matches(&warned(&silent)).count(),
        1,
        "{}",
        text(&out)
    );
}

fn booted_in_text() {
    let silent = Silent::new("boot-silent-text", true);
    let serial = silent.serial.clone();
    let out = silent.run(&["sim", "boot", "--device", &serial]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.lines().last(),
        Some(format!("booted: {serial}").as_str())
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stderr.matches(&warned(&silent)).count(),
        1,
        "{}",
        text(&out)
    );
}

// red when a stated bound differs from the constant (e.g. either `5 s` of
// the CHANGELOG line made `6 s`, or the one of either guide line)
#[test]
fn the_bound_the_docs_state_for_register_and_boot_is_the_one_in_the_code() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let marks = [
        (
            "CHANGELOG.md",
            "`sim register` and `sim boot` of a running emulator whose console",
            2,
        ),
        (
            "docs/ai-guide/05-cli.md",
            "one whose console does not name its AVD within",
            1,
        ),
        (
            "llms-full.txt",
            "one whose console does not name its AVD within",
            1,
        ),
    ];
    // the leading space keeps `15 s` from counting as `5 s`
    let said = format!(" {} s", AVD_NAME_BOUND.as_secs());
    for (file, mark, times) in marks {
        let all = std::fs::read_to_string(root.join(file)).expect("the file is in the checkout");
        let lines: Vec<&str> = all.lines().filter(|l| l.contains(mark)).collect();
        assert_eq!(lines.len(), 1, "{file}: lines with {mark:?}: {lines:?}");
        assert_eq!(
            lines[0].matches(&said).count(),
            times,
            "{file}: {said:?} in {}",
            lines[0]
        );
    }
}
