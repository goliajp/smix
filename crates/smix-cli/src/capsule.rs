//! `smix capsule up/down` subcommands (pure logic layer).
//!
//! The capsule has two modes:
//!   Hard capsule — used when no simulator window is on screen. `simctl
//!     boot` brings the sim up headless with no visible window;
//!     screenshot / capture device-level APIs still work.
//!   Soft capsule — used when a simulator window IS on screen. Falls
//!     back to the EventRecorder + SDK ledger reconciliation path.
//!
//! Whether a boot would be on screen is decided by [`on_screen_reason`].
//! Simulator.app (Xcode <= 26) pops a window for every boot, so its running
//! is the condition. Device Hub, the simulator UI on Xcode 27, shows only
//! the simulator selected in it — but that one it shows again the moment
//! it boots, so the question there is whether it is showing this UDID
//! (see [`crate::device_hub`]).

use std::path::{Path, PathBuf};

pub(crate) use crate::capsule_down::down;

mod up;
pub(crate) use up::*;
mod capture_http;
pub(crate) use capture_http::{CaptureError, post_json};
mod state;
pub(crate) use state::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CapsuleMode {
    Hard,
    Soft,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CapsuleState {
    pub mode: CapsuleMode,
    pub udid: String,
    /// RFC3339 timestamp (`chrono::Utc::now().to_rfc3339()`).
    pub started_at: String,
    pub runner_port: u16,
    /// The process of its runner, which a cycle keeps up to date. A runner
    /// that runs on the simulator and is not this one is somebody else's.
    /// `None` in what an older smix wrote, and when the runner had ended by
    /// the time this was written.
    #[serde(default)]
    pub runner: Option<smix_lease::ProcIdentity>,
    /// The process of the simulator `capsule up` turned on, which ends with
    /// that boot: `down` turns off that one and no other. `None` when it was
    /// on already.
    #[serde(default)]
    pub booted: Option<smix_lease::ProcIdentity>,
    /// e.g. `http://127.0.0.1:8787` — smix-server entry point. `capsule
    /// down` posts to `{capture_endpoint}/api/capture/stop` to tear it
    /// back down.
    pub capture_endpoint: String,
    /// Was a simulator window on screen at `capsule up` time (see
    /// [`on_screen_reason`])? True implies mode = Soft, false implies
    /// mode = Hard. Retained on `down` for audit; not re-read.
    ///
    /// The alias is the field's name before 10.1: `down` reads the
    /// record `up` wrote, and that `up` may have been an older binary.
    #[serde(alias = "simulator_app_was_running")]
    pub window_was_on_screen: bool,
    /// True iff `capsule up --no-capture` was used, meaning we skipped
    /// the smix-server `/api/capture/start` call (and the long-running
    /// `simctl io recordVideo` capture pipeline on the host). This lets
    /// [`down`] know NOT to POST `/api/capture/stop`. Callers that also
    /// invoke `simctl io recordVideo` from inside their scenario use
    /// this to avoid the EBUSY mutex against the host capture pipeline.
    #[serde(default)]
    pub no_capture: bool,
}

#[derive(Debug)]
pub struct CapsuleGuardRejected {
    pub hint: String,
}

pub const GUARD_HINT: &str = "a hard capsule promises a boot that stays off screen, \
     and this one cannot be promised.\n\
     Quit Simulator.app (Xcode <= 26), or on Xcode 27 select another device in \
     Device Hub or close its window, and retry; or pass `--soft` to explicitly \
     accept the soft-capsule fallback (window visible, event-ledger reconciliation \
     only; no headless entry point).";

/// Where the capture endpoint comes from, said in full.
///
/// The message named the dependency and not how to satisfy it, and
/// nothing in `--help` said capture needed a separate process at all —
/// so the way out was discoverable only by reading `capsule up --help`
/// after already failing.
pub const CAPTURE_HINT: &str = "capture needs the smix-server process, which is separate \
     from the runner.\n\
     Start it with `cargo run -p smix-server` (or the installed \
     `smix-server` binary), or pass `--no-capture` to bring the capsule \
     up without it.";

/// Full path to `.smix/capsule/<UDID>.state.json`. Pure function — no I/O.
pub fn state_path(workspace_root: &Path, udid: &str) -> PathBuf {
    workspace_root
        .join(".smix")
        .join("capsule")
        .join(format!("{udid}.state.json"))
}

/// Guard probe: `pgrep -x Simulator` exit 0 => Simulator.app (Xcode <= 26) is running.
pub fn simulator_app_running() -> bool {
    smix_lease::query::query(std::process::Command::new("pgrep").args(["-x", "Simulator"]))
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Why a boot of this simulator would be on screen, or `None` when it
/// would not.
///
/// "Cannot tell" is a reason too: a window that could not be read is not
/// an absent one, and a hard capsule is a promise about the screen.
pub fn on_screen_reason(
    simulator_app_running: bool,
    hub: &crate::device_hub::HubShows,
) -> Option<String> {
    use crate::device_hub::HubShows;
    if simulator_app_running {
        return Some(
            "Simulator.app is running (Xcode <= 26), and it opens a window for every boot"
                .to_string(),
        );
    }
    match hub {
        HubShows::This => Some(
            "Device Hub is showing this simulator, and it shows it again as soon as it boots"
                .to_string(),
        ),
        HubShows::CannotTell(why) => Some(format!(
            "{why}; whether this simulator would be on screen cannot be told"
        )),
        HubShows::NotRunning | HubShows::NoWindowOnScreen | HubShows::Other => None,
    }
}

/// Decide capsule mode, and say so when it is not the one asked for.
///
/// A window on screen used to be a refusal. But `expo run:ios` opens
/// the simulator UI (Simulator.app on Xcode <= 26) by design, so on any
/// React Native dev machine the hard capsule was never available — and a condition that is normal
/// for a whole class of users reads as an error only once before it
/// reads as noise.
///
/// So it degrades and says which mode it got. `require_hard` keeps the
/// refusal for CI, where a window means something is wrong rather than
/// that someone is working. `soft` is the caller stating the intent up
/// front, which suppresses the warning — there is nothing to warn
/// about when it is what was asked for.
///
/// Returning the warning rather than printing it keeps this a pure
/// function, which is what lets the table below test the decision
/// instead of the plumbing.
pub fn decide_mode(
    on_screen: Option<&str>,
    soft: bool,
    require_hard: bool,
) -> Result<(CapsuleMode, Option<String>), CapsuleGuardRejected> {
    match (on_screen, soft, require_hard) {
        (None, _, _) => Ok((CapsuleMode::Hard, None)),
        (Some(why), _, true) => Err(CapsuleGuardRejected {
            hint: format!("{why} — {GUARD_HINT}"),
        }),
        (Some(_), true, false) => Ok((CapsuleMode::Soft, None)),
        (Some(why), false, false) => Ok((
            CapsuleMode::Soft,
            Some(format!(
                "{why}, so this is a soft capsule: the window is visible and \
                 reconciliation is event-ledger only. Pass `--require-hard` to make \
                 this a failure instead."
            )),
        )),
    }
}

/// End-to-end options for `capsule up <DEVICE>`.
pub struct UpOptions<'a> {
    /// Refuse rather than degrade when a window is on screen.
    ///
    /// For CI, where a simulator window being open means something is
    /// wrong rather than that someone is working.
    pub require_hard: bool,
    pub root: &'a Path,
    pub udid: &'a str,
    pub runner_port: u16,
    pub capture_endpoint: &'a str,
    pub bundle: Option<&'a str>,
    pub soft: bool,
    /// Foreground the app instead of relaunching it. See
    /// [`smix_capsule::runner::UpOptions::attach_without_relaunch`].
    pub no_launch: bool,
    /// True to skip the `/api/capture/start` call (skips the /live HLS
    /// capture pipeline). Use when the scenario itself invokes
    /// `simctl io recordVideo` so the two do not fight for the EBUSY
    /// recording mutex.
    pub no_capture: bool,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod record_tests {
    use super::*;

    fn temp_root(name: &str) -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix(&format!("smix-capsule-records-{name}-"))
            .tempdir()
            .expect("temp root")
    }

    fn sample(udid: &str, port: u16) -> CapsuleState {
        CapsuleState {
            mode: CapsuleMode::Hard,
            udid: udid.to_string(),
            started_at: "2026-07-20T00:00:00Z".to_string(),
            runner_port: port,
            runner: None,
            booted: Some(smix_lease::store::identify_self()),
            capture_endpoint: "http://127.0.0.1:9000".to_string(),
            window_was_on_screen: false,
            no_capture: false,
        }
    }

    #[test]
    fn state_round_trips_through_the_machine_s_directory() {
        let root_guard = temp_root("roundtrip");
        let root = root_guard.path();
        Records::under(root)
            .write("UDID-1", &sample("UDID-1", 22087))
            .expect("write");
        let back = Records::under(root)
            .read("UDID-1")
            .expect("read")
            .expect("present");
        assert_eq!(back.udid, "UDID-1");
        assert_eq!(back.runner_port, 22087);
    }

    #[test]
    fn a_record_is_one_file_of_the_device_s_and_nothing_else() {
        let root_guard = temp_root("one-file");
        let root = root_guard.path();
        Records::under(root)
            .write("UDID-1", &sample("UDID-1", 22087))
            .expect("write");
        Records::under(root)
            .write("UDID-1", &sample("UDID-1", 22088))
            .expect("again");
        let names: Vec<_> = std::fs::read_dir(root.join("capsules"))
            .expect("the records' directory")
            .map(|e| e.expect("an entry").file_name())
            .collect();
        assert_eq!(names, ["UDID-1.json"]);
        let odd = Records::under(root).write("../UDID", &sample("x", 1));
        assert!(odd.is_err(), "a name that leaves the directory");
        assert_eq!(std::fs::read_dir(root).expect("the root").count(), 1);
    }

    #[test]
    fn a_checkout_with_no_store_is_not_given_one() {
        let root_guard = temp_root("no-store");
        let root = root_guard.path();
        assert_eq!(store_record(root, "UDID-1").expect("read"), None);
        assert_eq!(std::fs::read_dir(root).expect("the root").count(), 0);
    }

    #[test]
    fn two_devices_keep_their_own_capsule() {
        // Capsule state has always been per-udid. That must survive the
        // move: two sims under one workspace are the normal case.
        let root_guard = temp_root("two-devices");
        let root = root_guard.path();
        Records::under(root)
            .write("A", &sample("A", 22087))
            .expect("write a");
        Records::under(root)
            .write("B", &sample("B", 22088))
            .expect("write b");
        assert_eq!(
            Records::under(root)
                .read("A")
                .expect("read")
                .expect("present")
                .runner_port,
            22087
        );
        assert_eq!(
            Records::under(root)
                .read("B")
                .expect("read")
                .expect("present")
                .runner_port,
            22088
        );
    }

    #[test]
    fn clearing_one_device_leaves_the_other() {
        let root_guard = temp_root("clear");
        let root = root_guard.path();
        Records::under(root)
            .write("A", &sample("A", 22087))
            .expect("write a");
        Records::under(root)
            .write("B", &sample("B", 22088))
            .expect("write b");
        Records::under(root).clear(&sample("A", 1)).expect("clear");
        let later = CapsuleState {
            started_at: "2026-07-20T00:00:01Z".into(),
            ..sample("B", 1)
        };
        Records::under(root)
            .clear(&later)
            .expect("another's is left");
        assert!(Records::under(root).read("A").expect("read").is_none());
        assert!(Records::under(root).read("B").expect("read").is_some());
    }

    #[test]
    fn a_pre_store_file_is_an_old_record_and_not_a_capsule() {
        let root_guard = temp_root("legacy");
        let root = root_guard.path();
        assert_eq!(old_record(root, "LEGACY").expect("read"), None);
        let path = state_path(root, "LEGACY");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        std::fs::write(
            &path,
            serde_json::to_string(&sample("LEGACY", 22087)).expect("json"),
        )
        .expect("write legacy");

        assert!(
            Records::under(root).read("LEGACY").expect("read").is_none(),
            "the old file was read as a capsule that is up"
        );
        assert_eq!(
            old_record(root, "LEGACY").expect("read"),
            Some(OldRecord {
                path: path.clone(),
                runner_port: 22087
            })
        );
        assert!(path.exists(), "the legacy file must be left where it is");

        std::fs::write(&path, "{not a capsule").expect("write legacy");
        let err = old_record(root, "LEGACY").expect_err("a damaged file is not an absent one");
        assert!(
            matches!(&err, CapsuleStateError::DecodeLegacy { path: named, .. } if *named == path),
            "{err}"
        );
    }

    #[test]
    fn a_corrupt_record_is_named_not_treated_as_absent() {
        let root_guard = temp_root("corrupt");
        let root = root_guard.path();
        std::fs::create_dir_all(root.join("capsules")).expect("the records' directory");
        let file = root.join("capsules/BAD.json");
        std::fs::write(&file, "{not a capsule").expect("write");
        let err = Records::under(root)
            .read("BAD")
            .expect_err("corrupt must not read as absent");
        assert!(matches!(&err, CapsuleStateError::File {
            operation: "read", device, ..
        } if device == "BAD"));
        let said = err.to_string();
        assert!(
            said.starts_with(&format!("read capsule BAD: {}: ", file.display())),
            "{said}"
        );
    }
}
