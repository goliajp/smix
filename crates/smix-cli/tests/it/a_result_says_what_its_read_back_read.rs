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
use super::a_scope_is_taken_in_turn::{machine, text};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok, result_of, window};
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};
use serde_json::{Value, json as value};

/// The family: every command of the table that reads back a setting it
/// wrote, with the words it may say.
fn family() -> Vec<(&'static str, &'static [ReadFrom])> {
    ALL.iter()
        .filter_map(|row| match &row.readback {
            Readback::ReadAt(from) => Some((row.verb, std::slice::from_ref(from))),
            Readback::ReadAtOneOf(from) => Some((row.verb, *from)),
            Readback::Read | Readback::Unread(_) | Readback::InPart(_) => None,
        })
        .collect()
}

#[test]
fn seven_commands_read_back_a_setting_they_wrote_and_every_word_is_used() {
    let family = family();
    assert_eq!(family.len(), 7, "{family:?}");
    let words: usize = family.iter().map(|(_, from)| from.len()).sum();
    assert_eq!(words, 8, "{family:?}");
    for from in ReadFrom::ALL {
        assert!(
            family.iter().any(|(_, f)| f.contains(&from)),
            "no command says `{}`: {family:?}",
            from.word()
        );
    }
}

/// What `/coordinate-space` answers on a device turned landscape whose
/// app's frame is `w` by `h`.
fn turned_space(w: f64, h: f64) -> Answer {
    let frame = value!({ "x": 0.0, "y": 0.0, "w": w, "h": h });
    json(value!({
        "appFrame": frame, "snapshotRootFrame": frame,
        // the route names landscapeLeft, as sent, the way the interface does
        "deviceOrientation": "landscapeRight", "eventRecordOrientation": "landscapeRight",
        "spacesAgree": true,
    }))
}

/// A simulator that does not fold, whose runner answers `/coordinate-space`
/// with `spaces` in that order and the last from then on, and the line that
/// turns it landscape.
fn turnable(tag: &str, spaces: &[Answer]) -> (Host, Vec<String>) {
    let host = Host::new(tag);
    host.xcrun(&format!(
        "devicectl*displays*) \
         echo '{{\"result\":{{\"displays\":[{{\"displayId\":1,\"primary\":true}}]}}}}'; exit 0;;\n{}",
        simulator(&host)
    ));
    let mut paths = vec![("/set-orientation", ok())];
    paths.extend(
        spaces
            .iter()
            .map(|space| ("/coordinate-space", space.clone())),
    );
    let port = runner(&paths, ok()).0.to_string();
    let line = ["sim", "orientation", "landscape", "--device", SIMULATOR];
    let mut line: Vec<String> = line.iter().map(|s| (*s).to_owned()).collect();
    line.extend(["--runner-port".to_owned(), port]);
    (host, line)
}

/// `sim orientation landscape` on a simulator that does not fold, whose
/// runner reads the device turned as asked and the app's frame as `frame`
/// (`w`, `h`).
fn turned_with_the_app_at(tag: &str, w: f64, h: f64) -> Value {
    let (host, line) = turnable(tag, &[turned_space(w, h)]);
    let line: Vec<&str> = line.iter().map(String::as_str).collect();
    changed(&host, &line).0
}

/// The read of the app's frame after the orientation is refused: the
/// orientation is still verified, both fields are `null`, and the text
/// says why the frame was not read.
#[test]
fn a_frame_the_runner_refused_is_null_and_its_error_is_said_in_the_text() {
    let space = turned_space(402.0, 874.0);
    let refused = Answer::new("500 Internal Server Error", "the frame reader is closed");
    // the second look is answered after the span, so the third is the last
    // look and the read of the frame after it is refused
    let held = space.clone().held_for(std::time::Duration::from_secs(1));
    let spaces = [space.clone(), held, space, refused];
    let (host, line) = turnable("orientation-frame-refused", &spaces);
    let line: Vec<&str> = line.iter().map(String::as_str).collect();
    let (said, _) = changed(&host, &line);
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["after"]["read"], "runner-set-value", "{said}");
    let after = said["after"].as_object().expect("an after");
    for field in ["appFrame", "appTurned"] {
        assert_eq!(after.get(field), Some(&Value::Null), "{field}: {said}");
    }

    let (host, line) = turnable("orientation-frame-refused-text", &spaces);
    let line: Vec<&str> = line.iter().map(String::as_str).collect();
    let out = host.run(&line);
    let printed = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = printed
        .lines()
        .find(|l| l.starts_with("  app frame not read: "))
        .unwrap_or_else(|| panic!("no line on the frame: {printed}"));
    assert!(said.contains("the frame reader is closed"), "{said}");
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

/// What `smix <verb> …` printed, run where its read back is made at `from`
/// and has something to read, so that `after` is there; `None` for the one
/// path no stand-in reaches: a foldable simulator is turned through its HID
/// service, on macOS only, and the word it says is held by the unit tests
/// of the orientation command.
fn ran(verb: &str, from: ReadFrom) -> Option<Value> {
    if (verb, from) == ("sim orientation", ReadFrom::DevicectlDisplay) {
        return None;
    }
    Some(match verb {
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
    })
}

#[test]
fn every_command_of_the_family_says_where_its_read_back_read() {
    let (mut said_it, mut not_run) = (0, 0);
    for (verb, from) in family()
        .into_iter()
        .flat_map(|(v, f)| f.iter().map(move |f| (v, *f)))
    {
        let Some(said) = ran(verb, from) else {
            not_run += 1;
            continue;
        };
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
    assert_eq!((said_it, not_run), (7, 1));
}
