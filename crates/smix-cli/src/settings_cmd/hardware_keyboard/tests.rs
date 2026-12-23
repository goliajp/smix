use super::*;

#[test]
fn only_an_iphone_or_ipad_simulator_takes_a_keyboard() {
    let rt = |os: &str| format!("com.apple.CoreSimulator.SimRuntime.{os}-27-2");
    assert_eq!(refused_on("U", Some(&rt("iOS"))), None);
    let mut refused = 0;
    for (os, kind) in [
        ("watchOS", "an Apple Watch simulator"),
        ("tvOS", "an Apple TV simulator"),
        ("xrOS", "an Apple Vision Pro simulator"),
        ("carOS", "not an iPhone or iPad simulator"),
    ] {
        assert_eq!(
            refused_on("U", Some(&rt(os))),
            Some(format!(
                "hardware-keyboard: U is {kind}; connecting a hardware keyboard is measured \
                 on iPhone and iPad simulators only, and smix sets it nowhere else"
            )),
            "{os}"
        );
        refused += 1;
    }
    assert_eq!(refused, 4);
    let unlisted = refused_on("U", None).expect("a device with no runtime is refused");
    assert!(
        unlisted.contains("not a simulator simctl lists"),
        "{unlisted}"
    );
}

#[test]
fn it_is_the_one_setting_that_is_not_a_default() {
    let kept_out: Vec<Key> = Key::ALL
        .into_iter()
        .filter(|key| not_a_default(*key).is_some())
        .collect();
    assert_eq!(kept_out, [Key::HardwareKeyboard]);
}

fn state(keyboard: &str) -> KeyboardState {
    serde_json::from_value(serde_json::json!({
        "hardwareKeyboard": keyboard, "device": "simulator", "udid": "U",
        "focused": null, "focusRead": false,
    }))
    .expect("a keyboard state")
}

#[test]
fn a_runner_that_answers_says_connected_or_not() {
    let answered = |keyboard| connected("U", Asked::Runner(22087, Ok(Some(state(keyboard)))));
    assert_eq!(answered("connected"), Ok(true));
    assert_eq!(answered("not-connected"), Ok(false));
}

/// A runner that does not answer: nothing listens on the port asked.
async fn unanswered() -> (u16, RunnerTransportError) {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.local_addr().expect("addr").port()
    };
    let e = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"))
        .keyboard_state(Focus::Skip)
        .await
        .expect_err("nothing listens there");
    (port, e)
}

#[tokio::test]
async fn each_way_the_keyboard_is_not_known_has_its_own_sentence() {
    let unknown = |asked| connected("U", asked).expect_err("unknown is not off");
    let no_runner = unknown(Asked::NoRunner);
    assert!(
        no_runner.starts_with("no runner is recorded for U, and a connected keyboard is read"),
        "{no_runner}"
    );
    assert!(
        no_runner.contains("`smix runner up --device U --app <bundle-id>`"),
        "{no_runner}"
    );

    let (port, e) = unanswered().await;
    let no_answer = unknown(Asked::Runner(port, Err(e)));
    assert_eq!(
        no_answer,
        format!(
            "the runner recorded on port {port} could not be reached, so whether a hardware \
             keyboard is connected was not read"
        )
    );

    let no_route = unknown(Asked::Runner(22087, Ok(None)));
    assert!(
        no_route.starts_with(
            "the runner recorded for U on port 22087 has no keyboard state to report: it \
             serves no /keyboard-state route"
        ),
        "{no_route}"
    );

    let unreadable = RunnerTransportError::NonSuccessStatus {
        endpoint: "/keyboard-state".into(),
        status: 500,
        body: r#"{"error":"keyboard_state_unreadable","ok":false,"saw":"no such symbol"}"#.into(),
    };
    let unreadable = unknown(Asked::Runner(22087, Err(unreadable)));
    assert_eq!(
        unreadable,
        "the runner on port 22087 could not read the keyboard's state on the device: no \
         such symbol"
    );

    let lookup = unknown(Asked::Unrecorded("the ledger is not json".into()));
    assert_eq!(
        lookup,
        "whether a runner is recorded for U could not be looked up: the ledger is not json"
    );

    let all = [no_runner, no_answer, no_route, unreadable, lookup];
    let distinct: std::collections::BTreeSet<&String> = all.iter().collect();
    assert_eq!(distinct.len(), 5);
}

/// Another 500 is the runner not answering the question, in its words.
#[test]
fn a_500_that_is_not_the_route_s_own_is_not_read_as_one() {
    let other = RunnerTransportError::NonSuccessStatus {
        endpoint: "/keyboard-state".into(),
        status: 500,
        body: r#"{"error":"request_context_lost","saw":"elsewhere"}"#.into(),
    };
    let said = connected("U", Asked::Runner(22087, Err(other))).expect_err("unknown");
    assert!(
        said.starts_with("the runner recorded for U on port 22087 answered with an error: "),
        "{said}"
    );
}

/// A runner that took the read and never answered gave no error: the
/// sentence says how long it was waited for, over how many tries.
#[test]
fn a_runner_that_never_answered_is_not_said_to_have_answered() {
    let never = RunnerTransportError::NoAnswerWithin {
        endpoint: "/keyboard-state".into(),
        tries: 3,
        each: std::time::Duration::from_secs(51),
    };
    let said = connected("U", Asked::Runner(22087, Err(never))).expect_err("unknown");
    assert_eq!(
        said,
        "the runner recorded for U on port 22087 took the /keyboard-state request and did not \
         answer within 153 s (3 tries of 51 s); the runner may be waiting on the app under test, \
         for example on a main thread kept busy; look at the screen (`smix sim screenshot \
         --device <device> <out.png>`) and at the app's own log before reading again"
    );
}

#[test]
fn it_is_on_or_off_on_ios_and_refused_by_name_on_android() {
    use crate::settings_cmd::key::{Platform, Value};
    let key = Key::named("hardware-keyboard").expect("a setting of that name");
    assert_eq!(key, Key::HardwareKeyboard);
    assert_eq!(key.parse("on", Platform::Ios), Ok(Value::Bool(true)));
    assert_eq!(key.parse("off", Platform::Ios), Ok(Value::Bool(false)));
    assert!(key.parse("connected", Platform::Ios).is_err());
    assert_eq!(key.missing_on(Platform::Ios), None);
    assert_eq!(key.missing_on(Platform::Android), Some(NOT_ON_ANDROID));
}

#[test]
fn a_change_that_no_runner_read_says_so_and_one_read_otherwise_says_what_it_read() {
    use crate::settings_cmd::key::Value;
    use crate::settings_cmd::read_back::{Look, miss_of};
    let missed_words = |key, want: &Value, read: Option<&Value>, keyboard: &KeyboardRead, ended| {
        let look = Look { read, keyboard };
        miss_of(key, want, &look, Some(&look), ended).map(|miss| miss.why().to_owned())
    };
    const BOUND: crate::outcome::looked::Ended = crate::outcome::looked::Ended::Bound;
    let on = Value::Bool(true);
    let why = connected("U", Asked::NoRunner).expect_err("unknown");
    let unread = KeyboardRead {
        unread: Some(why.clone()),
        ..Default::default()
    };
    let read = KeyboardRead::default();
    assert_eq!(
        missed_words(Key::HardwareKeyboard, &on, None, &unread, BOUND),
        Some(format!(
            "hardware-keyboard was set to on and was not read back: {why}"
        ))
    );
    assert_eq!(
        missed_words(
            Key::HardwareKeyboard,
            &on,
            Some(&Value::Bool(false)),
            &read,
            BOUND
        ),
        Some(crate::outcome::looked::for_the_bound(
            "hardware-keyboard was set to on and reads off,"
        ))
    );
    assert_eq!(
        missed_words(Key::HardwareKeyboard, &on, Some(&on), &read, BOUND),
        None
    );
    assert_eq!(
        missed_words(Key::BoldText, &on, None, &unread, BOUND),
        Some("bold-text was set to on and reads nothing".to_string())
    );
}

mod what_is_read;
