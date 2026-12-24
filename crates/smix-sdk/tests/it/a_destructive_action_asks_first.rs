//! Every action that takes something from a device, on each kind of device:
//! a phone without its opt-in hears a refusal and is sent nothing, one with
//! it is sent the action, and a simulator or an emulator is not asked about.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use smix_sdk::consent::Consent;
use smix_sdk::device_control::{ACTION_LEVELS, ActionLevel, Availability, availability};
use smix_sdk::user_state::{USER_STATE_ACTIONS, UserStateGuard};
use smix_sdk::{
    App, Cause, DeviceControl, DeviceControlError, HttpRunnerClient, LaunchAppOptions, Permission,
    PermissionAction, SimctlDriver, TypedAsk,
};
use smix_simctl::registry::DeviceKind;

use super::switch_injection::RecordingDevice;

const DEVICE: &str = "FAKEPHONE01";
const APP: &str = "com.example.app";

/// A control of this kind behind the guard, what it was sent, and how often
/// the consent was read.
struct StandIn {
    control: UserStateGuard,
    sent: Arc<std::sync::Mutex<Vec<String>>>,
    read: Arc<AtomicUsize>,
}

fn stand_in(kind: DeviceKind, consent: Consent) -> StandIn {
    let (device, sent) = RecordingDevice::of(kind);
    let read = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&read);
    let control = UserStateGuard::reading(Box::new(device), move |asked| {
        assert_eq!(asked, DEVICE);
        counted.fetch_add(1, Ordering::SeqCst);
        consent.clone()
    });
    StandIn {
        control,
        sent,
        read,
    }
}

async fn act(d: &dyn DeviceControl, action: &str) -> Result<(), DeviceControlError> {
    match action {
        "uninstall" => d.uninstall(DEVICE, APP).await,
        "keychain_reset" => d.keychain_reset(DEVICE).await,
        "privacy_reset_all" => d.privacy_reset_all(DEVICE, APP).await,
        "clear_app_sandbox" => d.clear_app_sandbox(DEVICE, APP).await,
        "user_defaults_delete" => d.user_defaults_delete(DEVICE, APP, "k").await.map(|_| ()),
        "set_animations_quiet" => d.set_animations_quiet(DEVICE, true).await,
        "pasteboard_set" => d.pasteboard_set(DEVICE, "x").await,
        "add_media" => d.add_media(DEVICE, &["a.png".into()]).await,
        "location_set" => d.location_set(DEVICE, 1.0, 2.0).await,
        "location_start" => {
            let route = [(1.0, 2.0), (3.0, 4.0)];
            d.location_start(DEVICE, &route, None).await
        }
        "location_clear" => d.location_clear(DEVICE).await,
        other => panic!("{other} asks for an opt-in and no row here drives it"),
    }
}

#[tokio::test]
async fn every_control_action_that_takes_something_asks_on_a_phone() {
    let asking: Vec<&str> = ACTION_LEVELS
        .iter()
        .filter(|(_, level)| *level == ActionLevel::Destructive)
        .map(|(name, _)| *name)
        .chain(USER_STATE_ACTIONS)
        .collect();
    assert_eq!(asking.len(), 11, "{asking:?}");
    let mut driven = 0;
    for action in asking {
        for kind in DeviceKind::ALL {
            let at = format!("{action} on {kind:?}");
            let shut = stand_in(kind, Consent::Missing);
            let answered = act(&shut.control, action).await;
            if !kind.is_physical() {
                assert!(answered.is_ok(), "{at}: {answered:?}");
                assert_eq!(shut.read.load(Ordering::SeqCst), 0, "{at} read a consent");
                assert_eq!(shut.sent.lock().unwrap().len(), 1, "{at}");
                driven += 1;
                continue;
            }
            let refused = answered.expect_err(&at).to_string();
            let grant = format!("smix sim allow-destructive --device {DEVICE}");
            assert!(refused.contains(&grant), "{at}: {refused}");
            assert_eq!(*shut.sent.lock().unwrap(), Vec::<String>::new(), "{at}");

            let open = stand_in(kind, Consent::Given);
            let answered = act(&open.control, action).await;
            let sent = open.sent.lock().unwrap().len();
            match availability(action, kind).expect("a row") {
                Availability::Works => assert_eq!((answered.is_ok(), sent), (true, 1), "{at}"),
                Availability::RefusedByName { .. } => {
                    assert_eq!((answered.is_ok(), sent), (false, 0), "{at}");
                }
            }
            driven += 1;
        }
    }
    assert_eq!(driven, 44);
}

/// The ways through an [`App`] that reach an action a phone is asked about,
/// some of which do something milder first: every method the source has,
/// and more than one where its arguments decide what it reaches.
fn through_an_app() -> Vec<String> {
    let methods: BTreeSet<String> = super::app_methods_that_ask::reaching()
        .into_values()
        .flatten()
        .filter(|method| method != READS_FIRST)
        .collect();
    methods
        .into_iter()
        .flat_map(|method| {
            let when: &[&str] = match method.as_str() {
                "launch_fresh" => &[" clearing state", " reinstalling", " clearing the keychain"],
                "launch_app_with_options" | "launch_and_read" => {
                    &[" clearing state", " reinstalling"]
                }
                _ => &[""],
            };
            when.iter().map(move |when| format!("{method}{when}"))
        })
        .collect()
}

/// It finds the element whose text it copies before it has anything to put
/// on the clipboard, so without a runner it never gets to ask.
const READS_FIRST: &str = "copy_text_from";

async fn through(app: App, way: &str) -> Result<(), smix_sdk::ExpectationFailure> {
    let options = LaunchAppOptions {
        bundle_id: APP.into(),
        clear_state: true,
        clear_keychain: false,
        arguments: Vec::new(),
        permissions: vec![(Permission::Camera, PermissionAction::Grant)],
        app_path: Some("Sample.app".into()),
        launch_activity: None,
        front: None,
        environment: Vec::new(),
    };
    let reinstalling = way.ends_with("reinstalling");
    let app = app.with_launch_fresh_force_reinstall(Some(reinstalling));
    let path = Some("Sample.app");
    match way {
        "uninstall" => app.uninstall(APP).await,
        "launch_fresh clearing state" | "launch_fresh reinstalling" => app
            .launch_fresh(APP, true, false, path, &[])
            .await
            .map(|_| ()),
        "launch_fresh clearing the keychain" => app
            .launch_fresh(APP, false, true, path, &[])
            .await
            .map(|_| ()),
        "launch_app_with_options clearing state" | "launch_app_with_options reinstalling" => {
            app.launch_app_with_options(&options).await.map(|_| ())
        }
        "launch_and_read clearing state" | "launch_and_read reinstalling" => {
            app.launch_and_read(&options).await.map(|_| ())
        }
        "clear_user_defaults" => app.clear_user_defaults(APP, &["k".into()]).await,
        "clear_app_data" => app.clear_app_data().await.map(|_| ()),
        "clear_app_data_with_launch" => app
            .clear_app_data_with_launch(&[], &Default::default())
            .await
            .map(|_| ()),
        "clear_app_data_reading" => app.clear_app_data_reading(APP).await.map(|_| ()),
        "reset_app_data_at" => app.reset_app_data_at("example://reset").await,
        "set_clipboard" => app.set_clipboard("x").await,
        "paste_text" => app
            .paste_text(Some("x"), &TypedAsk::default())
            .await
            .map(|_| ()),
        "add_media" => app.add_media(&["a.png".into()]).await,
        "set_location" => app.set_location(1.0, 2.0).await,
        "clear_location" => app.clear_location().await,
        "travel" => app.travel(&[(1.0, 2.0), (3.0, 4.0)], None).await,
        "set_animations_quiet" => app.set_animations_quiet(true).await,
        other => panic!("App::{other} reaches an action that asks and no row here drives it"),
    }
}

/// An app whose runner nobody serves: a refusal that came after the runner
/// was asked to stop the app would be the runner's failure instead.
fn app(control: impl DeviceControl + 'static) -> App {
    let mut runner = HttpRunnerClient::with_base("http://127.0.0.1:1");
    runner.set_session_id("s");
    runner.set_target_bundle_id(APP);
    App::new_with(Box::new(SimctlDriver::new(runner)), Box::new(control)).with_udid(DEVICE)
}

#[tokio::test]
async fn an_app_on_a_phone_is_left_as_it_was_by_a_refused_clear() {
    let mut refusals = 0;
    let ways = through_an_app();
    for way in &ways {
        for kind in [DeviceKind::PhysicalAndroid, DeviceKind::PhysicalIos] {
            let at = format!("{way} on {kind:?}");
            let shut = stand_in(kind, Consent::Missing);
            let refused = through(app(shut.control), way).await.expect_err(&at);
            assert_eq!(refused.cause, Cause::Flow, "{at}: {refused}");
            assert!(
                refused.message.contains("smix sim allow-destructive"),
                "{at}: {refused}"
            );
            assert_eq!(*shut.sent.lock().unwrap(), Vec::<String>::new(), "{at}");
            refusals += 1;
        }
    }
    assert_eq!(refusals, 2 * ways.len());
}

#[tokio::test]
async fn an_app_on_a_phone_opted_in_is_cleared() {
    let sent = [
        ("uninstall", "uninstall"),
        ("launch_fresh clearing state", "clear_app_sandbox"),
        ("launch_fresh reinstalling", "uninstall"),
        ("reset_app_data_at", "open_url"),
    ];
    for (way, what) in sent {
        let open = stand_in(DeviceKind::PhysicalAndroid, Consent::Given);
        let cleared = through(app(open.control), way).await;
        assert!(cleared.is_ok(), "{way}: {cleared:?}");
        let calls = open.sent.lock().unwrap().clone();
        assert!(calls.iter().any(|c| c == what), "{way}: {calls:?}");
    }
}

/// Allowed or not, what this kind of phone cannot do is refused before the
/// app is stopped for it.
#[tokio::test]
async fn an_iphone_opted_in_is_told_what_it_cannot_do_before_its_app_is_stopped() {
    for way in ["launch_fresh clearing state", "clear_app_data"] {
        let open = stand_in(DeviceKind::PhysicalIos, Consent::Given);
        let refused = through(app(open.control), way).await.expect_err(way);
        assert!(refused.message.contains("Instead:"), "{way}: {refused}");
        assert_eq!(*open.sent.lock().unwrap(), Vec::<String>::new(), "{way}");
    }
}

#[tokio::test]
async fn a_consent_taken_back_stops_the_next_action() {
    let (device, sent) = RecordingDevice::of(DeviceKind::PhysicalAndroid);
    let open = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let seen = Arc::clone(&open);
    let control = UserStateGuard::reading(Box::new(device), move |_| {
        if seen.load(Ordering::SeqCst) {
            Consent::Given
        } else {
            Consent::Missing
        }
    });
    let app = app(control);
    app.uninstall(APP).await.expect("allowed");
    open.store(false, Ordering::SeqCst);
    app.uninstall(APP).await.expect_err("taken back");
    assert_eq!(*sent.lock().unwrap(), ["uninstall"]);
}

#[tokio::test]
async fn a_consent_that_cannot_be_read_refuses_and_says_so() {
    let unread = stand_in(
        DeviceKind::PhysicalAndroid,
        Consent::Unread("torn page".into()),
    );
    let refused = through(app(unread.control), "uninstall")
        .await
        .expect_err("read nothing and went on");
    assert_eq!(refused.cause, Cause::Host, "{refused}");
    assert!(refused.message.contains("could not be read"), "{refused}");
    assert!(refused.message.contains("torn page"), "{refused}");
    assert_eq!(*unread.sent.lock().unwrap(), Vec::<String>::new());
}

/// The caller of an [`App`] wrapped nothing: the app asks all the same.
#[tokio::test]
async fn an_app_asks_whatever_control_it_was_given() {
    for replaced in [false, true] {
        let (device, sent) = RecordingDevice::of(DeviceKind::PhysicalAndroid);
        let app = if replaced {
            let (simulator, _) = RecordingDevice::new();
            app(simulator).with_device_control(Box::new(device))
        } else {
            app(device)
        };
        app.uninstall(APP).await.expect_err("no opt-in");
        app.set_clipboard("x").await.expect_err("no opt-in");
        assert_eq!(*sent.lock().unwrap(), Vec::<String>::new(), "{replaced}");
    }
}
