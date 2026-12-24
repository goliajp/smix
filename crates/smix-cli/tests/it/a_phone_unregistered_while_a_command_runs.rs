//! A phone whose registration is removed while a command is under way is
//! reached by that command no more: it ends with the refusal, sends the
//! phone nothing else, and says what is left there.
//!
//! The phones are made up, in a registry of the test's own. adb and xcrun
//! are stand-ins that write down what they were asked, and the runner is a
//! listener that does too.
#![cfg(unix)]

use super::a_device_change_is_read_back::{APP, Host};
use super::a_phone_whose_registry_tore_between_two_flows::tear;
use super::a_scope_is_taken_in_turn::text;
use super::an_opt_in_taken_back_between_two_flows::recorded;
use super::host_state_is_read_back::a_process_that_has_ended;
use super::plain_runner::{Answer, Asked, runner_that};
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource};
use smix_simctl::registry::SimRegistry;
use std::path::Path;
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};

pub(super) const ANDROID: &str = "FAKEPHONE02";
pub(super) const IPHONE: &str = "00000000-0000000000C12BFE";
pub(super) const OWNER: &str = "is for the phone's owner to decide: ask them first";

pub(super) fn host(tag: &str, phone: &str, kind: &str, adb: &str) -> Host {
    let listed =
        format!("devices*) echo 'List of devices attached'; echo '{ANDROID}\tdevice'; exit 0;;");
    let host = Host::with_adb(tag, &format!("{listed}\n{adb}"));
    host.xcrun("simctl\\ list\\ devices*) echo '{\"devices\":{}}'; exit 0;;");
    let out = host.run(&[
        "sim", "register", "made-up", "--device", phone, "--kind", kind,
    ]);
    assert!(out.status.success(), "{}", text(&out));
    host
}

pub(super) fn unregister(machine: &Path) {
    SimRegistry::unregister(&machine.join("devices"), "made-up").expect("it was registered");
}

/// A runner whose first `/tree`, or first key, finds the phone unregistered,
/// and is answered `held` later.
fn a_runner_that_loses_it(host: &Host, held: Duration) -> (u16, Asked) {
    let machine = host.machine.to_path_buf();
    runner_that(move |path, _, earlier| match path {
        "/tree" if earlier == 0 => {
            unregister(&machine);
            Answer::new("404 Not Found", "").held_for(held)
        }
        "/press-key" => {
            unregister(&machine);
            Answer::new("200 OK", r#"{"ok":true}"#)
        }
        "/session/open" => Answer::new("200 OK", r#"{"sessionId":"S1","activatedOnce":true}"#),
        "/health" => Answer::new("200 OK", r#"{"ok":true}"#),
        _ => Answer::new("404 Not Found", ""),
    })
}

/// Two flows of `steps` with a retry each, on a phone unregistered at the
/// first look at its screen.
fn two_flows(host: &Host, phone: &str, steps: &str, held: Duration) -> (Output, Vec<String>) {
    let flows = ["first", "second"].map(|name| {
        let path = host.at(&format!("{name}.yaml"));
        std::fs::write(&path, format!("appId: {APP}\n---\n{steps}\n")).expect("a flow file");
        path
    });
    let (port, asked) = a_runner_that_loses_it(host, held);
    let port = port.to_string();
    let [first, second] = &flows;
    let out = host
        .command(&[
            "run",
            first,
            second,
            "--device",
            phone,
            "--runner-port",
            &port,
            "--retry",
            "3",
            "--no-launch",
            "--json",
        ])
        .output()
        .expect("smix runs");
    let targets = asked.targets();
    let lost = targets
        .iter()
        .position(|t| t.starts_with("GET /tree") || t.starts_with("POST /press-key"));
    let lost = lost.unwrap_or_else(|| panic!("no look at the screen: {targets:?}\n{}", text(&out)));
    // the probe is asked for its tree beside the runner's, not after it
    let after = &targets[lost + 1..];
    let beside = after
        .first()
        .is_some_and(|t| t.starts_with("GET /probe/tree"));
    (out, after[usize::from(beside)..].to_vec())
}

fn ended_by_the_refusal(host: &Host, phone: &str, out: &Output, after: &[String]) {
    assert_eq!(after, Vec::<String>::new(), "{}", text(out));
    assert_eq!(out.status.code(), Some(3), "{}", text(out));
    let said: Vec<serde_json::Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}: {}", text(out)));
    assert_eq!(said.len(), 2, "{}", text(out));
    let first = said[0].to_string();
    assert_eq!(said[0]["ok"], false, "{first}");
    assert!(first.contains(OWNER), "{first}");
    assert!(
        first.contains("Left there as it was: its runner on port"),
        "{first}"
    );
    assert!(
        first.contains(&format!("smix runner down --device {phone}")),
        "{first}"
    );
    assert!(first.contains(r#""cause":"flow""#), "{first}");
    assert_eq!(said[1]["runOutcome"], "notRun", "{}", said[1]);
    assert!(!text(out).contains("retry #"), "{}", text(out));
    let class = ("first".to_string(), "NOT_REGISTERED".to_string());
    assert_eq!(recorded(host), [class]);
}

#[test]
fn a_flow_ends_at_the_refusal_and_the_next_is_not_started() {
    let mut walked = 0;
    for (tag, phone, kind) in [
        ("unregistered-run-ios", IPHONE, "physical-ios"),
        ("unregistered-run-android", ANDROID, "physical-android"),
    ] {
        let host = host(tag, phone, kind, "");
        let (out, after) = two_flows(&host, phone, "- assertVisible: A", Duration::ZERO);
        ended_by_the_refusal(&host, phone, &out, &after);
        walked += 1;
    }
    assert_eq!(walked, 2);
}

// red when an optional step swallows the refusal
#[test]
fn an_optional_step_does_not_carry_the_flow_past_it() {
    let host = host("unregistered-optional", IPHONE, "physical-ios", "");
    let steps = "- assertVisible:\n    text: A\n    optional: true\n- pressKey: Home";
    let (out, after) = two_flows(&host, IPHONE, steps, Duration::ZERO);
    ended_by_the_refusal(&host, IPHONE, &out, &after);
}

// red when only the requests to the runner ask: adb is asked by the next step
#[test]
fn a_step_that_asks_adb_is_not_begun() {
    let host = host("unregistered-adb-step", ANDROID, "physical-android", "");
    let steps = "- pressKey: Home\n- stopApp";
    let (out, after) = two_flows(&host, ANDROID, steps, Duration::ZERO);
    ended_by_the_refusal(&host, ANDROID, &out, &after);
    let stopped: Vec<String> = host.asked();
    let stopped: Vec<&String> = stopped
        .iter()
        .filter(|c| c.contains("force-stop"))
        .collect();
    assert_eq!(stopped, Vec::<&String>::new());
}

// red when only the steps ask: this one waits for an answer far longer
#[test]
fn a_step_that_waits_for_the_runner_is_ended_too() {
    let host = host("unregistered-waiting", IPHONE, "physical-ios", "");
    let began = Instant::now();
    let steps = "- assertVisible: A";
    let (out, after) = two_flows(&host, IPHONE, steps, Duration::from_secs(25));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    ended_by_the_refusal(&host, IPHONE, &out, &after);
}

#[test]
fn a_flow_on_an_iphone_nobody_registered_is_not_begun() {
    let host = host("never-registered-run", ANDROID, "physical-android", "");
    let flow = host.at("flow.yaml");
    std::fs::write(&flow, format!("appId: {APP}\n---\n- tapOn: A\n")).expect("a flow file");
    let (port, asked) = runner_that(|_, _, _| Answer::new("404 Not Found", ""));
    let port = port.to_string();
    let out = host.run(&["run", &flow, "--device", IPHONE, "--runner-port", &port]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("sim register"), "{}", text(&out));
    assert_eq!(asked.targets(), Vec::<String>::new());
}

/// A command under way, ended with its test.
pub(super) struct Running {
    child: Child,
    said: std::path::PathBuf,
}

impl Running {
    pub(super) fn start(host: &Host, args: &[&str]) -> Self {
        let said = host.dir.path().join("said.log");
        let out = std::fs::File::create(&said).expect("its log");
        let child = host
            .command(args)
            .stdin(Stdio::null())
            .stdout(out.try_clone().expect("the same log"))
            .stderr(out)
            .spawn()
            .expect("smix runs");
        Self { child, said }
    }

    fn words(&self) -> String {
        std::fs::read_to_string(&self.said).unwrap_or_default()
    }

    pub(super) fn until(&mut self, what: &str, mut there: impl FnMut(&mut Self) -> bool) {
        let began = Instant::now();
        while !there(self) {
            let waited = began.elapsed();
            assert!(waited < Duration::from_secs(60), "{what}: {}", self.words());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Its exit code and what it said, once it ended.
    pub(super) fn ended(&mut self) -> (Option<i32>, String) {
        let mut code = None;
        self.until("still runs", |s| {
            let status = s.child.try_wait().expect("the child is this test's");
            code = status.and_then(|s| s.code());
            status.is_some()
        });
        (code, self.words())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_followed_log_ends_and_so_does_its_adb() {
    let host = host(
        "unregistered-log",
        ANDROID,
        "physical-android",
        "*logcat*) echo \"I/one: pid $$\"; exec sleep 50;;",
    );
    let mut log = Running::start(
        &host,
        &[
            "sim",
            "log",
            "--device",
            "made-up",
            "--follow",
            "--timeout-ms",
            "45000",
        ],
    );
    log.until("no line", |s| s.words().contains("I/one: pid"));
    let words = log.words();
    let pid = words.split("pid ").nth(1).and_then(|w| w.lines().next());
    let pid: u32 = pid.expect("a pid").trim().parse().expect("a number");
    let calls = host.asked().len();
    let began = Instant::now();
    unregister(&host.machine);
    let (code, said) = log.ended();
    assert!(began.elapsed() < Duration::from_secs(20), "{said}");
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(OWNER), "{said}");
    assert_eq!(host.asked().len(), calls, "{:?}", host.asked());
    let there = smix_lease::holder::identify_checked(pid).expect("the table answers");
    assert!(
        there.is_none_or(|p| !p.cmd.contains("sleep 50")),
        "adb still runs"
    );
}

#[test]
fn a_supervisor_neither_probes_nor_restarts() {
    let host = host("unregistered-supervise", IPHONE, "physical-ios", "");
    let (port, asked) = runner_that(|_, _, _| Answer::new("503 X", r#"{"ok":false}"#));
    let runner_log = host.dir.path().join("runner.log");
    std::fs::write(&runner_log, "the runner came up\n").expect("the runner's log");
    let row = Resource::Runner {
        port,
        proc: a_process_that_has_ended(),
        bundle: Some("dev.fixture".into()),
        log: Some(runner_log.display().to_string()),
    };
    add_resource(&LeaseDir::at(host.machine.join("leases")), IPHONE, row).expect("recorded");
    let port = port.to_string();
    let mut walked = 0;
    for by in [
        &["--device", IPHONE, "--runner-port", &port][..],
        &["--runner-port", &port],
    ] {
        if walked > 0 {
            SimRegistry::register(
                &host.machine.join("devices"),
                "made-up",
                serde_json::from_value(
                    serde_json::json!({"deviceName": "x", "kind": "physicalIos",
                    "udid": IPHONE, "runtime": "", "deviceType": ""}),
                )
                .expect("a registry row"),
            )
            .expect("registered again");
        }
        let mut supervisor = Running::start(&host, &[&["runner", "supervise"][..], by].concat());
        supervisor.until("not attached", |s| s.words().contains("attached"));
        // the second time the registry does not read any more
        if walked == 0 {
            unregister(&host.machine);
        } else {
            tear(&host.machine.join("devices"));
        }
        let before = asked.targets().len();
        std::fs::write(&runner_log, "** TEST INTERRUPTED **\n".repeat(3)).expect("the marker");
        let (code, said) = supervisor.ended();
        assert_eq!(code, Some(1), "{said}");
        let why = [OWNER, "could not be read"][walked];
        assert!(said.contains(why), "{said}");
        assert!(
            said.contains(&format!("its runner on port {port}")),
            "{said}"
        );
        assert!(!said.contains("RunnerCycled"), "{said}");
        assert_eq!(asked.targets().len(), before, "{said}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}
