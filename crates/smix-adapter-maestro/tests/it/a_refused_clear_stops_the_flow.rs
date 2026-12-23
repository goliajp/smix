//! A step that clears an app on a phone without its opt-in fails there,
//! `optional` or not, and the steps after it do not run. These flows are
//! run without the reading that comes before a run, as a step under a
//! condition on the screen is.

use smix_adapter_maestro::{Adapter, RunError, parse_flow_yaml};
use smix_sdk::consent::Consent;
use smix_sdk::user_state::UserStateGuard;
use smix_sdk::{AndroidDeviceControl, App, Cause, HttpRunnerClient, SimctlDriver};

const PHONE: &str = "FAKEPHONE01";

fn phone() -> App {
    let control =
        UserStateGuard::reading(Box::new(AndroidDeviceControl::new()), |_| Consent::Missing);
    let mut runner = HttpRunnerClient::with_base("http://127.0.0.1:1");
    runner.set_session_id("s");
    App::new_with(Box::new(SimctlDriver::new(runner)), Box::new(control)).with_udid(PHONE)
}

#[tokio::test]
async fn a_clear_without_the_opt_in_fails_where_it_stands() {
    let steps = [
        "- clearState",
        "- launchApp: { clearState: true }",
        "- resetAppData: example://reset",
        "- runFlow: { optional: true, commands: [clearState] }",
        "- repeat: { times: 1, optional: true, commands: [clearState] }",
        "- runFlow: { env: { GO: 'true' }, commands: [runFlow: { when: { true: '${GO}' }, commands: [clearState] }] }",
    ];
    let dir = tempfile::tempdir().expect("a temp dir");
    for step in steps {
        let flow = parse_flow_yaml(&format!(
            "appId: com.example.app\n---\n{step}\n- clearLocation\n"
        ))
        .expect("the flow parses");
        let app = phone();
        let failed = Adapter::new(&app, dir.path().to_path_buf())
            .with_device_id(PHONE)
            .run(&flow)
            .await;
        let Err(RunError::Sdk(refused)) = failed else {
            panic!("{step}: {failed:?}");
        };
        assert_eq!(refused.cause, Cause::Flow, "{step}: {refused}");
        let what = refused.message.lines().last().unwrap_or_default();
        assert!(
            refused.message.contains("smix sim allow-destructive") && !what.contains("location"),
            "{step}: {refused}"
        );
    }
}
