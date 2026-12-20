//! `smix run --metro-log-url -` reads the lines piped into the command,
//! from the pipe's first byte, and ends when its flows end whether the pipe
//! is still open or closed long ago.
//!
//! The pipe was opened anew every 100 ms and sought in, which a pipe
//! refuses, so no line of it was ever read and every `expect: signal`
//! reported a line never seen. The pipes here are real ones; the simulator
//! and its runner are stand-ins.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok};
use super::every_command_answers_in_json::executable;
use super::plain_runner::{Asked, runner};
use serde_json::json as value;
use std::io::Write;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const USAGE: i32 = 2;
/// A flow that waited for a line and did not see it.
const TIMED_OUT: i32 = 3;
/// A run that answers within its flow's own waits ends well before this.
const HUNG_AFTER: Duration = Duration::from_secs(60);
const OPEN: &str = "POST /session/open";

struct Stage {
    host: Host,
    port: String,
    asked: Asked,
}

fn stage(tag: &str) -> Stage {
    let host = Host::new(tag);
    // a tool that reads the input it is given, as `adb shell` does
    let swallowed = host.at("swallowed");
    host.xcrun(&format!(
        "*never-asked*) ;;\n\
         *) cat >> '{swallowed}'; case \"$*\" in\n{}\nesac;;",
        simulator(&host)
    ));
    let registered = host.run(&[
        "sim",
        "register",
        "stand-in",
        "--device",
        SIMULATOR,
        "--kind",
        "simulator",
    ]);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));
    let health = json(value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") }));
    let session = json(value!({ "sessionId": "S1", "activatedOnce": true }));
    let (port, asked) = runner(&[("/health", health), ("/session/open", session)], ok());
    Stage {
        host,
        port: port.to_string(),
        asked,
    }
}

impl Stage {
    /// A flow that passes once a line holding `word` has been read.
    fn flow(&self, word: &str) -> String {
        self.flow_within(word, 10_000)
    }

    fn flow_within(&self, word: &str, ms: u32) -> String {
        let path = self.host.at(&format!("{word}.yaml"));
        let flow = format!(
            "appId: jp.example.app\n---\n\
             - expect: {{ signal: {{ regex: \"{word} ready\", timeoutMs: {ms} }} }}\n"
        );
        std::fs::write(&path, flow).expect("write the flow");
        path
    }

    fn command(&self, flows: &[&str]) -> Command {
        self.naming_no_source(&[&["--metro-log-url", "-"], flows].concat())
    }

    fn naming_no_source(&self, args: &[&str]) -> Command {
        let mut line = vec![
            "run",
            "--platform",
            "ios",
            "--device",
            "stand-in",
            "--runner-port",
            &self.port,
        ];
        line.extend(args);
        let mut command = self.host.command(&line);
        command
            .env_remove("SMIX_RUNNER_PORT")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn piped(&self, flows: &[&str]) -> Child {
        self.command(flows)
            .stdin(Stdio::piped())
            .spawn()
            .expect("smix starts")
    }

    fn wait_for_session(&self, n: usize) {
        let began = Instant::now();
        while self.asked.methods().iter().filter(|m| *m == OPEN).count() < n {
            assert!(
                began.elapsed() < HUNG_AFTER,
                "session {n} was not opened: {:?}",
                self.asked.methods()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// What `run` answered; killed and failed here when it does not end.
fn ended(mut run: Child) -> Output {
    let began = Instant::now();
    while run.try_wait().expect("smix is waited for").is_none() {
        if began.elapsed() > HUNG_AFTER {
            let _ = run.kill();
            let out = run.wait_with_output().expect("smix is reaped");
            panic!("the run did not end: {}", text(&out));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    run.wait_with_output().expect("smix is reaped")
}

#[test]
fn a_line_written_before_the_run_began_is_read_from_a_pipe_already_closed() {
    let s = stage("piped-first-byte");
    let flow = s.flow("first");
    let mut run = s.piped(&[&flow]);
    let mut pipe = run.stdin.take().expect("the pipe");
    // the last line without its newline: the end of the pipe ends it too
    pipe.write_all(b"starting\nfirst ready").expect("write");
    drop(pipe);
    let out = ended(run);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

#[test]
fn a_run_ends_with_its_flow_while_the_pipe_stays_open() {
    let s = stage("piped-left-open");
    let flow = s.flow("open");
    let mut run = s.piped(&[&flow]);
    let mut pipe = run.stdin.take().expect("the pipe");
    pipe.write_all(b"{\"level\":\"warn\",\"message\":\"open ready\"}\n")
        .expect("write");
    let out = ended(run);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    drop(pipe);
}

/// One input feeds the flows of one command in turn: a line goes to the
/// flow that runs when it comes.
#[test]
fn the_next_flow_reads_on_where_the_one_before_it_stopped() {
    let s = stage("piped-two-flows");
    let flows = [s.flow("one"), s.flow("two")];
    let mut run = s.piped(&[&flows[0], &flows[1]]);
    let mut pipe = run.stdin.take().expect("the pipe");
    pipe.write_all(b"one ready\n").expect("write");
    s.wait_for_session(2);
    pipe.write_all(b"two ready\n").expect("write");
    let out = ended(run);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    drop(pipe);
}

/// Nothing to read: the flow answers for the line it did not see, and the
/// run ends. A closed input, an empty one, and a terminal, which is said.
#[test]
fn an_input_with_nothing_in_it_does_not_hold_the_run() {
    let s = stage("piped-nothing");
    let flow = s.flow_within("never", 300);
    let plain = s.command(&[&flow]);
    let mut closed = Command::new("/bin/sh");
    closed
        .args(["-c", "exec \"$0\" \"$@\" <&-"])
        .arg(plain.get_program())
        .args(plain.get_args())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in plain.get_envs() {
        match v {
            Some(v) => closed.env(k, v),
            None => closed.env_remove(k),
        };
    }
    let mut empty = s.command(&[&flow]);
    empty.stdin(Stdio::null());
    let (terminal, keyboard) = terminal();
    let mut typed = s.command(&[&flow]);
    typed.stdin(terminal);
    for (what, mut run, warned) in [
        ("closed", closed, false),
        ("empty", empty, false),
        ("a terminal", typed, true),
    ] {
        let out = ended(run.spawn().expect("smix starts"));
        let said = text(&out);
        assert_eq!(out.status.code(), Some(TIMED_OUT), "{what}: {said}");
        assert!(
            said.contains("signal never ready not observed"),
            "{what}: {said}"
        );
        assert_eq!(
            said.contains("standard input, which is a terminal"),
            warned,
            "{what}: {said}"
        );
    }
    drop(keyboard);
}

/// A terminal with nobody typing: the end a command reads, and the other.
fn terminal() -> (std::os::fd::OwnedFd, std::os::fd::OwnedFd) {
    use std::os::fd::FromRawFd;
    let (mut ours, mut theirs) = (0, 0);
    // SAFETY: both descriptors are written by openpty before they are owned
    unsafe {
        let made = libc::openpty(
            &raw mut ours,
            &raw mut theirs,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        assert_eq!(made, 0, "openpty: {}", std::io::Error::last_os_error());
        (
            std::os::fd::OwnedFd::from_raw_fd(theirs),
            std::os::fd::OwnedFd::from_raw_fd(ours),
        )
    }
}

/// `< metro.log` is a file, tailed from its end as `file://` is: what it
/// held before the run is not this run's.
#[test]
fn a_regular_file_given_as_input_is_tailed_from_its_end() {
    let s = stage("piped-file");
    let log = s.host.at("metro.log");
    std::fs::write(&log, "old ready\n").expect("write the log");
    let old = s.flow_within("old", 500);
    let file = || std::fs::File::open(&log).expect("the log opens");
    let run = s.command(&[&old]).stdin(file()).spawn().expect("starts");
    let out = ended(run);
    assert_eq!(out.status.code(), Some(TIMED_OUT), "{}", text(&out));

    let new = s.flow("new");
    let run = s.command(&[&new]).stdin(file()).spawn().expect("starts");
    s.wait_for_session(2);
    // the tail takes the file's end a moment after the session opens, at a
    // time nothing outside tells, so the line is written until the run ends
    let writing = std::thread::spawn({
        let log = log.clone();
        move || {
            for _ in 0..100 {
                let mut to = std::fs::File::options()
                    .append(true)
                    .open(&log)
                    .expect("the log opens");
                to.write_all(b"new ready\n").expect("write");
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    });
    let out = ended(run);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    writing.join().expect("the writer ends");
}

/// A command that reads no input leaves its caller's alone: a script's
/// `while read` loop around it keeps its other lines.
#[test]
fn a_device_command_leaves_the_caller_s_input_alone() {
    let host = Host::new("input-left-alone");
    let swallowed = host.at("swallowed");
    host.adb(&format!(
        "*dumpsys*power*) cat >> '{swallowed}'; echo '  mWakefulness=Awake'; exit 0;;\n\
         *KEYCODE_WAKEUP*|*logcat*) cat >> '{swallowed}'; exit 0;;\n{}",
        super::a_device_change_is_read_back::listed()
    ));
    let device = super::every_command_answers_in_json::EMULATOR;
    for verb in ["wake", "log"] {
        let out = with_input(host.command(&["sim", verb, "--device", device]));
        assert_eq!(out.status.code(), Some(0), "{verb}: {}", text(&out));
        assert_eq!(left_alone(&swallowed), "", "{verb}: adb read the input");
    }
}

/// `command` with a line on its input that is not its own.
fn with_input(mut command: Command) -> Output {
    let mut run = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("smix starts");
    let mut pipe = run.stdin.take().expect("the pipe");
    pipe.write_all(b"the next device\n").expect("write");
    drop(pipe);
    ended(run)
}

/// What the stand-in read of its input; it is gone for the next command,
/// so that its being there says the stand-in was asked.
fn left_alone(swallowed: &str) -> String {
    let read = std::fs::read_to_string(swallowed).expect("the stand-in was asked");
    std::fs::remove_file(swallowed).expect("the file is this test's");
    read
}

/// The same of simctl, which one command starts in several ways.
#[test]
fn a_simulator_command_leaves_the_caller_s_input_alone() {
    let s = stage("input-left-alone-ios");
    let lines = [
        &["sim", "boot", "--device", SIMULATOR][..],
        &["sim", "openurl", "--device", SIMULATOR, "x://y"],
        // a port of this test: without one it asks the default port's runner
        &[
            "sim",
            "orientation",
            "--device",
            SIMULATOR,
            "--runner-port",
            &s.port,
            "portrait",
        ],
    ];
    for line in lines {
        let out = with_input(s.host.command(line));
        eprintln!("{line:?}: {}", text(&out));
        assert_eq!(left_alone(&s.host.at("swallowed")), "", "{line:?}");
    }
}

/// A file's old lines would be this run's once they came out of a pipe.
#[test]
fn a_regular_file_is_refused_for_a_run_on_another_machine() {
    let s = stage("file-over-host");
    let flow = s.flow("app ready");
    let log = s.host.at("metro.log");
    std::fs::write(&log, "app ready\n").expect("write");
    let out = s
        .host
        .command(&["--host", "far-host", "run", "--metro-log-url", "-", &flow])
        .stdin(std::fs::File::open(&log).expect("open"))
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    assert!(said.contains("standard input is a regular file"), "{said}");
}

/// With `--host` the caller's input goes to the command over there, so the
/// pipe is read by the run on that machine.
#[test]
fn a_pipe_is_read_by_the_run_on_another_machine() {
    over_there("piped-over-host", |s, flow| s.command(&[flow]));
}

/// The configuration file stays here, so what it names goes with the run.
#[test]
fn the_source_of_the_configuration_file_goes_with_a_run_on_another_machine() {
    over_there("file-over-there", |s, flow| {
        let smix = s.host.dir.path().join(".smix");
        std::fs::create_dir_all(&smix).expect("the temp dir is writable");
        let config = "metroLog: { url: '-' }\n";
        std::fs::write(smix.join("config.yaml"), config).expect("write");
        s.naming_no_source(&[flow])
    });
}

fn over_there(tag: &str, line: impl Fn(&Stage, &str) -> Command) {
    let s = stage(tag);
    let flow = s.flow("far");
    let bin = s.host.dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("the temp dir is writable");
    let home = s.host.dir.path().join("far-home");
    // a project of its own, whose file is not this run's
    let theirs = home.join(".smix");
    std::fs::create_dir_all(&theirs).expect("the temp dir is writable");
    std::fs::write(theirs.join("config.yaml"), "metroLog: { uri: theirs }\n").expect("write");
    // what is asked of the other machine, done by a shell of this one in a
    // home of its own
    executable(
        &bin.join("ssh"),
        &format!(
            "#!/bin/sh\n\
             while case \"$1\" in -o) shift;; -*) ;; *) false;; esac; do shift; done\n\
             shift\nHOME='{}'; export HOME; cd\nexec /bin/sh -c \"$*\"\n",
            home.display()
        ),
    );
    let near = line(&s, &flow);
    let args: Vec<&std::ffi::OsStr> = near.get_args().collect();
    let mut far = s.host.command(&["--host", "far-host"]);
    let mut run = far
        .args(&args)
        .env("SMIX_HOST_SMIX", near.get_program())
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("BENCH_LOCK_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("smix starts");
    let mut pipe = run.stdin.take().expect("the pipe");
    pipe.write_all(b"far ready\n").expect("write");
    let out = ended(run);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    drop(pipe);
}

/// A run that names no source reads the one `.smix/config.yaml` names, and
/// `expectLogClean` lets the lines of its allowlist pass.
#[test]
fn the_source_of_the_configuration_file_is_read() {
    let allowed = "metroLog: { url: '-', allowlist: ['known noise'] }\n";
    let strict = "metroLog: { url: '-' }\n";
    for (tag, config, code) in [
        ("file-allowed", allowed, 0),
        ("file-strict", strict, TIMED_OUT),
    ] {
        let s = stage(tag);
        let smix = s.host.dir.path().join(".smix");
        std::fs::create_dir_all(&smix).expect("the temp dir is writable");
        std::fs::write(smix.join("config.yaml"), config).expect("write");
        let flow = s.flow("app");
        let mut run = s
            .naming_no_source(&["--expect-log-clean", &flow])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("smix starts");
        let mut pipe = run.stdin.take().expect("the pipe");
        pipe.write_all(b"{\"level\":\"warn\",\"message\":\"known noise\"}\napp ready\n")
            .expect("write");
        drop(pipe);
        let out = ended(run);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(code), "{tag}: {said}");
        assert_eq!(
            said.contains("expect.logClean failed: 1"),
            code != 0,
            "{said}"
        );
    }
}

/// Several runs cannot each read one input, and a file of this machine is
/// not on another: refused before anything runs, not left out unsaid.
#[test]
fn a_run_on_several_devices_refuses_a_source_it_cannot_hand_on() {
    let s = stage("piped-fan-out");
    let flow = s.flow("any");
    let roster = s.host.at("nodes.yaml");
    let nodes = ["run", "--nodes", &roster, &flow];
    let parallel = [
        "run",
        "--device",
        "one",
        "--also-device",
        "two",
        "--parallel",
        "2",
        &flow,
    ];
    for (line, url, named) in [
        (&nodes[..], "-", "smix run --nodes --metro-log-url -"),
        (&nodes[..], "stdin://", "smix run --nodes --metro-log-url -"),
        (
            &nodes[..],
            "file:///tmp/metro.log",
            "smix run --nodes --metro-log-url file://",
        ),
        (&parallel[..], "-", "smix run --parallel --metro-log-url -"),
    ] {
        let out = s.host.run(&[line, &["--metro-log-url", url][..]].concat());
        let said = text(&out);
        assert_eq!(out.status.code(), Some(USAGE), "{url}: {said}");
        assert!(said.contains(named), "{url}: {said}");
    }
}
