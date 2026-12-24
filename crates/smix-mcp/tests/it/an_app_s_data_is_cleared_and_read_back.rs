//! `smix_clear_app_data` on a simulator, against a stand-in runner and simctl:
//! the session stops the app, its folders go, what is left is read, and the
//! app is started again. A tool that did not find them empty never says so.

use super::a_fill_that_reads_other_text_is_an_error::{
    BUNDLE, UDID, answer, tool, unlaunched_answering,
};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::a_scope_keeps_every_tool_off_its_devices::held_by_somebody;
use super::plain_runner::{Answer, Asked};
use super::server::Server;
use serde_json::{Value, json};
use smix_lease::store::{LeaseDir, add_resource, set_holder};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::TempDir;

/// A server bound to a simulator whose app has data in `one`. simctl gives
/// that folder to the wipe and, asked again, the one `then` names, or none.
fn with_data(then: Option<&str>) -> (Server, Asked, TempDir) {
    with_data_starting(then, answer(json!({"ok": true})))
}

/// [`with_data`], whose session answers `start` when it is to start the app.
fn with_data_starting(then: Option<&str>, start: Answer) -> (Server, Asked, TempDir) {
    let ok = || answer(json!({"ok": true}));
    let (server, asked, machine) = unlaunched_answering(
        vec![],
        true,
        true,
        vec![
            ("/session/terminate-app", ok()),
            ("/session/launch-app", start),
        ],
    );
    let dir = machine.path();
    for data in ["one", "two"] {
        std::fs::create_dir_all(dir.join(data).join("Documents/kept")).expect("the app's data");
    }
    std::fs::rename(dir.join("xcrun"), dir.join("xcrun.base")).expect("the first stand-in");
    let at = dir.display();
    let second = match then {
        Some(data) => format!("printf '%s\\n' '{at}/{data}'"),
        None => "echo 'no such container' >&2; exit 1".into(),
    };
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n\
         'simctl get_app_container {UDID} {BUNDLE} data')\n\
         if [ -e '{at}/asked' ]; then {second}; \
         else : > '{at}/asked'; printf '%s\\n' '{at}/one'; fi ;;\n\
         'simctl spawn {UDID} defaults delete '*'/Library/Preferences/{BUNDLE}') ;;\n\
         'simctl spawn {UDID} defaults read '*'/Library/Preferences/{BUNDLE}')\n\
         echo \"Error: Domain '$6' not found.\" >&2; exit 1 ;;\n\
         *) exec '{at}/xcrun.base' \"$@\" ;;\n\
         esac\n"
    );
    std::fs::write(dir.join("xcrun"), script).expect("the stand-in");
    std::fs::set_permissions(dir.join("xcrun"), std::fs::Permissions::from_mode(0o755))
        .expect("runs");
    (server, asked, machine)
}

fn launch(server: &mut Server) {
    let (reply, _) = tool(server, 2, "smix_launch_app", json!({"bundleId": BUNDLE}));
    assert!(reply["result"].is_object(), "{reply}");
}

fn clear(server: &mut Server, id: u32, bundle: &str) -> Value {
    tool(
        server,
        id,
        "smix_clear_app_data",
        json!({"bundleId": bundle}),
    )
    .0
}

fn has_data(machine: &Path) -> bool {
    machine.join("one/Documents").exists()
}

/// The stops and starts the runner's session was asked, with the session.
fn through_the_session(asked: &Asked) -> Vec<(String, Value)> {
    let asked = asked.lock().expect("the log");
    asked
        .iter()
        .filter(|(path, _)| path.ends_with("-app"))
        .map(|(path, body)| (path.clone(), body["sessionId"].clone()))
        .collect()
}

#[test]
fn data_read_and_found_gone_is_cleared() {
    let (mut server, asked, machine) = with_data(Some("one"));
    launch(&mut server);
    let reply = clear(&mut server, 3, BUNDLE);
    assert!(!has_data(machine.path()), "{reply}");
    let result = &reply["result"];
    assert_eq!(result["structuredContent"]["verified"], true, "{reply}");
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(
        text.starts_with(&format!(
            "cleared the data of {BUNDLE}, then started it again"
        )),
        "{text}"
    );
    assert_eq!(
        through_the_session(&asked),
        [
            ("/session/terminate-app".to_string(), json!("S1")),
            ("/session/launch-app".to_string(), json!("S1")),
        ]
    );
}

#[test]
fn data_still_there_is_an_error_that_names_it() {
    let (mut server, _asked, machine) = with_data(Some("two"));
    launch(&mut server);
    let reply = clear(&mut server, 3, BUNDLE);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    let left = machine.path().join("two/Documents").display().to_string();
    assert!(said.contains(&left), "{reply}");
    let data = &reply["error"]["data"];
    assert_eq!(data["readOutcome"], "differs", "{reply}");
    assert_eq!(data["cause"], "device", "{reply}");
    assert_eq!(data["read"]["paths"], json!([left]), "{reply}");
}

#[test]
fn data_that_was_not_read_is_not_said_to_be_cleared() {
    let (mut server, _asked, _machine) = with_data(None);
    launch(&mut server);
    let reply = clear(&mut server, 3, BUNDLE);
    let result = &reply["result"];
    assert_eq!(result["structuredContent"]["verified"], false, "{reply}");
    let why = result["structuredContent"]["why"].as_str().unwrap_or("");
    assert!(why.starts_with("the read back failed: "), "{reply}");
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.starts_with("asked the device to clear"), "{text}");
    assert!(!text.contains("cleared"), "{text}");
}

#[test]
fn an_app_the_session_is_not_open_for_is_left_alone() {
    let (mut server, asked, machine) = with_data(Some("one"));
    let reply = clear(&mut server, 2, BUNDLE);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.contains("and none is open: call smix_launch_app"),
        "{reply}"
    );
    launch(&mut server);
    let reply = clear(&mut server, 3, "com.example.other");
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.contains(&format!("which is open for {BUNDLE}")),
        "{reply}"
    );
    assert!(has_data(machine.path()));
    assert_eq!(through_the_session(&asked), []);
}

/// `SMIX_UDID` binds a simulator without its lease, so the tool takes it.
#[test]
fn a_simulator_somebody_holds_is_not_cleared_until_they_have_gone() {
    let (mut server, asked, machine) = with_data(Some("one"));
    launch(&mut server);
    let leases = LeaseDir::at(machine.path().join("leases"));
    let session = StandIn::called("other-session", machine.path());
    let row = smix_lease::Resource::Recording {
        path: "screen.mov".into(),
        proc: session.proc.clone(),
    };
    add_resource(&leases, UDID, row).expect("record what it has open");
    set_holder(&leases, UDID, session.proc.clone()).expect("record the holder");
    let reply = clear(&mut server, 3, BUNDLE);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.contains(&format!("pid {}", session.proc.pid)),
        "{reply}"
    );
    assert!(said.contains("smix lease status"), "{reply}");
    assert!(!said.contains("take-over"), "{reply}");
    assert!(has_data(machine.path()));
    assert_eq!(through_the_session(&asked), []);
}

/// A scope somebody acquired covers the device, whoever its lease says.
#[test]
fn a_device_in_somebody_s_scope_is_not_cleared() {
    let (mut server, asked, machine) = with_data(Some("one"));
    launch(&mut server);
    let session = StandIn::called("other-session", machine.path());
    held_by_somebody(machine.path(), UDID, &session);
    let reply = clear(&mut server, 3, BUNDLE);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.contains("in scope theirs, which somebody holds"),
        "{reply}"
    );
    assert!(has_data(machine.path()));
    assert_eq!(through_the_session(&asked), []);
}

/// The data went and the session could not start the app again: both are
/// said, and what was read of the data in between.
#[test]
fn a_start_that_failed_after_the_clear_says_first_what_became_of_the_data() {
    let mut walked = 0;
    for (then, left) in [
        (Some("one"), "nothing of it was left on disk"),
        (Some("two"), "still on disk: "),
        (None, "could not be read"),
    ] {
        let refused = answer(json!({"ok": false}));
        let (mut server, _asked, machine) = with_data_starting(then, refused);
        launch(&mut server);
        let reply = clear(&mut server, 3, BUNDLE);
        assert!(!has_data(machine.path()), "{reply}");
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(
            said.starts_with(&format!("FAIL [DRIVER_ERROR]: the data of {BUNDLE} ")),
            "{reply}"
        );
        let not_started = said.find("the app was not started again: ");
        let left = said.find(left);
        assert!(left.is_some() && left < not_started, "{reply}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}
