//! `setOrientation` on a physical device is refused before a request is
//! sent, in the words `smix sim orientation` prints.

use smix_adapter_maestro::{Adapter, RunError, parse_flow_yaml};
use smix_sdk::android_device::AndroidDeviceControl;
use smix_sdk::device_control::{Availability, DeviceControl, command_availability};
use smix_sdk::devicectl_device::DevicectlClient;
use smix_sdk::{App, Cause, ExpectationFailure, HttpRunnerClient, IosDeviceControl, SimctlDriver};
use smix_simctl::registry::DeviceKind;

use crate::plain_runner::{Answer, Asked, runner};

const TURN: &str = "/set-orientation";
const IPHONE: &str = "00008110-000A1B2C3D4E5F61";
const HANDSET: &str = "R5CX00FAKE01";

/// An app on `device`, whose runner reads every turn back as asked.
fn app_on(device: Box<dyn DeviceControl>, id: Option<&str>) -> (Asked, App) {
    let (port, asked) = runner(
        &[(
            TURN,
            Answer::new(
                "200 OK",
                r#"{"ok":true,"orientation":"landscapeLeft","read":"landscapeLeft"}"#,
            ),
        )],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = App::new_with(Box::new(SimctlDriver::new(client)), device);
    let app = match id {
        Some(id) => app.with_udid(id),
        None => app,
    };
    (asked, app)
}

async fn turn(app: &App) -> Result<(), ExpectationFailure> {
    let flow = parse_flow_yaml("appId: com.t\n---\n- setOrientation: LANDSCAPE_LEFT\n")
        .expect("the step parses");
    let base = tempfile::tempdir().expect("a base directory");
    match Adapter::new(app, base.path().to_path_buf())
        .run(&flow)
        .await
    {
        Ok(_) => Ok(()),
        Err(RunError::Sdk(failure)) => Err(failure),
        Err(other) => panic!("an sdk failure, got {other:?}"),
    }
}

#[tokio::test]
async fn a_turn_on_a_physical_device_is_refused_in_the_table_s_words_and_nothing_is_sent() {
    let phones: [(DeviceKind, &str, Box<dyn DeviceControl>); 2] = [
        (
            DeviceKind::PhysicalIos,
            IPHONE,
            Box::new(DevicectlClient::new(IPHONE)),
        ),
        (
            DeviceKind::PhysicalAndroid,
            HANDSET,
            Box::new(AndroidDeviceControl::new()),
        ),
    ];
    let mut refused = 0;
    for (kind, id, device) in phones {
        let (asked, app) = app_on(device, Some(id));
        let turned = turn(&app).await;
        assert_eq!(asked.methods(), Vec::<String>::new(), "sent to {kind:?}");
        let failed = turned.expect_err("a phone is not turned");
        let Some(Availability::RefusedByName { why, instead, .. }) =
            command_availability("turn", kind)
        else {
            panic!("the table does not refuse a turn on {kind:?}");
        };
        assert_eq!(
            failed.message,
            format!("step 1 (setOrientation): {id} cannot do this: {why}\nInstead: {instead}")
        );
        assert_eq!(failed.cause, Cause::Flow);
        refused += 1;
    }
    assert_eq!(refused, 2);
}

#[tokio::test]
async fn a_turn_on_a_virtual_device_is_sent() {
    let virtual_ones: [Box<dyn DeviceControl>; 2] = [
        Box::new(IosDeviceControl::new()),
        Box::new(AndroidDeviceControl::new()),
    ];
    let mut sent = 0;
    for device in virtual_ones {
        let (asked, app) = app_on(device, None);
        turn(&app).await.expect("turned");
        assert_eq!(asked.methods(), [format!("POST {TURN}")]);
        sent += 1;
    }
    assert_eq!(sent, 2);
}

/// An emulator's gravity sensor is laid through adb before the runner is
/// asked, and no emulator answers on this serial.
#[tokio::test]
async fn an_emulator_is_not_taken_for_a_phone() {
    let (_, app) = app_on(Box::new(AndroidDeviceControl::new()), Some("emulator-5998"));
    let failed = turn(&app).await.expect_err("no emulator has this serial");
    assert!(
        !failed.message.contains("cannot do this"),
        "{}",
        failed.message
    );
}
