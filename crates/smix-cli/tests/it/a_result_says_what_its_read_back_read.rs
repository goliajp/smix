//! A command that reads back a setting it wrote itself says where it read
//! it, in `after.read`.
//!
//! `sim orientation` on an iPhone or iPad answered `verified: true` from
//! the orientation the runner had just set, and a page that supports
//! portrait only stayed in portrait: the answer did not say that what was
//! read was the runner's own value and not the app. It now says so, and
//! reads the app's frame once more beside it.

use super::a_changed_state_is_read_back::changes::{ALL, Readback};
use super::a_changed_state_is_read_back::read_from::ReadFrom;
use super::a_device_change_is_read_back::Host;
use super::a_device_setting_is_read_back::result_with;
use super::a_later_look_reads_what_a_command_set::{changed, emulator_settings};
use super::a_scope_is_taken_in_turn::machine;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok, result_of, window};
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::runner;
use serde_json::{Value, json as value};

/// The family: every command of the table that reads back a setting it
/// wrote, with the word it says.
fn family() -> Vec<(&'static str, ReadFrom)> {
    ALL.iter()
        .filter_map(|row| match row.readback {
            Readback::ReadAt(from) => Some((row.verb, from)),
            Readback::Read | Readback::Unread(_) | Readback::InPart(_) => None,
        })
        .collect()
}

#[test]
fn seven_commands_read_back_a_setting_they_wrote_and_every_word_is_used() {
    let family = family();
    assert_eq!(family.len(), 7, "{family:?}");
    for from in ReadFrom::ALL {
        assert!(
            family.iter().any(|(_, f)| *f == from),
            "no command says `{}`: {family:?}",
            from.word()
        );
    }
}

/// `sim orientation landscape` on a simulator that does not fold, whose
/// runner reads the device turned as asked and the app's frame as `frame`
/// (`w`, `h`).
fn turned_with_the_app_at(tag: &str, w: f64, h: f64) -> Value {
    let host = Host::new(tag);
    host.xcrun(&format!(
        "devicectl*displays*) \
         echo '{{\"result\":{{\"displays\":[{{\"displayId\":1,\"primary\":true}}]}}}}'; exit 0;;\n{}",
        simulator(&host)
    ));
    let frame = value!({ "x": 0.0, "y": 0.0, "w": w, "h": h });
    let space = json(value!({
        "appFrame": frame, "snapshotRootFrame": frame,
        // the route names landscapeLeft, as sent, the way the interface does
        "deviceOrientation": "landscapeRight", "eventRecordOrientation": "landscapeRight",
        "spacesAgree": true,
    }));
    let (port, _) = runner(
        &[("/set-orientation", ok()), ("/coordinate-space", space)],
        ok(),
    );
    let port = port.to_string();
    let (said, _) = changed(
        &host,
        &[
            "sim",
            "orientation",
            "landscape",
            "--device",
            SIMULATOR,
            "--runner-port",
            &port,
        ],
    );
    said
}

#[test]
fn a_turn_on_an_iphone_says_it_read_the_runner_s_value_and_whether_the_app_turned() {
    let portrait = turned_with_the_app_at("orientation-app-stays", 402.0, 874.0);
    assert_eq!(portrait["verified"], true, "{portrait}");
    assert_eq!(
        portrait["after"]["orientation"], "landscapeLeft",
        "{portrait}"
    );
    assert_eq!(portrait["after"]["read"], "runner-set-value", "{portrait}");
    assert_eq!(
        portrait["after"]["appFrame"],
        value!({ "x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0 }),
        "{portrait}"
    );
    assert_eq!(portrait["after"]["appTurned"], false, "{portrait}");

    let landscape = turned_with_the_app_at("orientation-app-turns", 874.0, 402.0);
    assert_eq!(landscape["verified"], true, "{landscape}");
    assert_eq!(
        landscape["after"]["read"], "runner-set-value",
        "{landscape}"
    );
    assert_eq!(landscape["after"]["appFrame"]["w"], 874.0, "{landscape}");
    assert_eq!(landscape["after"]["appTurned"], true, "{landscape}");
}

/// What `smix <verb> …` printed, run where its read back has something to
/// read, so that `after` is there.
fn ran(verb: &str) -> Value {
    match verb {
        "sim orientation" => turned_with_the_app_at("family-orientation", 874.0, 402.0),
        "window-size" => {
            let m = machine("family-window");
            let args = ["window-size", "1024x768", "--platform", "android"];
            let (port, _) = runner(&[("/window-size", window(true, 1024, 768))], ok());
            let said = result_of(&m, &args, port);
            std::fs::remove_dir_all(&m).unwrap();
            said
        }
        "sim settings" | "sim locale" => {
            let host = Host::new("family-settings");
            host.adb(&emulator_settings(
                &host,
                0,
                "system.font_scale=1.3\nlocale=ja-JP",
                "system.font_scale=1.3\nlocale=ja-JP",
            ));
            let args: &[&str] = if verb == "sim settings" {
                &["sim", "settings", "--device", EMULATOR, "text-size=1.3"]
            } else {
                &["sim", "locale", "--device", EMULATOR, "ja-JP"]
            };
            changed(&host, args).0
        }
        "sim stay-awake" => {
            let args = ["stay-awake", "--device", EMULATOR, "on"];
            let arms = "*settings*get*stay_on_while_plugged_in*) echo 7;;";
            result_with("family-stay-awake", arms, &args).0
        }
        "sim permission" => {
            let args = [
                "permission",
                "--device",
                EMULATOR,
                "--app",
                "a.b",
                "camera",
                "grant",
            ];
            let arms = "*dumpsys*package*) echo '    runtime permissions:'; \
                        echo '      android.permission.CAMERA: granted=true, flags=[ USER_SET ]';;";
            result_with("family-permission", arms, &args).0
        }
        "sim reverse" => {
            let args = ["reverse", "--device", EMULATOR, "8081", "--to", "9000"];
            let arms = "*reverse*--list*) echo 'UsbFfs tcp:8081 tcp:9000';;";
            result_with("family-reverse", arms, &args).0
        }
        other => panic!("`smix {other}` reads back a setting it wrote and this test cannot run it"),
    }
}

#[test]
fn every_command_of_the_family_says_where_its_read_back_read() {
    let mut said_it = 0;
    for (verb, from) in family() {
        let said = ran(verb);
        assert!(
            said["after"].is_object(),
            "`smix {verb}` read nothing: {said}"
        );
        assert_eq!(
            said["after"]["read"],
            from.word(),
            "`smix {verb}` does not say where it read: {said}"
        );
        said_it += 1;
    }
    assert_eq!(said_it, 7);
}
