//! A `setEnvironment` setting written to the device says, in the step's
//! entry of the run's JSON, whether it read back as asked.
//!
//! The device is a script standing in for `adb`, holding one font scale. A
//! setting that reads back as another value, or cannot be read after it was
//! set, leaves the step passing with `verified: false` and the reason; the
//! run still puts the value from before back when it ends.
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
/// `serial`; the one `readBack` entry of its step.
async fn read_back_of_extra_large(serial: &str, on_set: &str, on_get: &str) -> serde_json::Value {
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
    if let Err(e) = adapter.run(&flow).await {
        panic!("the setting was set and the run failed instead of answering verified: {e}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("value")).expect("the scale after"),
        "1.0\n",
        "the run ended and the scale from before was not put back"
    );
    let steps = adapter.step_timings();
    assert_eq!(steps.len(), 1);
    let step = steps[0].to_json();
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
    let entry = read_back_of_extra_large("emulator-5554", "echo 1.15 > value", "cat value").await;
    assert_eq!(entry["verified"], true, "{entry}");
    assert!(entry["why"].is_null(), "{entry}");
}

#[tokio::test]
async fn a_setting_the_device_did_not_take_passes_and_says_what_was_read() {
    let entry = read_back_of_extra_large("emulator-5556", "true", "cat value").await;
    assert_eq!(
        entry["verified"], false,
        "1.15 was asked for, 1.0 read back, and the step said verified: {entry}"
    );
    let why = entry["why"]
        .as_str()
        .expect("an unverified setting says why");
    assert!(why.contains("\"1.15\""), "what was asked for: {why}");
    assert!(why.contains("reads back \"1.0\""), "what was read: {why}");
}

#[tokio::test]
async fn a_setting_that_cannot_be_read_after_it_was_set_passes_and_says_so() {
    // the read after the set fails once; the reads before it and after the
    // value is put back answer
    let entry = read_back_of_extra_large(
        "emulator-5558",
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
}
