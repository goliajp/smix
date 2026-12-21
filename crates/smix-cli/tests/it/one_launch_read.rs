//! One launch read, made by the SDK on a stand-in simulator whose launchd
//! never lists the app: what every surface that launches must say for it.

use async_trait::async_trait;
use serde_json::{Value, json};
use smix_runner_wire::Windows;
use smix_sdk::lifecycle_read::{Asked, LifecycleReads, Seen, launched_with};
use smix_sdk::{ExpectationFailure, HttpRunnerClient};
use smix_simctl::registry::DeviceKind;

/// A simulator whose launchd lists no process of any app; nothing else is
/// asked of it.
struct NoProcess;

#[async_trait]
impl LifecycleReads for NoProcess {
    async fn activity_dump(&self, _: &str) -> Result<String, String> {
        unreachable!("a simulator has no activity dump")
    }
    async fn windows(&self, _: &HttpRunnerClient) -> Result<Windows, String> {
        unreachable!("a simulator has no window list")
    }
    async fn current_user(&self, _: &str) -> Result<Option<u32>, String> {
        unreachable!("a simulator has no Android user")
    }
    async fn pids(&self, _: &str, _: &str) -> Result<Vec<u32>, String> {
        unreachable!("a simulator is not asked for pids")
    }
    async fn processes_named(&self, _: &str, _: &str) -> Result<Vec<String>, String> {
        unreachable!("a simulator is not asked for process names")
    }
    async fn user_of(&self, _: &str, _: u32) -> Result<Option<u32>, String> {
        unreachable!("a simulator has no Android user")
    }
    async fn has_process(&self, _: &str, _: &str) -> Result<bool, String> {
        Ok(false)
    }
    async fn xcuitest_sees(&self, _: &HttpRunnerClient, _: &str, _: Option<&str>) -> Seen {
        unreachable!("no runner is given")
    }
    async fn launch_with_environment(
        &self,
        _: &str,
        _: &str,
        _: &[String],
        _: &[(String, String)],
    ) -> Result<(), ExpectationFailure> {
        unreachable!("the read launches nothing")
    }
}

/// `readOutcome`, `read` and `why` of the SDK's read of `app` launched on
/// the simulator `udid` whose launchd never lists it.
pub(crate) fn said_for_no_process(udid: &str, app: &str) -> Value {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let asked = Asked::of(udid, DeviceKind::Simulator, app, None);
    let read = runtime.block_on(launched_with(&asked, &NoProcess));
    let not = read
        .verdict
        .expect_err("an app with no process is not verified");
    json!({
        "readOutcome": not.read_outcome(),
        "read": not.read(),
        "why": not.why(),
    })
}

/// The same three keys of a surface's answer.
pub(crate) fn said_by(answer: &Value) -> Value {
    json!({
        "readOutcome": answer["readOutcome"],
        "read": answer["read"],
        "why": answer["why"],
    })
}
