//! An opt-in, a registration and taking a device from the session that holds
//! it are given by a person at the command line. No tool of this server gives
//! one, takes an argument that would, or tells its caller how to end another
//! session's run.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_registered_phone::{PHONE, bound_to};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::an_android_device_of_another_session_is_not_taken::{OURS, adb, machine, serve};
use serde_json::json;
use smix_lease::store::{LeaseDir, lease_path, set_holder};

#[test]
fn the_server_s_source_gives_no_opt_in_and_takes_no_device_over() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = super::source_tree::files(&src_dir, "rs");
    assert_eq!(files.len(), 29, "source files read");
    let code: String = files
        .iter()
        .map(|(_, text)| text.split("#[cfg(test)]").next().expect("the first part"))
        .map(super::tool_bodies::code_only)
        .collect::<String>()
        .split_whitespace()
        .collect();
    for gives in [
        "allow_destructive",
        "revoke_destructive",
        "set_destructive",
        "SimRegistry::register",
        ".register(",
        "takeOver",
        "set_aside",
        "store::remove",
    ] {
        assert_eq!(code.matches(gives).count(), 0, "{gives}");
    }
    for (said, whole) in [
        ("take_over", "take_over:false,"),
        ("down_with(", "down_with(&udid,false)"),
    ] {
        assert_eq!(code.matches(said).count(), 1, "{said}");
        assert_eq!(code.matches(whole).count(), 1, "{whole}");
    }
    let texts: usize = files
        .iter()
        .map(|(_, text)| text.matches("--take-over").count())
        .sum();
    assert_eq!(texts, 0, "--take-over in the source");
}

#[test]
fn no_tool_and_no_argument_is_for_a_person_s_consent() {
    let listed = super::server::Server::initialized().listed();
    assert_eq!(listed.len(), 25);
    let mut arguments = 0;
    for tool in &listed {
        let name = tool["name"].as_str().expect("a name");
        for word in [
            "allow",
            "revoke",
            "register",
            "opt_in",
            "take_over",
            "set_aside",
        ] {
            assert!(!name.contains(word), "{name}");
        }
        // an app's data is what this one clears, not a device's record
        assert!(
            !name.contains("clear") || name == "smix_clear_app_data",
            "{name}"
        );
        let Some(given) = tool["inputSchema"]["properties"].as_object() else {
            continue;
        };
        for argument in given.keys() {
            assert!(
                !["takeOver", "force", "allowDestructive"].contains(&argument.as_str()),
                "{name} takes {argument}"
            );
            arguments += 1;
        }
    }
    assert!(arguments >= 40, "arguments read: {arguments}");
}

/// The other session is a process of its own, and its run is its owner's to
/// end: a refusal names it and what is left to do, and no way to end it.
#[test]
fn a_refused_tool_names_the_session_that_holds_the_device_and_no_way_to_end_it() {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), &format!("{OURS} tcp:{port} tcp:28080\n"));
    let session = StandIn::called("other-session", machine.path());
    set_holder(&leases, OURS, session.proc.clone()).expect("record the holder");
    let mut server = serve(machine.path(), Some(OURS), port);
    let mut calls = vec![
        (
            "smix_use",
            json!({"udid": OURS, "bundleId": "com.example.app"}),
        ),
        ("smix_tree", json!({})),
        (
            "smix_clear_app_data",
            json!({"bundleId": "com.example.app"}),
        ),
        ("smix_hide_keyboard", json!({})),
        ("smix_double_tap", json!({"id": "go"})),
        ("smix_open_url", json!({"url": "https://example.com"})),
        ("smix_release", json!({})),
    ];
    let mut refused = 0;
    for (id, (name, arguments)) in (2..).zip(calls.drain(..)) {
        let (reply, _) = tool(&mut server, id, name, arguments);
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(!said.contains("take-over"), "{name}: {said}");
        let who = format!("pid {}: {}", session.proc.pid, session.proc.cmd);
        assert!(said.contains(&who), "{name}: {reply}");
        for part in [
            session.proc.started_at.as_str(),
            "ask whoever runs it",
            "another device",
        ] {
            assert!(said.contains(part), "{name}, {part}: {said}");
        }
        refused += 1;
    }
    assert_eq!(refused, 7);
    assert!(session.runs());
}

/// Whose device it is could not be read: nothing is said of taking it over
/// either. A phone, as an emulator's ledger is read by the check before.
#[test]
fn a_tool_refused_for_a_ledger_that_does_not_read_is_told_no_way_around_it() {
    let (mut server, machine) = bound_to("mcp-phone");
    let ledger = lease_path(&LeaseDir::at(machine.path().join("leases")), PHONE);
    let ledger = ledger.expect("a ledger's path");
    std::fs::create_dir_all(ledger.parent().expect("a directory")).expect("the ledgers");
    std::fs::write(ledger, "not a ledger").expect("the ledger");
    let (reply, _) = tool(&mut server, 2, "smix_tree", json!({}));
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("cannot tell who holds"), "{reply}");
    assert!(!said.contains("take-over"), "{said}");
    // no tool clears a record: what is left to this caller is asking
    assert!(!said.contains("delete"), "{said}");
    let ask = said.find("ask them first").expect("whose decision it is");
    let command = said.find("smix lease clear").expect("the command");
    assert!(ask < command, "{said}");
}

/// Registering a phone is its owner's answer to being driven. The refusal
/// names the command, so it says first whose decision that is.
#[test]
fn a_phone_nobody_registered_is_said_to_be_its_owner_s_to_register() {
    let mut server = super::server::Server::initialized();
    let mut refused = 0;
    // a serial, an iPhone's id, and a name no registry has
    for (id, name) in [
        (2, "R5CT0000NONE"),
        (3, "00008150-000000000000C1C1"),
        (4, "somebody-s-phone"),
    ] {
        let arguments = json!({"udid": name, "bundleId": "com.example.app"});
        let (reply, _) = tool(&mut server, id, "smix_use", arguments);
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        let owner = said.find("is for the phone's owner to decide: ask them first");
        let command = said.find("smix sim register");
        assert!(command.is_some(), "{reply}");
        assert!(owner.is_some() && owner < command, "{said}");
        refused += 1;
    }
    assert_eq!(refused, 3);
}
