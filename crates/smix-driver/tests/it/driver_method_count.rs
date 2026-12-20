//! Regression guard on the `Driver` trait's method roster. Removing or
//! renaming a method must be an explicit review decision, so the roster
//! is written out by name — the previous form asserted only
//! `count >= 26`, which passes a rename to anything and never notices a
//! swapped surface.
//!
//! Rust has no runtime reflection over trait methods, so the roster is
//! read from the trait's source text; the extraction refuses to pass
//! when its pattern stops matching anything.

use std::fs;
use std::path::PathBuf;

const ROSTER: &[&str] = &[
    "back",
    // back with the reading the runner settled it by: the SDK holds a
    // `dyn Driver` and judges back the way the command line does
    "back_saying",
    "clear",
    // Replaced `scroll` in v10.2-C5. The scroll loop moved out of the
    // drivers into `smix_driver::scroll_until`, one for both platforms;
    // what stayed per platform is whether a tree match is on screen now.
    "confirm_on_screen",
    "double_tap",
    "double_tap_at_norm_coord",
    // Pressed, held, moved, rested, lifted as one touch: what a home
    // screen or launcher needs before an item comes loose.
    "drag",
    "fill",
    // a fill whose target is a place: the flow's point, OCR and anchor forms
    "fill_at",
    // `fill` and `long_press` with how long to look for the target said by
    // the caller, as `tap_for` is for `tap`.
    "fill_for",
    "find",
    "find_all",
    "find_norm_coord",
    "find_one",
    "find_text_by_ocr",
    "foreground",
    "hide_keyboard",
    "hide_keyboard_saying",
    "long_press",
    "long_press_at_norm_coord",
    "long_press_for",
    // one look for a target that says whether the screen it read held the app,
    // so an absence is judged only on a screen that was read
    "look",
    // Mouse events, not touches (v20.0-C3): a desktop window's hover and
    // menus. Defaulted to a refusal, so a driver without a pointer says so.
    "mouse",
    "set_window_size",
    "window_bounds",
    "press_key_combo",
    // How many of the tree's units make a device-independent
    // point: iOS reports points, Android physical pixels. A box compared
    // in raw pixels would give `within: 1` a different meaning on each
    // phone.
    "pixels_per_point",
    // Two fingers at once; every other gesture here is one finger.
    "pinch",
    "press_key",
    // An Apple Watch's or Apple Vision Pro's Digital Crown; every other
    // device refuses by name.
    "rotate_crown",
    // One step of a bare scroll, on its own route: a television answers
    // it with the remote, every other device with the finger path given.
    "scroll_screen",
    "set_orientation",
    // `fill` without the keyboard (v18.0-C3): an input method in a CJK
    // mode composes typed keys into its own script. iOS refuses it.
    "set_text",
    "swipe_at_norm_coord",
    "swipe_once",
    "system_popup_action",
    "system_popups",
    "tap",
    "tap_at_norm_coord",
    "tap_burst",
    "tap_by_id",
    // `tap` with how long to look for the target said by the caller;
    // `tap` itself looks for the table's default and calls this.
    "tap_for",
    "tap_with_mode",
    "tree",
    "wait_for",
    // The absence half of `wait_for`, added v3.0-C1d. It lived only
    // in the SDK, so the CLI could wait for an element to appear and
    // not for one to leave — and `smix_assert_not_visible` had no CLI
    // counterpart at all.
    "wait_for_not_visible",
    "webview_eval",
];

#[test]
fn the_driver_trait_roster_is_exactly_the_reviewed_list() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/traits.rs");
    let src = fs::read_to_string(path).expect("read src/traits.rs");
    let mut declared: Vec<String> = src
        .lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("async fn ")?;
            Some(rest.split('(').next().unwrap_or(rest).to_string())
        })
        .collect();
    declared.sort_unstable();
    declared.dedup();
    assert!(
        !declared.is_empty(),
        "extracted zero `async fn` names from traits.rs — the declaration \
         shape changed and this check would pass by knowing nothing"
    );

    let mut expected: Vec<String> = ROSTER.iter().map(|s| s.to_string()).collect();
    expected.sort_unstable();
    assert_eq!(
        declared, expected,
        "the Driver trait's async methods differ from the reviewed roster — \
         removals and renames need a deliberate update here"
    );
}
