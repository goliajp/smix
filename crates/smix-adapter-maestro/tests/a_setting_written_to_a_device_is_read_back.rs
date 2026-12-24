//! A `setEnvironment` setting written to the device says, in the step's
//! entry of the run's JSON, whether it read back as asked.
//!
//! The device is a script standing in for `adb`, holding one font scale. A
//! setting that reads back as another value fails the step with the device's
//! cause, and its entry keeps the row with the value read; one that cannot be
//! read after it was set leaves the step passing with `verified: false` and
//! the reason. Either way the run puts the value from before back when it
//! ends.
//!
//! Its own test binary: it sets `SMIX_MACHINE_DIR`, where the values from
//! before are kept, which other tests in a shared binary would read.

#[allow(
    dead_code,
    reason = "the mock is shared with a test binary that reads fields this one does not"
)]
#[path = "it/silent_app.rs"]
mod silent_app;

use silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, parse_flow_file};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

/// Point this binary's ledger at a directory of its own, for as long as a
/// test holds what this returns. The tests own the directory between them,
/// since a static is never dropped: the last one to end removes it.
fn isolated_ledger() -> Arc<tempfile::TempDir> {
    static MACHINE: Mutex<Weak<tempfile::TempDir>> = Mutex::new(Weak::new());
    let mut shared = MACHINE.lock().expect("no test panics while making it");
    if let Some(dir) = shared.upgrade() {
        return dir;
    }
    let dir = Arc::new(tempfile::tempdir().expect("machine dir"));
    // SAFETY: every test calls this first and waits here until it is done,
    // and this line runs only while no test holds a directory, so nothing
    // reads the environment while it changes.
    unsafe { std::env::set_var("SMIX_MACHINE_DIR", dir.path()) };
    *shared = Arc::downgrade(&dir);
    dir
}

/// An `adb` that is a shell script over one font scale kept in `dir`,
/// 1.0 to begin with: `on_set` runs when 1.15 is put, `on_get` when the
/// scale is read. Putting 1.0 back always works.
fn device(
    dir: &Path,
    on_set: &str,
    on_get: &str,
) -> impl Fn() -> Result<std::process::Command, String> + Send + Sync + 'static {
    std::fs::write(dir.join("value"), "1.0\n").expect("the scale before");
    let script = dir.join("adb");
    let body = format!(
        "cd '{}' || exit 70\ncase \"$*\" in\n  \
         *'settings put system font_scale 1.15') {on_set} ;;\n  \
         *'settings put system font_scale 1.0') echo 1.0 > value ;;\n  \
         *'settings get system font_scale') {on_get} ;;\n  \
         *) exit 64 ;;\nesac\n",
        dir.display()
    );
    std::fs::write(&script, body).expect("write the script");
    move || {
        let mut c = std::process::Command::new("sh");
        c.arg(&script);
        Ok(c)
    }
}

/// Run a flow that sets the text size to extra large (font scale 1.15) on
/// `serial`; how the run ended, and its one step's entry.
async fn run_extra_large(
    serial: &str,
    on_set: &str,
    on_get: &str,
) -> (
    Result<smix_adapter_maestro::RunReport, smix_adapter_maestro::RunError>,
    serde_json::Value,
) {
    let _machine = isolated_ledger();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(
        &path,
        "appId: com.t.p\n---\n- setEnvironment:\n    textSize: extraLarge\n",
    )
    .expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let app = SilentMockApp::default();
    let mut adapter = Adapter::new(&app, dir.path().to_path_buf())
        .with_device_id(serial)
        .with_settings_adb(device(dir.path(), on_set, on_get));
    let ran = adapter.run(&flow).await;
    assert_eq!(
        std::fs::read_to_string(dir.path().join("value")).expect("the scale after"),
        "1.0\n",
        "the run ended and the scale from before was not put back"
    );
    let steps = adapter.step_timings();
    assert_eq!(steps.len(), 1);
    (ran, steps[0].to_json())
}

/// The one `readBack` entry of the step of [`run_extra_large`], which
/// passed.
async fn read_back_of_extra_large(serial: &str, on_set: &str, on_get: &str) -> serde_json::Value {
    let (ran, step) = run_extra_large(serial, on_set, on_get).await;
    if let Err(e) = ran {
        panic!("the setting was set and the run failed instead of answering verified: {e}");
    }
    assert_eq!(step["verdict"], "ok", "{step}");
    let Some(read) = step["readBack"].as_array() else {
        panic!("the setEnvironment step's entry has no readBack: {step}");
    };
    assert_eq!(read.len(), 1, "one entry for the one setting named: {step}");
    assert_eq!(read[0]["setting"], "textSize", "{step}");
    read[0].clone()
}

#[tokio::test]
async fn a_setting_the_device_took_is_verified() {
    let entry = read_back_of_extra_large("emulator-6554", "echo 1.15 > value", "cat value").await;
    assert_eq!(entry["verified"], true, "{entry}");
    assert!(entry["why"].is_null(), "{entry}");
    assert_eq!(entry["readOutcome"], "matched", "{entry}");
    assert!(
        entry.get("read").is_none(),
        "nothing read otherwise: {entry}"
    );
}

#[tokio::test]
async fn a_setting_the_device_did_not_take_fails_and_says_what_was_read() {
    let (ran, step) = run_extra_large("emulator-6556", "true", "cat value").await;
    let Err(smix_adapter_maestro::RunError::Sdk(failure)) = ran else {
        panic!("1.15 was asked for, 1.0 read back, and the run did not fail: {ran:?}");
    };
    assert_eq!(
        failure.cause,
        smix_sdk::Cause::Device,
        "{}",
        failure.message
    );
    assert_eq!(failure.code, smix_sdk::FailureCode::AssertionFailed);
    assert_eq!(
        failure.read,
        Some(smix_runner_wire::ReadValue::word("1.0")),
        "{}",
        failure.message
    );
    assert_eq!(step["verdict"], "failed", "{step}");
    assert_eq!(step["cause"], "device", "{step}");
    assert_eq!(step["readOutcome"], "differs", "{step}");
    assert_eq!(step["read"], "1.0", "{step}");
    let rows = step["readBack"]
        .as_array()
        .expect("the failed step keeps its row");
    assert_eq!(rows.len(), 1, "{step}");
    let row = &rows[0];
    assert_eq!(row["setting"], "textSize", "{row}");
    assert_eq!(row["verified"], false, "{row}");
    assert_eq!(row["readOutcome"], "differs", "{row}");
    assert_eq!(row["read"], "1.0", "{row}");
    let why = row["why"].as_str().expect("an unverified setting says why");
    assert!(why.contains("\"1.15\""), "what was asked for: {why}");
    assert!(why.contains("reads back \"1.0\""), "what was read: {why}");
    assert_eq!(step["why"], row["why"], "{step}");
}

#[tokio::test]
async fn a_setting_that_cannot_be_read_after_it_was_set_passes_and_says_so() {
    // the read after the set fails once; the reads before it and after the
    // value is put back answer
    let entry = read_back_of_extra_large(
        "emulator-6558",
        "echo 1.15 > value; touch unreadable",
        "if [ -e unreadable ]; then rm unreadable; exit 1; fi; cat value",
    )
    .await;
    assert_eq!(
        entry["verified"], false,
        "the read after the set failed and the step said verified: {entry}"
    );
    let why = entry["why"]
        .as_str()
        .expect("an unverified setting says why");
    assert!(why.contains("could not be read back"), "{why}");
    assert_eq!(entry["readOutcome"], "unread", "{entry}");
    assert!(entry.get("read").is_none(), "nothing was read: {entry}");
}

#[tokio::test]
async fn a_setting_refused_after_another_was_set_keeps_the_row_of_that_one() {
    let _machine = isolated_ledger();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(
        &path,
        "appId: com.t.p\n---\n- setEnvironment:\n    textSize: extraLarge\n    \
         timeZone: not a zone\n",
    )
    .expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let app = SilentMockApp::default();
    let mut adapter = Adapter::new(&app, dir.path().to_path_buf())
        .with_device_id("emulator-6564")
        .with_settings_adb(device(dir.path(), "true", "cat value"));
    let ran = adapter.run(&flow).await;
    let Err(smix_adapter_maestro::RunError::Sdk(failure)) = ran else {
        panic!("the time zone was refused and the run did not fail: {ran:?}");
    };
    assert!(
        failure.message.contains("not a language tag or zone id"),
        "the refusal is the time zone's: {}",
        failure.message
    );
    assert_eq!(failure.cause, smix_sdk::Cause::Flow, "{}", failure.message);
    let steps = adapter.step_timings();
    assert_eq!(steps.len(), 1);
    let step = steps[0].to_json();
    assert_eq!(step["verdict"], "failed", "{step}");
    assert!(
        step.get("read").is_none(),
        "the refusal read nothing: {step}"
    );
    let Some(rows) = step["readBack"].as_array() else {
        panic!("the step dropped the row of the setting it set before the refusal: {step}");
    };
    assert_eq!(rows.len(), 1, "only the text size was set: {step}");
    let row = &rows[0];
    assert_eq!(row["setting"], "textSize", "{row}");
    assert_eq!(row["verified"], false, "{row}");
    assert_eq!(row["readOutcome"], "differs", "{row}");
    assert_eq!(row["read"], "1.0", "{row}");
}

/// The failure of a run that sets the text size to extra large through
/// `adapter`.
async fn refusal_of_extra_large(
    dir: &Path,
    adapter: Adapter<'_, SilentMockApp>,
) -> smix_sdk::ExpectationFailure {
    let path = dir.join("flow.yaml");
    std::fs::write(
        &path,
        "appId: com.t.p\n---\n- setEnvironment:\n    textSize: extraLarge\n",
    )
    .expect("write flow");
    let flow = parse_flow_file(&path).expect("the flow parses");
    let mut adapter = adapter;
    match adapter.run(&flow).await {
        Err(smix_adapter_maestro::RunError::Sdk(failure)) => failure,
        Err(other) => panic!("the run failed with no structured failure: {other}"),
        Ok(_) => panic!("the setting was not set and the run passed"),
    }
}

#[tokio::test]
async fn a_set_command_that_fails_is_the_hosts_failure() {
    let _machine = isolated_ledger();
    let dir = tempfile::tempdir().expect("tempdir");
    let app = SilentMockApp::default();
    let adapter = Adapter::new(&app, dir.path().to_path_buf())
        .with_device_id("emulator-6560")
        .with_settings_adb(device(dir.path(), "exit 1", "cat value"));
    let failure = refusal_of_extra_large(dir.path(), adapter).await;
    assert!(
        failure.message.contains("settings put system font_scale"),
        "{}",
        failure.message
    );
    assert_eq!(failure.cause, smix_sdk::Cause::Host, "{}", failure.message);
}

#[tokio::test]
async fn an_answer_that_is_no_value_of_the_setting_is_the_devices_failure() {
    let _machine = isolated_ledger();
    let dir = tempfile::tempdir().expect("tempdir");
    let app = SilentMockApp::default();
    let adapter = Adapter::new(&app, dir.path().to_path_buf())
        .with_device_id("emulator-6562")
        .with_settings_adb(device(dir.path(), "echo 1.15 > value", "echo null"));
    let failure = refusal_of_extra_large(dir.path(), adapter).await;
    assert!(
        failure.message.contains("could not read \"null\""),
        "{}",
        failure.message
    );
    assert_eq!(
        failure.cause,
        smix_sdk::Cause::Device,
        "{}",
        failure.message
    );
}

#[tokio::test]
async fn a_run_not_told_its_device_is_the_flows_failure() {
    let dir = tempfile::tempdir().expect("tempdir");
    let app = SilentMockApp::default();
    let adapter = Adapter::new(&app, dir.path().to_path_buf());
    let failure = refusal_of_extra_large(dir.path(), adapter).await;
    assert!(
        failure.message.contains("not told which device"),
        "{}",
        failure.message
    );
    assert_eq!(failure.cause, smix_sdk::Cause::Flow, "{}", failure.message);
}

#[tokio::test]
async fn a_step_the_app_driver_has_no_way_to_carry_out_is_the_flows_failure() {
    use smix_adapter_maestro::AppLike;
    let failure = SilentMockApp::default()
        .rotate_crown(1.0, None)
        .await
        .expect_err("the mock turns no crown");
    assert!(
        failure.message.contains("cannot turn a crown"),
        "{}",
        failure.message
    );
    assert_eq!(failure.cause, smix_sdk::Cause::Flow, "{}", failure.message);
}

/// Ends the process with the test, also with one that fails.
struct Ends(std::process::Child);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The ledger names an emulator that has quit: the change is written down for
/// the one that has its port now.
#[tokio::test]
async fn a_setting_is_recorded_for_the_emulator_that_is_there() {
    use smix_lease::{Resource, store};
    use std::os::unix::process::CommandExt;
    let machine = isolated_ledger();
    let leases = store::LeaseDir::at(machine.path().join("leases"));
    let serial = "emulator-6572";
    let row = Resource::Emulator {
        avd: "one-that-quit".into(),
        console_log: None,
        proc: None,
    };
    store::record_boot(&leases, serial, true).expect("a boot of smix's");
    store::add_resource(&leases, serial, row).expect("its emulator");

    // the shell under the name of an emulator is one to the process table
    let dir = tempfile::tempdir().expect("tempdir");
    let stand_in = dir.path().join("qemu-system-stand-in");
    std::fs::write(&stand_in, "while :; do sleep 1; done\n").expect("the stand-in");
    let avd = format!("setting-there-{}", std::process::id());
    let emulator = std::process::Command::new("/bin/sh")
        .arg0(&stand_in)
        .arg(&stand_in)
        .args(["-avd", &avd, "-port", "6572"])
        .spawn()
        .expect("sh runs");
    let _emulator = Ends(emulator);
    // the ledger as it is when the setting is written
    let then = dir.path().join("then");
    let on_set = format!(
        "cp -R '{}' '{}'; echo 1.15 > value",
        machine.path().join("leases").display(),
        then.display()
    );
    let entry = read_back_of_extra_large(serial, &on_set, "cat value").await;

    assert_eq!(entry["verified"], true, "{entry}");
    let lease = store::read(&store::LeaseDir::at(then), serial)
        .expect("read")
        .expect("a ledger");
    let rows: Vec<&Resource> = lease.known_resources().collect();
    assert!(
        rows.iter()
            .any(|r| matches!(r, Resource::Emulator { avd: of, .. } if *of == avd)),
        "{rows:?}"
    );
    assert!(
        !rows.iter().any(|r| matches!(r, Resource::Booted { .. })),
        "{rows:?}"
    );
}

/// A run puts back what it changed: to the value from before an earlier run
/// that left the setting changed, and what else that one left stays recorded.
#[tokio::test]
async fn a_run_keeps_what_an_earlier_one_left_to_put_back() {
    use smix_lease::environment::{EnvChange, record, recorded};
    let machine = isolated_ledger();
    let leases = smix_lease::store::LeaseDir::at(machine.path().join("leases"));
    let serial = "emulator-6574";
    let left = |setting: &str, before: &str| EnvChange {
        setting: setting.into(),
        before: before.into(),
        app: None,
    };
    record(&leases, serial, left("appearance", "light")).expect("an earlier change");
    read_back_of_extra_large(serial, "echo 1.15 > value", "cat value").await;
    let kept = recorded(&leases, serial).expect("read");
    assert_eq!(kept, [left("appearance", "light")]);

    // the scale reads 1.3 when the run begins, and was 1.0 before the first
    record(&leases, serial, left("textSize", "1.0")).expect("an earlier change");
    let on_get = "[ -e later ] && cat value || { touch later; echo 1.3; }";
    read_back_of_extra_large(serial, "echo 1.15 > value", on_get).await;
    let kept = recorded(&leases, serial).expect("read");
    assert_eq!(kept, [left("appearance", "light")]);
}
