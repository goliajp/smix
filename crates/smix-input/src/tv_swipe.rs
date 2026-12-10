//! What a swipe is told on an Apple TV, which has no touch screen.
//!
//! The tvOS runner refuses a swipe by name instead of substituting another
//! gesture; the sentence a caller reads is written here once, spelling the
//! key press the way the entry that asked writes it.

use crate::{KeyName, SwipeDirection};

/// The runner route every swipe goes out on.
pub const SWIPE_ROUTE: &str = "/swipe-at-norm-coord";

/// The runner's name for an act its device cannot carry out.
pub const UNSUPPORTED_ON_PLATFORM: &str = "unsupported_on_platform";

/// What was refused and why, the same on every entry.
pub const TV_SWIPE_REFUSED: &str = "swipe is refused on an Apple TV (tvOS): a television has no \
     touch screen, so there is no finger to move and nothing was sent in its place";

/// What a television is driven with, whichever way the swipe went.
pub const ARROWS_MOVE_THE_FOCUS: &str = "the remote's arrow keys move the focus";

/// Who asked for the swipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SwipeEntry {
    /// A step of a flow file.
    Flow,
    /// The `smix` command line.
    CommandLine,
    /// A tool of the MCP server.
    Mcp,
    /// The Rust SDK.
    Rust,
    /// The Swift SDK.
    Swift,
    /// The Kotlin SDK.
    Kotlin,
    /// The TypeScript SDK.
    Node,
}

impl SwipeEntry {
    /// Every entry, for callers that must cover all of them.
    pub const ALL: [Self; 7] = [
        Self::Flow,
        Self::CommandLine,
        Self::Mcp,
        Self::Rust,
        Self::Swift,
        Self::Kotlin,
        Self::Node,
    ];

    /// How this entry writes a press of `key`.
    #[must_use]
    pub fn press_key(self, key: KeyName) -> String {
        let name = key.as_str();
        match self {
            SwipeEntry::Flow => format!("- pressKey: {name}"),
            SwipeEntry::CommandLine => format!("smix press-key {name}"),
            SwipeEntry::Mcp => format!("smix_press_key {{ \"key\": \"{name}\" }}"),
            SwipeEntry::Rust => format!("app.press_key(KeyName::{key:?})"),
            SwipeEntry::Swift => format!("app.pressKey(.{name})"),
            SwipeEntry::Kotlin => format!("app.pressKey(KeyName.{})", upper_snake(name)),
            SwipeEntry::Node => format!("app.pressKey('{name}')"),
        }
    }
}

/// A camelCase wire name the way Kotlin writes an enum constant.
fn upper_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 1);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

/// The way a finger going from `from` to `to` mostly travels, y growing
/// downward; `None` when it goes nowhere.
#[must_use]
pub fn travel(from: (f64, f64), to: (f64, f64)) -> Option<SwipeDirection> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if dx == 0.0 && dy == 0.0 {
        None
    } else if dx.abs() > dy.abs() {
        Some(if dx > 0.0 {
            SwipeDirection::Right
        } else {
            SwipeDirection::Left
        })
    } else {
        Some(if dy > 0.0 {
            SwipeDirection::Down
        } else {
            SwipeDirection::Up
        })
    }
}

/// The remote's arrow that goes where a swipe travelling `direction` would
/// have brought into view: a finger going up drags the content up, and
/// what comes into view is below.
#[must_use]
pub fn remote_key(direction: SwipeDirection) -> KeyName {
    match direction.opposite() {
        SwipeDirection::Up => KeyName::ArrowUp,
        SwipeDirection::Down => KeyName::ArrowDown,
        SwipeDirection::Left => KeyName::ArrowLeft,
        SwipeDirection::Right => KeyName::ArrowRight,
    }
}

/// What `entry` writes instead of a swipe from `from` to `to`.
#[must_use]
pub fn instead(entry: SwipeEntry, from: (f64, f64), to: (f64, f64)) -> String {
    match travel(from, to) {
        Some(direction) => {
            let key = remote_key(direction);
            let beyond = match direction {
                SwipeDirection::Up => "below",
                SwipeDirection::Down => "above",
                SwipeDirection::Left => "to the right",
                SwipeDirection::Right => "to the left",
            };
            format!(
                "{ARROWS_MOVE_THE_FOCUS}. A swipe {direction} brings into view \
                 what is {beyond}, and the arrow that goes there is `{}`; write `{}`",
                key.as_str(),
                entry.press_key(key)
            )
        }
        None => format!(
            "{ARROWS_MOVE_THE_FOCUS}; write `{}`, `{}`, `{}` or `{}`",
            entry.press_key(KeyName::ArrowUp),
            entry.press_key(KeyName::ArrowDown),
            entry.press_key(KeyName::ArrowLeft),
            entry.press_key(KeyName::ArrowRight)
        ),
    }
}

/// The whole refusal on one line, for an entry whose errors are a string.
#[must_use]
pub fn refusal(entry: SwipeEntry, from: (f64, f64), to: (f64, f64)) -> String {
    format!("{TV_SWIPE_REFUSED} — {}", instead(entry, from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_s_own_path_travels_that_direction() {
        let mut checked = 0;
        for direction in SwipeDirection::ALL {
            let (from, to) = direction.finger_path();
            assert_eq!(travel(from, to), Some(direction));
            checked += 1;
        }
        assert_eq!(checked, 4);
        assert_eq!(travel((0.2, 0.9), (0.3, 0.1)), Some(SwipeDirection::Up));
        assert_eq!(travel((0.5, 0.5), (0.5, 0.5)), None);
    }

    // typed once: a finger going up brings what is below into view
    #[test]
    fn the_arrow_goes_where_the_swipe_would_have_looked() {
        assert_eq!(remote_key(SwipeDirection::Up), KeyName::ArrowDown);
        assert_eq!(remote_key(SwipeDirection::Down), KeyName::ArrowUp);
        assert_eq!(remote_key(SwipeDirection::Left), KeyName::ArrowRight);
        assert_eq!(remote_key(SwipeDirection::Right), KeyName::ArrowLeft);
    }

    #[test]
    fn every_entry_is_told_its_own_spelling_of_a_key_every_reader_takes() {
        let mut checked = 0;
        for entry in SwipeEntry::ALL {
            for direction in SwipeDirection::ALL {
                let (from, to) = direction.finger_path();
                let key = remote_key(direction);
                assert!(KeyName::from_name(key.as_str()).is_ok_and(|read| read == key));
                let said = refusal(entry, from, to);
                assert!(said.contains("Apple TV") && said.contains("tvOS"), "{said}");
                for other in SwipeEntry::ALL {
                    assert_eq!(
                        said.contains(&other.press_key(key)),
                        other == entry,
                        "{entry:?} and {other:?}'s spelling: {said}"
                    );
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 28, "seven entries, four directions");
    }

    #[test]
    fn a_swipe_that_goes_nowhere_is_still_told_the_arrows() {
        let said = refusal(SwipeEntry::Flow, (0.5, 0.5), (0.5, 0.5));
        let mut checked = 0;
        for key in ARROWS {
            assert!(
                said.contains(&format!("`- pressKey: {}`", key.as_str())),
                "{said}"
            );
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    const ARROWS: [KeyName; 4] = [
        KeyName::ArrowUp,
        KeyName::ArrowDown,
        KeyName::ArrowLeft,
        KeyName::ArrowRight,
    ];

    /// The last word of a quoted call: the key it presses.
    fn key_written(call: &str) -> &str {
        call.rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .find(|word| !word.is_empty())
            .expect("a quoted call names a key")
    }

    #[test]
    fn every_key_a_refusal_names_is_a_key_and_an_arrow() {
        let mut sentences = 0;
        let mut names = 0;
        for entry in SwipeEntry::ALL {
            let mut paths: Vec<_> = SwipeDirection::ALL
                .iter()
                .map(|d| d.finger_path())
                .collect();
            paths.push(((0.5, 0.5), (0.5, 0.5)));
            for (from, to) in paths {
                let said = instead(entry, from, to);
                let quoted: Vec<&str> = said.split('`').skip(1).step_by(2).collect();
                assert!(!quoted.is_empty(), "{said}");
                for call in quoted {
                    let name = key_written(call);
                    let key = KeyName::from_name(name);
                    assert!(
                        key.is_ok_and(|key| ARROWS.contains(&key)),
                        "{entry:?} names `{name}`, which is no arrow key: {said}"
                    );
                    names += 1;
                }
                sentences += 1;
            }
        }
        assert_eq!(sentences, 35, "seven entries, four directions and none");
        // a direction quotes the wire name and the call, no direction the four calls
        assert_eq!(names, 7 * (4 * 2 + 4));
    }

    #[test]
    fn kotlin_s_constant_is_the_wire_name_in_upper_snake_case() {
        assert_eq!(upper_snake("arrowDown"), "ARROW_DOWN");
        assert_eq!(upper_snake("return"), "RETURN");
        assert_eq!(
            SwipeEntry::Kotlin.press_key(KeyName::VolumeUp),
            "app.pressKey(KeyName.VOLUME_UP)"
        );
    }
}
