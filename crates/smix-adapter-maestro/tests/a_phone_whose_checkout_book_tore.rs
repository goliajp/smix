//! An iPhone registered only in a checkout's book is not taken for a
//! simulator once that book can no longer be read: a book that does not open
//! is passed over, so the iPhone reads as registered nowhere, and on iOS only
//! simctl's list makes a device a simulator. A flow that would clear its app
//! asks for the opt-in, which nobody gave, and nothing reaches the iPhone.
//!
//! Its own test binary with one test: it sets `SMIX_MACHINE_DIR`, `PATH` and
//! the working directory, which other tests in a shared binary would read.

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;

use plain_runner::{Answer, runner};
use smix_adapter_maestro::{FlowArgs, FlowPlatform, OutputFormat, StoppedAt, run_flow_outcome};
use std::path::{Path, PathBuf};

const IPHONE: &str = "00000000-0000000000C12BFC";

fn args(flow: PathBuf, port: u16) -> FlowArgs {
    FlowArgs {
        flow,
        udid: Some(IPHONE.to_string()),
        bundle_id: None,
        runner_port: port,
        animations: true,
        no_launch: true,
        platform: FlowPlatform::Ios,
        apps_config: None,
        env_vars: vec![],
        debug_output: None,
        verbose: false,
        format: OutputFormat::Human,
        auto_activate: false,
        metro_log_url: None,
        metro_log_allowlist: Vec::new(),
        app_log: false,
        log_files: Vec::new(),
        await_signal: None,
        gate_signal: None,
        gate_signal_timeout_ms: 60_000,
        expect_log_clean: false,
        fixture_registry: None,
        force_key_events: false,
        settle: None,
        give_up_when_still: None,
        no_fail_annotate: false,
        auto_ocr_fallback: Some(false),
        ai_assertions: Some(false),
        assert_screenshot_no_autorecord: Some(false),
        launch_fresh_force_reinstall: Some(false),
    }
}

/// A stand-in `xcrun` in `bin` that writes down each call to `log` and
/// lists no simulator.
fn xcrun(bin: &Path, log: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(bin).expect("a bin dir");
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in\n\
         'simctl list devices'*) echo '{{\"devices\":{{}}}}';;\nesac\nexit 0\n",
        log.display()
    );
    let path = bin.join("xcrun");
    std::fs::write(&path, script).expect("the stand-in");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("executable");
}

fn calls(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .map_or_else(|_| Vec::new(), |l| l.lines().map(str::to_string).collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn an_iphone_in_a_torn_checkout_book_is_asked_for_the_opt_in() {
    let machine = tempfile::tempdir().expect("machine dir");
    let checkout = tempfile::tempdir().expect("a checkout");
    let book = checkout.path().join(".smix");
    std::fs::create_dir_all(&book).expect("the checkout's .smix");
    let row = serde_json::json!({ "sims": { "phone": {
        "deviceName": "phone", "kind": "physicalIos", "udid": IPHONE,
        "runtime": "", "deviceType": "",
    }}});
    std::fs::write(book.join("sims.json"), row.to_string()).expect("the checkout's book");
    let log = checkout.path().join("xcrun.log");
    xcrun(&checkout.path().join("bin"), &log);
    let flow = checkout.path().join("wipe.yaml");
    std::fs::write(&flow, "appId: com.example.app\n---\n- clearState\n").expect("a flow");
    // SAFETY: this binary has one test, so nothing reads the environment
    // while it changes.
    unsafe {
        std::env::set_var("SMIX_MACHINE_DIR", machine.path());
        std::env::set_var("PATH", checkout.path().join("bin"));
        std::env::remove_var("SMIX_SIMS_JSON");
    }
    std::env::set_current_dir(checkout.path()).expect("into the checkout");
    assert_eq!(
        smix_adapter_maestro::registered_device(IPHONE),
        smix_adapter_maestro::Registration::Registered(
            smix_simctl::registry::DeviceKind::PhysicalIos,
            false
        ),
        "the book is read while it opens"
    );

    std::fs::write(book.join("sims.json"), "{ not json").expect("written over");
    let health = Answer::new("200 OK", r#"{"ok":true}"#);
    let session = Answer::new("200 OK", r#"{"sessionId":"S1","activatedOnce":true}"#);
    let (port, asked) = runner(
        &[("/health", health), ("/session/open", session)],
        Answer::new("200 OK", r#"{"ok":true}"#),
    );
    let outcome = run_flow_outcome(args(flow, port)).await;

    assert_eq!(
        outcome.stopped,
        Some(StoppedAt::AskingForTheOptIn),
        "{:?}",
        calls(&log)
    );
    assert_eq!(outcome.code, 1);
    let sent: Vec<String> = calls(&log)
        .into_iter()
        .filter(|c| c.contains(IPHONE))
        .collect();
    assert_eq!(sent, Vec::<String>::new());
    assert_eq!(
        asked.methods(),
        Vec::<String>::new(),
        "the runner was asked nothing"
    );
}
