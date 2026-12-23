//! The MCP server reports the runner's reading through JSON-RPC.

use super::bound_runner::{landed_on, node};
use super::plain_runner::{Answer, Asked, runner};
use super::server::Server;
use serde_json::{Value, json};
use smix_runner_wire::typed::{FocusNotJudged, TypedRead};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::TempDir;

pub(super) const UDID: &str = "00000000-0000-4000-8000-0000000005F5";
pub(super) const BUNDLE: &str = "com.example.fill";
const INPUT: &str = "5551234";
pub(super) const HELD: &str = "555-1234";
const NO_VALUE: &str = "the field has no value the runner can read";
const OLDER: &str = "the runner on this port is older than this smix: replace it with \
     `smix runner down --device <device>`, then `smix runner up --device <device> --app <bundle-id>` \
     (with `--platform android` for an Android device that is not registered)";

/// A simulator whose launchd lists the app after a launch where `listed`,
/// and lists another app where not; every call is logged to `xcrun.log`.
fn fake_simulator(machine: &Path, listed: bool) {
    let device = serde_json::from_value(json!({
        "deviceName": "mcp-fill", "kind": "simulator", "udid": UDID,
        "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    smix_simctl::registry::SimRegistry::register(&machine.join("devices"), "mcp-fill", device)
        .expect("register in the test's machine directory");
    let xcrun = machine.join("xcrun");
    // the app has a process from its launch until it is stopped, and with
    // `listed` false none comes up; PATH holds only this directory, so the
    // script uses nothing but the shell
    let up = machine.join("up").display().to_string();
    let called = machine.join("xcrun.log").display().to_string();
    let launched = if listed { "up" } else { "down" };
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{called}'\ncase \"$*\" in\n\
         'simctl terminate {UDID} {BUNDLE}') echo down > '{up}' ;;\n\
         'simctl launch {UDID} {BUNDLE}'*) echo {launched} > '{up}'; \
         printf '%s\\n' '{BUNDLE}: 123' ;;\n\
         'simctl spawn {UDID} launchctl list') s=; [ -e '{up}' ] && read s < '{up}'; \
         if [ \"$s\" = up ]; then app={BUNDLE}; else app=com.example.other; fi; \
         printf '%s\\n' \"123 0 UIKitApplication:$app[test]\" ;;\n\
         'simctl openurl {UDID} '*) ;;\n\
         'simctl list devices -j') printf '%s\\n' '{{\"devices\":{{}}}}' ;;\n\
         *) printf 'unexpected xcrun: %s\\n' \"$*\" >&2; exit 1 ;;\n\
         esac\n"
    );
    std::fs::write(&xcrun, script).expect("write fake xcrun");
    std::fs::set_permissions(xcrun, std::fs::Permissions::from_mode(0o755))
        .expect("make the stand-in executable");
}

pub(super) fn tool(server: &mut Server, id: u32, name: &str, arguments: Value) -> (Value, String) {
    let (reply, wire) = server.call_wire(json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": name, "arguments": arguments }
    }));
    assert_eq!(reply["id"], id, "{reply}");
    (reply, wire)
}

pub(super) fn answer(body: Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

fn target(named: bool) -> Value {
    if named {
        json!({"id":"phone"})
    } else {
        json!({"role":"textField"})
    }
}

fn key_count(wire: &str, key: &str) -> usize {
    wire.matches(&format!("\"{key}\"")).count()
}

/// A server bound to a simulator whose screen holds one text field, the
/// session open, and the runner's log. The machine directory lives as long
/// as the server needs it.
pub(super) fn serving(fills: Vec<Answer>, named: bool) -> (Server, Asked, TempDir) {
    let (mut server, asked, machine) = unlaunched(fills, named, true);
    let (launch, _) = tool(
        &mut server,
        2,
        "smix_launch_app",
        json!({"bundleId": BUNDLE}),
    );
    assert_eq!(
        launch["result"]["structuredContent"]["verified"], true,
        "{launch}"
    );
    (server, asked, machine)
}

/// [`serving`] before its launch, on a simulator that lists the app after
/// one where `listed`.
pub(super) fn unlaunched(
    fills: Vec<Answer>,
    named: bool,
    listed: bool,
) -> (Server, Asked, TempDir) {
    unlaunched_answering(fills, named, listed, vec![])
}

/// [`unlaunched`] on a runner that also answers the paths of `more`.
pub(super) fn unlaunched_answering(
    fills: Vec<Answer>,
    named: bool,
    listed: bool,
    more: Vec<(&'static str, Answer)>,
) -> (Server, Asked, TempDir) {
    let field = node("textField", named.then_some("phone"), 100.0, vec![]);
    let tree = node("application", None, 0.0, vec![field]);
    let mut paths = vec![
        (
            "/health",
            answer(json!({"ok":true,"runnerVersion":env!("CARGO_PKG_VERSION")})),
        ),
        (
            "/session/open",
            answer(json!({"sessionId":"S1","activatedOnce":true})),
        ),
        (
            "/app/launched",
            answer(json!({"seen": "running-foreground"})),
        ),
        ("/tree", answer(serde_json::to_value(tree).expect("tree"))),
        ("/tap-at-norm-coord", landed_on("phone")),
        ("/find", answer(json!({"found":true}))),
    ];
    // the answers of one path are given in order
    paths.extend(fills.into_iter().map(|fill| ("/fill", fill)));
    paths.extend(more);
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", "unexpected route"));
    let machine = tempfile::tempdir().expect("test machine directory");
    fake_simulator(machine.path(), listed);
    let stderr = machine.path().join("stderr");
    let mut server = Server::from_command(
        Server::command()
            .env_clear()
            .env("ANDROID_ADB_SERVER_PORT", "1")
            .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
            .env("PATH", machine.path())
            .env("HOME", machine.path())
            .env("SMIX_MACHINE_DIR", machine.path())
            .env("SMIX_UDID", UDID)
            .env("SMIX_RUNNER_PORT", port.to_string())
            .current_dir(machine.path())
            .stderr(std::fs::File::create(&stderr).expect("capture MCP stderr")),
    );
    server.initialize();
    (server, asked, machine)
}

pub(super) fn filled(
    body: Value,
    mut arguments: Value,
    named: bool,
) -> (Value, Value, String, String) {
    let (mut server, asked, machine) = serving(vec![answer(body)], named);
    arguments["target"] = target(named);
    arguments["text"] = json!(INPUT);
    let (reply, wire) = tool(&mut server, 3, "smix_fill", arguments);
    drop(server);
    let stderr = std::fs::read_to_string(machine.path().join("stderr")).expect("read MCP stderr");
    let log = asked.lock().expect("runner requests");
    let requests: Vec<_> = log.iter().filter(|(path, _)| path == "/fill").collect();
    assert_eq!(requests.len(), 1, "{reply}; {log:?}");
    (reply, requests[0].1.clone(), wire, stderr)
}

pub(super) fn result(reply: &Value) -> &Value {
    let result = &reply["result"]["structuredContent"];
    assert!(
        result.is_object() && reply.get("error").is_none(),
        "{reply}"
    );
    result
}

pub(super) fn error(reply: &Value) -> &Value {
    let error = &reply["error"];
    assert_eq!(error["code"], -32603, "{reply}");
    assert!(reply.get("result").is_none(), "{reply}");
    error
}

pub(super) fn message(error: &Value) -> &str {
    error["message"].as_str().expect("JSON-RPC error message")
}

fn matched() -> Value {
    json!({
        "ok":true,"readOutcome":"matched","beforeLength":0,"heldLength":7,
        "typedLength":7,"masked":false,"identifiedBy":"identifier","focusJudged":"in"
    })
}

pub(super) fn differs(held: &str, masked: bool) -> Value {
    json!({
        "ok":false,"error":"text_did_not_land","readOutcome":"differs","beforeLength":0,
        "heldLength":held.len(),"heldText":held,"typedLength":7,"masked":masked,
        "identifiedBy":"identifier","focusJudged":"in"
    })
}

fn no_value() -> Value {
    json!({"ok":true,"readOutcome":"unread","unreadBecause":"no_value"})
}

#[test]
fn a_matching_read_answers_with_the_reading() {
    let (reply, ..) = filled(matched(), json!({}), true);
    let fields = result(&reply);
    assert_eq!(fields["readOutcome"], "matched");
    assert_eq!(fields["verified"], true);
    assert_eq!(fields["before"], json!({"chars":0,"masked":false}));
    assert_eq!(fields["after"], json!({"chars":7,"masked":false}));
    assert_eq!(fields["identifiedBy"], "identifier");
}

#[test]
fn other_text_is_a_json_rpc_error_with_what_the_field_read() {
    let (reply, ..) = filled(differs(HELD, false), json!({}), true);
    let error = error(&reply);
    let data = &error["data"];
    assert_eq!(data["ok"], false, "{reply}");
    assert_eq!(data["cause"], "app", "{reply}");
    assert_eq!(data["code"], "ASSERTION_FAILED", "{reply}");
    assert_eq!(data["readOutcome"], "differs", "{reply}");
    assert_eq!(data["verb"], "smix_fill", "{reply}");
    assert_eq!(data["read"], HELD, "{reply}");
    assert_eq!(data["after"], json!({"chars":8,"masked":false}), "{reply}");
    assert_eq!(message(error).matches(INPUT).count(), 0, "{reply}");
    assert_eq!(message(error).matches(HELD).count(), 1, "{reply}");
}

#[test]
fn a_masked_field_gives_only_the_length_of_the_read() {
    let (reply, _, wire, stderr) = filled(differs(HELD, true), json!({}), true);
    let data = &error(&reply)["data"];
    assert_eq!(data["read"], json!({"chars":8}), "{reply}");
    assert_eq!(data["after"], json!({"chars":8,"masked":true}), "{reply}");
    assert!(!wire.contains(HELD), "{wire}");
    assert!(!stderr.contains(HELD), "{stderr}");
}

#[test]
fn a_declared_secret_stays_hidden_even_if_the_runner_sends_it() {
    for held in [HELD, "another-value"] {
        let (reply, request, wire, stderr) = filled(
            differs(held, false),
            json!({"secret":true, "reads":held}),
            true,
        );
        assert_eq!(request["secret"], true);
        let data = &error(&reply)["data"];
        assert_eq!(data["read"], json!({"chars": held.len()}), "{reply}");
        for output in [wire, stderr] {
            assert!(!output.contains(held), "{output}");
            assert!(!output.contains(INPUT), "{output}");
        }
    }

    let (reply, ..) = filled(differs(HELD, false), json!({}), true);
    let error = error(&reply);
    assert_eq!(message(error).matches(HELD).count(), 1, "{reply}");
    assert_eq!(error["data"]["read"], HELD, "{reply}");
}

#[test]
fn an_unread_field_answers_and_only_a_changing_field_has_last_reads() {
    let (reply, request, wire, _) = filled(no_value(), json!({"reads":HELD}), true);
    let fields = result(&reply);
    assert_eq!(fields["verified"], false, "{reply}");
    assert_eq!(fields["readOutcome"], "unread", "{reply}");
    assert!(fields.get("lastReads").is_none(), "{reply}");
    assert_eq!(key_count(&wire, "lastReads"), 0, "{wire}");
    assert_eq!(request["reads"], HELD);

    let (reply, _, wire, _) = filled(
        json!({
            "ok":true,"readOutcome":"unread","unreadBecause":"still_changing",
            "previousText":"ab","previousLength":2,"heldText":"abc","heldLength":3
        }),
        json!({}),
        true,
    );
    let fields = result(&reply);
    assert_eq!(fields["readOutcome"], "unread", "{reply}");
    assert_eq!(fields["lastReads"], json!(["ab", "abc"]), "{reply}");
    assert_eq!(key_count(&wire, "lastReads"), 1, "{wire}");
}

#[test]
fn the_missing_focus_judgment_is_reported_with_each_read_outcome() {
    let mut checked = 0;
    for (wire, why, named) in [
        (Some("noFocusSeen"), FocusNotJudged::NoFocusSeen, true),
        (Some("tappedNotSeen"), FocusNotJudged::TappedNotSeen, true),
        // a field with no name is named by its place
        (None, FocusNotJudged::NoPositiveWord, false),
    ] {
        let selector = serde_json::from_value(target(named)).expect("target");
        let note = TypedRead::unread(NO_VALUE)
            .with_focus_not_judged(why, &smix_selector::describe_selector(&selector))
            .focus_sentence()
            .expect("focus sentence");
        for mut body in [no_value(), matched(), differs(HELD, false)] {
            let outcome = body["readOutcome"].clone();
            match wire {
                Some(wire) => body["focusJudged"] = json!(wire),
                None => drop(body.as_object_mut().expect("a body").remove("focusJudged")),
            }
            let (reply, request, transcript, _) = filled(body, json!({}), named);
            assert_eq!(
                request["tapped"].get("identifier").is_some(),
                named,
                "{request}"
            );
            assert!(request["tapped"]["point"].is_array(), "{request}");
            let fields = if outcome != "unread" {
                // nothing the field reads is the target's without a judgement,
                // and this smix's runner refuses at either word or says one
                let fields = result(&reply);
                let why = format!("{note}; the keys may have been sent; {OLDER}");
                assert_eq!(fields["readOutcome"], "unread", "{reply}");
                assert_eq!(fields["verified"], false, "{reply}");
                assert_eq!(fields["why"], why, "{reply}");
                assert_eq!(fields["warning"], why, "{reply}");
                fields
            } else {
                let fields = result(&reply);
                assert_eq!(fields["verified"], false, "{reply}");
                assert_eq!(fields["why"], format!("{note}; {NO_VALUE}"), "{reply}");
                fields
            };
            match wire {
                Some(word) => assert_eq!(fields["focusJudged"], word, "{reply}"),
                None => assert!(fields.get("focusJudged").is_none(), "{reply}"),
            }
            let words = usize::from(wire.is_some());
            assert_eq!(key_count(&transcript, "focusJudged"), words, "{transcript}");
            checked += 1;
        }
    }
    assert_eq!(checked, 9);

    let mut unread = no_value();
    unread["focusJudged"] = json!("in");
    let (reply, _, transcript, _) = filled(unread, json!({}), true);
    let fields = result(&reply);
    assert_eq!(fields["why"], NO_VALUE, "{reply}");
    assert_eq!(fields["focusJudged"], "in", "{reply}");
    assert_eq!(key_count(&transcript, "focusJudged"), 1, "{transcript}");
}

#[test]
fn a_failed_clear_says_what_remains_or_that_it_could_not_read_it() {
    let field_not_empty = json!({
        "ok": false, "error": "field_not_empty", "beforeLength": 8, "clears": 2,
        "remainsLength": 8, "remainsText": HELD, "masked": false
    });
    let (reply, ..) = filled(field_not_empty, json!({}), true);
    let data = &error(&reply)["data"];
    assert_eq!(
        data["after"],
        json!({ "chars": 8, "masked": false }),
        "{reply}"
    );
    assert_eq!(data["read"], HELD, "{reply}");
    assert!(
        message(error(&reply)).contains("nothing was typed"),
        "{reply}"
    );

    let not_read = json!({
        "ok": false, "error": "field_not_empty", "beforeLength": 8,
        "unreadBecause": "read_failed", "clears": 2, "masked": false
    });
    let (reply, ..) = filled(not_read, json!({}), true);
    let data = &error(&reply)["data"];
    assert_eq!(data.get("after"), Some(&Value::Null), "{reply}");
    assert!(data.get("read").is_none(), "{reply}");
}
