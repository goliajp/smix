//! One launch read, made by the SDK on a stand-in simulator: what every
//! surface that launches must say for it.

use async_trait::async_trait;
use serde_json::{Value, json};
use smix_runner_wire::Windows;
use smix_sdk::lifecycle_read::{AppLaunched, Asked, LifecycleReads, Seen, launched_with};
use smix_sdk::{ExpectationFailure, HttpRunnerClient};
use smix_simctl::registry::DeviceKind;

/// A simulator whose launchd lists the app where `listed`, and whose
/// XCUITest sees it in front; nothing else is asked of it.
struct Simulator {
    listed: bool,
}

#[async_trait]
impl LifecycleReads for Simulator {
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
        Ok(self.listed)
    }
    async fn xcuitest_sees(&self, _: &HttpRunnerClient, app: &str, _: Option<&str>) -> Seen {
        Seen::Said(AppLaunched {
            seen: "running-foreground".into(),
            of: Some(app.to_owned()),
        })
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
    let read = runtime.block_on(launched_with(&asked, &Simulator { listed: false }));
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

/// `after` of the SDK's read of `app` launched on the simulator `udid` whose
/// launchd lists it and whose XCUITest sees it in front; the stand-in
/// answers for the runner, whose port is bound here and never answered on.
// the MCP's tests, which share this file, ask it
#[allow(dead_code)]
pub(crate) fn told_in_front(udid: &str, app: &str) -> Value {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("a port of this test's");
    let port = silent.local_addr().expect("its address").port();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let runner = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let asked = Asked::of(udid, DeviceKind::Simulator, app, Some(&runner));
    let read = runtime.block_on(launched_with(&asked, &Simulator { listed: true }));
    assert_eq!(read.verdict, Ok(()), "the stand-in reads the app in front");
    Value::Object(read.told())
}
