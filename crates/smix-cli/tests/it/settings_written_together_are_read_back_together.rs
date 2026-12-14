//! `sim settings` given several settings at once, on an emulator whose
//! settings read the old values until a setting is put and other values
//! from then on.
//!
//! The looking ends for every setting asked together, so one setting that
//! came to rest on another value is the answer only when no other setting
//! asked beside it can still be on its way.

use super::a_device_change_is_read_back::{Host, listed, read_back};
use super::a_later_look_reads_what_a_command_set::{changed, looks_after};
use super::every_command_answers_in_json::EMULATOR;
use std::time::Duration;

/// The arms of an emulator whose settings list prints `old` until a
/// setting is put and `new` from then on, one line each.
fn emulator(host: &Host, old: &[&str], new: &[&str]) -> String {
    let put = host.at("put");
    let echo = |lines: &[&str]| {
        lines
            .iter()
            .map(|l| format!("echo '{l}'"))
            .collect::<Vec<_>>()
            .join("; ")
    };
    format!(
        "*settings\\ put*) touch '{put}'; exit 0;;\n\
         *settings\\ list*) if [ -e '{put}' ]; then {}; else {}; fi; exit 0;;\n\
         *emu\\ network\\ status*) echo 'Current network status:'; \
         echo '  download speed:      0 bits/s (0.0 KB/s)'; \
         echo '  upload speed:        0 bits/s (0.0 KB/s)'; \
         echo '  minimum latency:  0 ms'; echo '  maximum latency:  0 ms'; exit 0;;\n\
         {}",
        echo(new),
        echo(old),
        listed()
    )
}

const PUT_FONT: &str = "settings put system font_scale";

/// Text size comes to rest on 1.15 while the window animation scale
/// reads as asked: the second look after the change is the answer, and
/// it names only the setting that did not read as asked. The guide: "Two
/// reads in a row of the same other value are the answer, and `why` says
/// `<setting> was set to <value> and reads <read>, and read the same at
/// two looks in a row`".
#[test]
fn of_two_settings_one_that_came_to_rest_otherwise_is_said_at_the_second_look() {
    let host = Host::new("settings-two-resting");
    host.adb(&emulator(
        &host,
        &["system.font_scale=1.0", "global.window_animation_scale=1.0"],
        &[
            "system.font_scale=1.15",
            "global.window_animation_scale=0.5",
        ],
    ));
    let line = [
        "sim",
        "settings",
        "--device",
        EMULATOR,
        "text-size=1.3",
        "window-animation-scale=0.5",
    ];
    let (said, took) = changed(&host, &line);
    let asked = host.asked();
    assert_eq!(
        looks_after(&asked, PUT_FONT, "settings list"),
        2,
        "reads of the settings after the change: {asked:?}"
    );
    assert!(
        took < Duration::from_secs(2),
        "it returned after {took:?}: {said}"
    );
    read_back(
        &said,
        Err("text-size was set to 1.3 and reads 1.15, and read the same at two looks in a row"),
    );
    let why = said["why"].as_str().expect("a reason");
    assert!(!why.contains("window-animation-scale"), "{said}");
    assert_eq!(
        said["after"]["settings"]["window-animation-scale"], 0.5,
        "{said}"
    );
}

/// What the rule does today, pinned: a time zone the emulator reads
/// neither before nor after its change counts as still on its way, so
/// the text size that came to rest on 1.15 beside it is not answered at
/// the second look and the settings are read for the whole 3 s. The
/// guide: "Two reads in a row of the same other value are the answer, and
/// `why` says `<setting> was set to <value> and reads <read>, and read the
/// same at two looks in a row`".
#[test]
fn a_setting_read_neither_before_nor_after_keeps_one_at_rest_beside_it_read_for_the_whole_bound() {
    let host = Host::new("settings-unread-beside-resting");
    host.adb(&emulator(
        &host,
        &["system.font_scale=1.0"],
        &["system.font_scale=1.15"],
    ));
    let line = [
        "sim",
        "settings",
        "--device",
        EMULATOR,
        "text-size=1.3",
        "time-zone=Asia/Tokyo",
    ];
    let (said, took) = changed(&host, &line);
    read_back(
        &said,
        Err(
            "text-size was set to 1.3 and reads 1.15, after looking until the 3 s bound; \
             time-zone was set to Asia/Tokyo and reads nothing",
        ),
    );
    assert!(
        took >= Duration::from_secs(3),
        "it returned after {took:?}: {said}"
    );
    let asked = host.asked();
    assert!(
        looks_after(&asked, PUT_FONT, "settings list") > 2,
        "the settings were not read past the second look: {asked:?}"
    );
}
