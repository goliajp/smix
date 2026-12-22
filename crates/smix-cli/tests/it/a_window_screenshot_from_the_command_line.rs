//! `smix sim screenshot --window` writes the app's desktop window alone: the
//! runner says where the window sits, and the picture adb takes of the whole
//! display is cut there. A device whose apps have no window of their own is
//! refused before anything is asked.

use super::a_device_change_is_read_back::{Host, listed};
use super::a_device_command_failure_says_whose_it_is::SIMULATOR;
use super::a_json_answer_is_one_object::object;
use super::a_runner_failure_says_whose_it_is::registered;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, Asked, runner};
use serde_json::json;
use smix_simctl::registry::DeviceKind;

const BOUNDS: &str = "/window-bounds";
/// Left, top, right and bottom of the window on a display of 120 by 90.
const WINDOW: [u32; 4] = [30, 20, 90, 60];
const DISPLAY: (u32, u32) = (120, 90);

/// The whole display, its window white and the rest black.
fn display() -> Vec<u8> {
    let (w, h) = DISPLAY;
    let [left, top, right, bottom] = WINDOW;
    let pixels: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let inside = (left..right).contains(&x) && (top..bottom).contains(&y);
            if inside { 255 } else { 0 }
        })
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().expect("a header");
    writer.write_image_data(&pixels).expect("the pixels");
    writer.finish().expect("a whole picture");
    out
}

/// The size of the picture at `file`, and whether every pixel is white.
fn read(file: &str) -> ((u32, u32), bool) {
    let bytes = std::fs::read(file).expect("the picture was written");
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut pixels).expect("a frame");
    let white = pixels[..info.buffer_size()].iter().all(|p| *p == 255);
    ((info.width, info.height), white)
}

/// A host whose adb photographs [`display`], and a runner that says where
/// the window is.
fn windowed(tag: &str) -> (Host, u16, Asked) {
    let host = Host::new(tag);
    std::fs::write(host.at("display.png"), display()).expect("the picture is written");
    host.adb(&format!(
        "{}\n*screencap*) cat '{}'; exit 0;;",
        listed(),
        host.at("display.png")
    ));
    let [left, top, right, bottom] = WINDOW;
    let said = json!({
        "ok": true, "package": "com.example.notes",
        "left": left, "top": top, "right": right, "bottom": bottom,
        "displayWidth": DISPLAY.0, "displayHeight": DISPLAY.1,
    });
    let (port, asked) = runner(
        &[(BOUNDS, Answer::new("200 OK", said.to_string()))],
        Answer::new("404 Not Found", r#"{"ok":false}"#),
    );
    (host, port, asked)
}

/// The app each `/window-bounds` named.
fn bounds_asked(asked: &Asked) -> Vec<serde_json::Value> {
    let asked = asked.lock().expect("log");
    asked
        .iter()
        .filter(|(path, _)| path == BOUNDS)
        .map(|(_, body)| body["package"].clone())
        .collect()
}

#[test]
fn the_picture_is_cut_to_the_window_the_runner_names() {
    let cases = [
        (&[][..], serde_json::Value::Null),
        (
            &["--app", "com.example.notes"][..],
            json!("com.example.notes"),
        ),
    ];
    let mut checked = 0;
    for (app, named) in cases {
        let (host, port, asked) = windowed("window-shot");
        let (out, port) = (host.at("out.png"), port.to_string());
        let line = [
            &["sim", "screenshot", "--device", EMULATOR, "--window"][..],
            app,
            &["--runner-port", &port, &out, "--json"],
        ]
        .concat();
        let ran = host.run(&line);
        assert_eq!(ran.status.code(), Some(0), "{}", text(&ran));
        assert_eq!(read(&out), ((60, 40), true), "{}", text(&ran));
        let bytes = std::fs::metadata(&out).expect("written").len();
        assert_eq!(
            object(&ran, "the window's picture")["result"]["bytes"],
            bytes
        );
        assert_eq!(bounds_asked(&asked), [named]);
        checked += 1;
    }
    assert_eq!(checked, 2);
}

/// Without `--window` the whole display is written and no runner is asked.
#[test]
fn the_whole_display_is_written_when_no_window_is_asked_for() {
    let (host, port, asked) = windowed("whole-shot");
    let (out, port) = (host.at("out.png"), port.to_string());
    let line = ["sim", "screenshot", "--device", EMULATOR];
    let ran = host.run(&[&line[..], &["--runner-port", &port, &out]].concat());
    assert_eq!(ran.status.code(), Some(0), "{}", text(&ran));
    assert_eq!(read(&out), (DISPLAY, false));
    assert_eq!(asked.methods(), [""; 0]);
}

#[test]
fn a_device_whose_apps_have_no_window_is_refused_unasked() {
    let host = Host::new("window-shot-ios");
    registered(&host, "sim", SIMULATOR, DeviceKind::Simulator, None);
    let (port, asked) = runner(&[], Answer::new("200 OK", "{}"));
    let before = host.asked_xcrun().len();
    let (out, port) = (host.at("out.png"), port.to_string());
    let line = ["sim", "screenshot", "--device", "sim", "--window"];
    let ran = host.run(&[&line[..], &["--runner-port", &port, &out, "--json"]].concat());
    assert_eq!(ran.status.code(), Some(1), "{}", text(&ran));
    let said = object(&ran, "the refusal");
    assert_eq!(said["cause"], "flow", "{said}");
    let cell = smix_sdk::device_control::verb_availability(
        "window_bounds",
        smix_sdk::device_control::DeviceOs::Ios,
    );
    let Some(smix_sdk::device_control::VerbCell::Measured(
        smix_sdk::device_control::Availability::RefusedByName { why, instead, .. },
    )) = cell
    else {
        panic!("the table does not refuse it: {cell:?}");
    };
    let message = said["message"].as_str().expect("a message");
    assert!(message.contains(why), "{said}");
    assert_eq!(said["hint"], instead, "{said}");
    assert_eq!(asked.methods(), [""; 0]);
    assert_eq!(host.asked_xcrun().len(), before, "no picture was taken");
    assert!(!std::path::Path::new(&out).exists());
}

#[test]
fn an_app_is_named_only_for_its_window() {
    let host = Host::new("window-shot-app-alone");
    let out = host.at("out.png");
    let line = ["sim", "screenshot", "--device", EMULATOR, "--app", "a.b"];
    let ran = host.run(&[&line[..], &[&out]].concat());
    assert_eq!(ran.status.code(), Some(2), "{}", text(&ran));
    assert!(text(&ran).contains("--window"), "{}", text(&ran));
}
