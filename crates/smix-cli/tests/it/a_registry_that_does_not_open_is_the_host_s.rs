//! A device registry that does not open holds no name, and a command that
//! names a device then fails for this machine and not for the caller's
//! naming: the failure names the registry and why, and nothing is sent.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;

const PHONE: &str = "FAKEPHONE01";

/// A host with one phone registered and opted in, whose registry was then
/// written over.
fn torn(tag: &str) -> Host {
    let host = Host::with_adb(
        tag,
        &format!("devices*) echo 'List of devices attached'; echo '{PHONE}\tdevice'; exit 0;;"),
    );
    host.xcrun("");
    for line in [
        [
            "sim",
            "register",
            "made-up",
            "--device",
            PHONE,
            "--kind",
            "physical-android",
        ]
        .as_slice(),
        &["sim", "allow-destructive", "--device", PHONE],
    ] {
        let out = host.run(line);
        assert!(out.status.success(), "{line:?}: {}", text(&out));
    }
    let book = host.machine.join("devices");
    std::fs::remove_dir_all(book.join("kv")).expect("the store was there");
    std::fs::write(book.join("sims.json"), "{ not json").expect("written over");
    host
}

#[test]
fn a_device_named_while_the_registry_is_torn_is_the_host_s_failure() {
    let host = torn("registry-torn");
    let flow = host.at("wipe.yaml");
    std::fs::write(&flow, format!("appId: {APP}\n---\n- clearState\n")).expect("a flow file");
    let before = host.asked().len();
    let commands: [&[&str]; 6] = [
        &["run", &flow, "--runner-port", "1"],
        &["sim", "clear-data", "--app", APP],
        &["sim", "uninstall", "--app", APP],
        &["sim", "erase"],
        &["sim", "keychain-reset"],
        &["sim", "terminate", "--app", APP],
    ];
    let mut judged = 0;
    for command in commands {
        for device in ["made-up", PHONE] {
            let mut line = command.to_vec();
            line.extend(["--device", device, "--json"]);
            let out = host.run(&line);
            let said = object(&out, command[0]);
            let at = format!("{line:?}: {}", text(&out));
            assert_eq!(out.status.code(), Some(1), "{at}");
            assert_eq!(said["ok"], false, "{at}");
            assert_eq!(said["cause"], "host", "{at}");
            let said = said.to_string();
            let book = host.machine.join("devices");
            assert!(said.contains(&book.display().to_string()), "{at}");
            assert!(said.contains("could not be read"), "{at}");
            assert!(!said.contains("sim register"), "{at}");
            judged += 1;
        }
    }
    assert_eq!(judged, 12);
    let sent: Vec<String> = host.asked()[before..]
        .iter()
        .filter(|call| call.contains(PHONE))
        .cloned()
        .collect();
    assert_eq!(sent, Vec::<String>::new());
}

#[test]
fn a_name_the_registry_does_not_hold_stays_the_caller_s() {
    let host = Host::with_adb("registry-opens", "devices*) exit 0;;");
    let args = [
        "sim",
        "clear-data",
        "--app",
        APP,
        "--device",
        "nobody",
        "--json",
    ];
    let out = host.run(&args);
    assert_eq!(
        object(&out, "sim clear-data")["cause"],
        "flow",
        "{}",
        text(&out)
    );
}

#[test]
fn an_emulator_is_driven_whatever_the_registry_says() {
    use super::every_command_answers_in_json::EMULATOR;
    let host = torn("registry-torn-emulator");
    host.run(&["sim", "clear-data", "--device", EMULATOR, "--app", APP]);
    let asked = host.asked();
    let cleared = |c: &String| c.contains("pm clear") && c.contains(EMULATOR);
    assert!(asked.iter().any(cleared), "{asked:?}");
}
