//! `smix tap` / `smix find` / `smix wait-for` CLI subcommands.
//!
//! Shell-out act/sense surface on top of a running runner (see
//! `smix capsule up` / `smix runner up`). The CLI plumbs through to
//! `smix-runner-client` via HTTP at `localhost:<port>`. Port defaults to
//! 22087 (single-sim) and reads `SMIX_RUNNER_PORT` env when set
//! (used to bind multiple concurrent runners to distinct ports).
//!
//! Selector shorthand (parsed once at CLI parse-time):
//!   - `id:btn-take-photo` → Selector::Id { id: "btn-take-photo", ... }
//!   - `text:Welcome to smix` → Selector::Text { text: Pattern::Text(..), ... }
//!   - `label:Settings` → Selector::Label { label: "Settings", ... }
//!   - `role:button` → Selector::Role { role: Role::Button, ... }
//!
//! Examples:
//!   $ smix capsule up --device ios-17 --app com.example.app --soft --no-capture
//!   $ smix find 'id:home-tab'
//!   exists=true
//!   $ smix tap 'id:home-tab'
//!   tapped id=home-tab
//!   $ smix wait-for 'id:home-counter-label' --timeout-ms 5000
//!   visible id=home-counter-label (waited 12ms)

use smix_driver::{AndroidDriver, Driver, Platform, SimctlDriver};
use smix_input::{KeyName, SwipeDirection};
use smix_selector::{Modifiers, Pattern, Selector};
use std::time::Duration;

use crate::runner_target::runner_client;

mod commands;
pub use commands::*;
mod keyboard_left;
use keyboard_left::{LEAVES_WITHIN, keyboard_left};
mod keys;
pub use keys::*;
mod popups;
pub use popups::*;
mod read_back;
pub(crate) use read_back::hit_check;
use read_back::{back_seen, popup_gone, scrolled_to, typed_read_back};

use crate::outcome::{Verified, changes};
use crate::runner_target::acted_on;
mod wait;
pub use wait::*;

#[cfg(test)]
use crate::tree_cmd::outline_line;
pub use crate::tree_cmd::{TreeReader, cmd_tree, fetch_tree_json};

/// The port the runner binds when nobody says otherwise.
///
/// The bottom rung of the ladder, and the only place it is spelled:
/// `run_port` reads it from here so the two paths cannot drift.
pub const DEFAULT_RUNNER_PORT: u16 = smix_runner_wire::DEFAULT_IOS_RUNNER_PORT;

/// `SMIX_RUNNER_PORT`, or nothing when unset; an error when set to
/// something that is not a port. Not `-> u16`: the default belongs at the
/// bottom of the flag → env → registry → default ladder.
pub fn runner_port_from_env_opt() -> Result<Option<u16>, crate::CliError> {
    smix_target::env_port_here().map_err(|e| crate::CliError::Other(e.to_string()))
}

/// The port a verb with no device dials: flag, `SMIX_RUNNER_PORT`, 22087.
pub fn runner_port(flag: Option<u16>) -> Result<u16, crate::CliError> {
    match flag {
        Some(p) => Ok(p),
        None => Ok(runner_port_from_env_opt()?.unwrap_or(DEFAULT_RUNNER_PORT)),
    }
}

// What `<kind>:<value>` accepts, form by form. Read by
// `scripts/dev/selector-surface-scan.py`; a `none` carries its reason.
// selector-surface: Text — `text:Save`
// selector-surface: Id — `id:btn-submit`
// selector-surface: Label — `label:Close`
// selector-surface: Role — `role:button`, and `Button` / `text_field` / `heading` / `tab` too: role_from_name, the same vocabulary yaml and MCP read
// selector-surface: Focused — none, the CLI has no verb whose target is whatever holds focus
// selector-surface: Anchor — none, modifiers have no shorthand at all here — a spatial chain needs more than one token
// selector-surface: LocalizedText — none, the shorthand carries one value and this form needs a locale list beside it
// selector-surface: OcrText — `ocrText:Total`, dispatched past the tree by every cmd that acts on it
// selector-surface-field: OcrText.locales — `--ocr-locale zh-Hans`, repeatable, best first; a value cannot ride in the token because `text:` may legally contain any character
// selector-surface-field: Role.name — none, `role:` carries one value and narrowing needs a second; nobody has wired the flag
// selector-surface: AnchorRelative — none, an anchor plus two offsets does not fit one token
// selector-surface: Point — `point:50%,25%`, dispatched by cmd_tap and refused by the rest
// selector-surface: Fallback — none, a chain in one token needs a separator, and `text:` may legally contain any character

/// Parse `<kind>:<value>` selector shorthand.
///
/// `Err` carries the sentence to print. It used to be `Option`, and the
/// caller turned `None` into "expected one of id / text / label / role"
/// whatever had gone wrong — so `point:267,100` was answered with a list
/// of kinds rather than the one thing the writer needed to hear, which is
/// that the unit is a fraction of the viewport. yaml has said that for a
/// while. §9 #1 ③: name what is wrong, never degrade into a shrug.
pub fn parse_selector(s: &str) -> Result<Selector, String> {
    let Some((kind, value)) = s.split_once(':') else {
        return Err(format!(
            "`{s}` has no kind — write `<kind>:<value>`, one of \
             id / text / label / role / ocrText / point"
        ));
    };
    let modifiers = Modifiers::default();
    match kind {
        "id" => Ok(Selector::Id {
            id: value.to_string(),
            modifiers,
        }),
        "text" => Ok(Selector::Text {
            text: Pattern::text(value),
            modifiers,
        }),
        "label" => Ok(Selector::Label {
            label: value.to_string(),
            modifiers,
        }),
        // `role_from_name`, not `role_from_raw_type`. The wire form reads
        // the strings the runner sends; a person types the word. Every
        // word the wire form took, this one takes too and maps the same
        // way — the reverse difference is empty — so this is widening, and
        // what it adds is what a reader writes first: `Button` with its
        // capital, `text_field` with its underscore, `heading` and `tab`,
        // which have no wire spelling at all.
        "role" => {
            let role = smix_selector::role_from_name(value).ok_or_else(|| {
                format!(
                    "unknown role `{value}`; accepted: {}",
                    smix_selector::ROLE_NAMES
                )
            })?;
            Ok(Selector::Role {
                role,
                name: None,
                modifiers,
            })
        }
        // The vision path. It never matches in the tree — the resolver
        // returns false for OcrText by design, because OCR is a live
        // look at the screen and not a predicate over a dump — so every
        // command that takes it has to dispatch past the tree. Forgetting
        // that is not an error: it is a silent miss on text that is
        // plainly there.
        "ocrText" => Ok(Selector::OcrText {
            ocr_text: value.to_string(),
            locales: Vec::new(),
            modifiers,
        }),
        // A place rather than a thing, and the same reading as yaml and
        // MCP because it is the same function. Only `tap` takes one —
        // there is nothing at a coordinate to find, fill or wait for.
        "point" => {
            let (nx, ny) = smix_selector::point_from_str(value)?;
            Ok(Selector::Point { nx, ny })
        }
        _ => Err(format!(
            "unknown selector kind `{kind}` — one of id / text / label / role / ocrText / point"
        )),
    }
}

/// Where an OCR needle is on screen, or nothing.
///
/// `OcrText` never matches in the tree — the resolver returns false for
/// it by design, since OCR is a live look and not a predicate over a
/// dump. So every command that accepts one dispatches here instead of
/// resolving, and forgetting to is a silent miss on text that is plainly
/// on screen rather than an error anyone would see.
async fn ocr_frame(
    d: &dyn Driver,
    needle: &str,
    locales: &[String],
) -> Result<Option<smix_driver::OcrFrame>, ActError> {
    d.find_text_by_ocr(needle, locales, smix_driver::OCR_RECOGNITION_LEVEL)
        .await
        .map_err(|e| ActError::Transport(e.to_prompt()))
}

/// The needle, when the selector is the vision path.
fn ocr_needle(sel: &Selector) -> Option<&str> {
    match sel {
        Selector::OcrText { ocr_text, .. } => Some(ocr_text),
        _ => None,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ActError {
    #[error("invalid selector `{0}`: {1}")]
    BadSelector(String, String),
    #[error("runner transport: {0}")]
    Transport(String),
    #[error("wait_for timeout after {timeout_ms}ms: {selector}")]
    Timeout { selector: String, timeout_ms: u64 },
}

/// Dial the driver a CLI verb should drive through, by platform. The act
/// verbs used to build a `SimctlDriver` unconditionally, so `fill` and
/// `find text:` were 501 on Android while the flow path — which already
/// picks `AndroidDriver` — worked on the same device. This is the driver
/// half of C3: the same capability reaches the same driver from every
/// entrance. iOS-only sense (`describe`) stays on `SimctlDriver` because
/// it is an inherent method, not on the `Driver` trait.
pub(crate) fn driver_for(platform: Platform, port: u16) -> Box<dyn Driver> {
    let client = runner_client(port);
    match platform {
        Platform::Android => Box::new(AndroidDriver::new(client)),
        Platform::Ios => Box::new(SimctlDriver::new(client)),
    }
}

#[cfg(test)]
mod driver_for {
    use super::*;

    // C3: the act verbs must reach the driver the device's platform
    // names, not always the simctl one. Building it and asking its
    // platform back pins the dispatch without a device.
    #[test]
    fn dispatches_android_to_the_android_driver() {
        assert_eq!(
            driver_for(Platform::Android, 22088).platform(),
            Platform::Android
        );
    }

    #[test]
    fn dispatches_ios_to_the_ios_driver() {
        assert_eq!(driver_for(Platform::Ios, 22087).platform(), Platform::Ios);
    }
}

/// Parse swipe / scroll direction.
pub fn parse_direction(s: &str) -> Option<SwipeDirection> {
    match s {
        "up" => Some(SwipeDirection::Up),
        "down" => Some(SwipeDirection::Down),
        "left" => Some(SwipeDirection::Left),
        "right" => Some(SwipeDirection::Right),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod point_selector_tests {
    use super::parse_selector;
    use smix_selector::Selector;

    /// The same reading as yaml and MCP, because it is the same function.
    #[test]
    fn a_point_parses_and_a_fraction_equals_a_percentage() {
        let a = parse_selector("point:50%,25%").expect("percentage");
        let b = parse_selector("point:0.5,0.25").expect("fraction");
        assert!(matches!(a, Selector::Point { nx, ny } if nx == 0.5 && ny == 0.25));
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }

    /// The reason this returns `Result`. A list of accepted kinds is not an
    /// answer to "your number is in pixels".
    #[test]
    fn pixels_are_answered_with_the_unit_not_a_list_of_kinds() {
        let e = parse_selector("point:267,100").expect_err("267 is off screen");
        assert!(e.contains("fraction of the viewport"), "{e}");
        assert!(
            !e.contains("one of id / text"),
            "a kind list is not the answer: {e}"
        );
    }

    /// And the shapes that were always wrong still say what is wrong.
    #[test]
    fn an_unknown_kind_and_a_missing_colon_each_say_so() {
        assert!(
            parse_selector("xpath://div")
                .unwrap_err()
                .contains("unknown selector kind")
        );
        assert!(
            parse_selector("btn-submit")
                .unwrap_err()
                .contains("no kind")
        );
    }

    /// The four that were there before still parse — the point of adding a
    /// fifth is not to break the four.
    #[test]
    fn the_existing_kinds_still_parse() {
        // Lower case: the CLI reads roles through `role_from_raw_type`,
        // which is the wire's vocabulary, while yaml and MCP read the same
        // word through `role_from_name`. `role:Button` parses in two of the
        // three surfaces. That is the next gap on this axis and is not this
        // change's to close — it is written down in the decision log.
        for s in ["id:btn", "text:Save", "label:Close", "role:button"] {
            assert!(parse_selector(s).is_ok(), "{s}");
        }
    }
}
