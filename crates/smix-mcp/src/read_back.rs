//! Whether a tool that changed something read the change back.
//!
//! `verified` is true only when something was read after the act and read
//! as asked: where a touch landed, a field's value, the simulator's list of
//! running apps, the runner's port. A tool whose change leaves nothing to
//! read answers `verified: false` and says why, in the words the command
//! line uses for the same command.

use smix_capsule::HealthRead;
use smix_runner_wire::{ReadOutcome, ReadValue};
use smix_sdk::looked::Unverified;
use smix_sdk::{ActVerdict, Cause, FailureCode, KeyPressed, looked};
use std::time::Duration;

/// Why back sent as a key is not verified, where what the runner saw is not read.
pub use smix_driver::key_asks::BACK;
/// Why `smix_swipe` and `smix_drag` are never verified, and why
/// `smix_press_key` is not where no focus was read around the key: the
/// sentences `smix swipe`, `smix drag` and `smix press-key` give.
pub use smix_input::unread::{DRAG, PRESS_KEY, SWIPE};

/// Why `smix_long_press` on a named element is not verified: the check is
/// made, and only its failure reaches the caller.
pub const LONG_PRESS: &str = "where the press landed was checked and a miss would have failed \
     this call, but a press with nothing to be compared against returns the same as one that \
     landed on its target";

/// Why a touch at a point or at text found by OCR is not verified.
pub const NO_TARGET: &str =
    "the touch was aimed at a place, not at an element it could be compared with";

/// Why `smix_release` with no device bound is not verified.
pub const NOTHING_BOUND: &str = "nothing was bound, so there was nothing to read back";

/// A field as the tree gives it after a fill.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FieldRead {
    /// Its value; `None` for a field with none.
    pub value: Option<String>,
    /// Its placeholder. An empty field on iOS commonly gives this as its
    /// value too.
    pub placeholder: Option<String>,
}

/// What a tool that changed something read afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBack {
    not_verified: Option<Unverified>,
    /// How long a read made again until an answer looked; `None` for a
    /// read made once.
    looked: Option<Duration>,
}

impl ReadBack {
    /// Read back, and as asked. It is handed the value read after the
    /// change and found to be what was asked for; holding it against what
    /// was asked is the caller's. What this takes away is answering yes
    /// with nothing read in hand.
    #[must_use]
    pub fn verified<T: ?Sized>(_read: &T) -> Self {
        Self {
            not_verified: None,
            looked: None,
        }
    }

    /// With how long the read was made again for, said as `lookedMs`.
    #[must_use]
    pub fn looked(mut self, took: Option<Duration>) -> Self {
        self.looked = took;
        self
    }

    /// Whether the change was read back and read as asked.
    #[must_use]
    pub fn is_verified(&self) -> bool {
        self.not_verified.is_none()
    }

    /// Why not; `None` when the change was verified.
    #[must_use]
    pub fn why(&self) -> Option<&str> {
        self.not_verified.as_ref().map(Unverified::why)
    }

    /// No judgeable value was read: why.
    #[must_use]
    pub fn unread(why: impl Into<String>) -> Self {
        Unverified::unread(why).into()
    }

    /// What was read differs from what was asked for.
    #[must_use]
    pub fn differs(whose: Cause, read: ReadValue, words: impl Into<String>) -> Self {
        Unverified::differs(whose, read, words).into()
    }

    /// What the read-back could establish.
    #[must_use]
    pub fn read_outcome(&self) -> ReadOutcome {
        self.not_verified
            .as_ref()
            .map_or(ReadOutcome::Matched, Unverified::read_outcome)
    }

    /// The value read, present when the reading differs.
    #[must_use]
    pub fn read(&self) -> Option<&ReadValue> {
        self.not_verified.as_ref().and_then(Unverified::read)
    }

    /// The last two reads of a value still changing at the bound, older first.
    #[must_use]
    pub fn last_reads(&self) -> Option<&[ReadValue; 2]> {
        self.not_verified.as_ref().and_then(Unverified::last_reads)
    }

    /// A key: verified when the focused element read after it is another
    /// one than before. `pressed` is `None` where the driver reads nothing
    /// around a key; a key with no keyboard state read before it says what
    /// [`KeyPressed::focus_moved`] says, the general reason but for a
    /// device button and back.
    #[must_use]
    pub fn of_key(pressed: Option<&KeyPressed>) -> Self {
        match pressed.and_then(KeyPressed::focus_moved) {
            Some(Ok(())) => Self::verified(&pressed),
            Some(Err(stayed)) => Self::unread(stayed),
            None => Self::unread(PRESS_KEY),
        }
    }

    /// A touch on a named element: the hit check is the read-back.
    #[must_use]
    pub fn of_touch(verdict: &ActVerdict) -> Self {
        match verdict {
            ActVerdict::Confirmed => Self::verified(verdict),
            ActVerdict::Missed(what) => Unverified::differs_allowed_by(
                "SMIX_TAP_HIT_MISMATCH=warn",
                FailureCode::TapMissed.usual_cause(),
                ReadValue::flag(false),
                format!("the touch missed: {what}"),
            )
            .into(),
            ActVerdict::Unconfirmable(why) => Self::unread(why.clone()),
        }
    }

    /// A field after `typed` went into it, with how the looking at it
    /// ended. A value that is the field's placeholder is an empty field.
    /// The text is never repeated: only how many characters each side has.
    #[must_use]
    pub fn of_fill(typed: &str, read: Result<(FieldRead, looked::Ended), String>) -> Self {
        let typed_len = typed.chars().count();
        let (field, ended) = match read {
            Ok(read) => read,
            Err(e) => {
                return Self::unread(format!("the field could not be read after the fill: {e}"));
            }
        };
        let empty = field
            .placeholder
            .as_ref()
            .is_some_and(|p| !p.is_empty() && field.value.as_ref() == Some(p));
        if empty && typed.is_empty() {
            return Self::verified(&field);
        }
        if empty {
            return Unverified::as_it_ended(
                ended,
                FailureCode::AssertionFailed.usual_cause(),
                ReadValue::chars(0),
                format_args!(
                    "the field reads back its placeholder, as an empty field does, where \
                     {typed_len} were typed"
                ),
            )
            .into();
        }
        match field.value {
            None => Self::unread("the field has no value in the tree to read back"),
            Some(value) if value == typed => Self::verified(&value),
            Some(value) => {
                let read_len = value.chars().count();
                if read_len > 0 && value.chars().all(|c| c == '•') {
                    Self::unread(format!(
                        "the field shows its value masked ({read_len} characters, \
                         {typed_len} typed), so the text cannot be compared"
                    ))
                } else if read_len == typed_len {
                    Unverified::as_it_ended(
                        ended,
                        FailureCode::AssertionFailed.usual_cause(),
                        ReadValue::chars(read_len),
                        format_args!(
                            "the field reads back {read_len} characters that are not the ones \
                             typed"
                        ),
                    )
                    .into()
                } else {
                    Unverified::as_it_ended(
                        ended,
                        FailureCode::AssertionFailed.usual_cause(),
                        ReadValue::chars(read_len),
                        format_args!(
                            "the field reads back {read_len} characters where {typed_len} were \
                             typed"
                        ),
                    )
                    .into()
                }
            }
        }
    }

    /// An app after a launch (`wanted_running`) or a stop: `read` is
    /// whether the simulator lists it among its running apps.
    #[must_use]
    pub fn of_app(bundle: &str, wanted_running: bool, read: Result<bool, String>) -> Self {
        match (read, wanted_running) {
            (Err(e), _) => Self::unread(format!(
                "the simulator's running apps could not be read: {e}"
            )),
            (Ok(running @ true), true) | (Ok(running @ false), false) => Self::verified(&running),
            (Ok(false), true) => Self::differs(
                FailureCode::AppNotRunning.usual_cause(),
                ReadValue::flag(false),
                format!("{bundle} is not among the simulator's running apps after the launch"),
            ),
            (Ok(true), false) => Self::differs(
                Cause::Device,
                ReadValue::flag(true),
                looked::for_the_bound(format_args!(
                    "{bundle} is still among the simulator's running apps"
                )),
            ),
        }
    }

    /// A runner after it was brought up (`wanted_up`) or taken down:
    /// `read` is what `/health` on `port` came to. Only a refused
    /// connection says the runner is gone.
    #[must_use]
    pub fn of_runner(port: u16, wanted_up: bool, read: &HealthRead) -> Self {
        match (read, wanted_up) {
            (HealthRead::Answers, true) | (HealthRead::Refused, false) => Self::verified(read),
            (HealthRead::Refused, true) => Self::differs(
                Cause::Host,
                ReadValue::flag(false),
                format!("nothing answers /health on port {port} after the runner was brought up"),
            ),
            (HealthRead::Answers, false) => Self::differs(
                Cause::Host,
                ReadValue::flag(true),
                format!("a runner still answers /health on port {port} after it was taken down"),
            ),
            (HealthRead::Inconclusive(why), true) => Self::unread(format!(
                "/health on port {port} gave no answer to go on after the runner was brought \
                 up: {why}"
            )),
            (HealthRead::Inconclusive(why), false) => Self::unread(format!(
                "port {port} was not refused after the runner was taken down, so it cannot be \
                 said to be gone: {why}"
            )),
        }
    }

    /// `said`, then one line that says what the fields say.
    #[must_use]
    pub fn text(&self, said: &str) -> String {
        let verified = self.is_verified();
        match self.why() {
            None => format!("{said}\nverified: {verified}"),
            Some(why) => format!("{said}\nverified: {verified} — {why}"),
        }
    }

    /// The fields of a tool's structured result. `ok` is true: a tool
    /// whose act failed answers with an error instead.
    #[must_use]
    pub fn fields(&self) -> serde_json::Value {
        let mut fields =
            serde_json::json!({ "ok": true, "verified": self.is_verified(), "why": self.why() });
        if let Some(took) = self.looked {
            let ms = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
            fields["lookedMs"] = ms.into();
        }
        fields
    }
}

impl From<Unverified> for ReadBack {
    fn from(unverified: Unverified) -> Self {
        Self {
            not_verified: Some(unverified),
            looked: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_sdk::KeyAsks;

    #[test]
    fn the_read_outcome_leaves_the_tool_output_unchanged() {
        let value = ReadValue::flag(false);
        let unread = ReadBack::unread("x");
        let differs = ReadBack::differs(Cause::App, value.clone(), "x");
        let matched = ReadBack::verified(&value);
        assert_eq!(unread.read_outcome(), ReadOutcome::Unread);
        assert_eq!(differs.read_outcome(), ReadOutcome::Differs);
        assert_eq!(matched.read_outcome(), ReadOutcome::Matched);
        assert_eq!(differs.fields(), unread.fields());
        assert_eq!(differs.text("acted"), unread.text("acted"));
        assert_eq!(differs.read(), Some(&value));
        assert_eq!(
            differs.fields(),
            serde_json::json!({ "ok": true, "verified": false, "why": "x" })
        );
    }

    type Looked = Result<(FieldRead, looked::Ended), String>;

    /// A field last read when the bound had passed.
    fn value(v: Option<&str>) -> Looked {
        let field = FieldRead {
            value: v.map(str::to_string),
            placeholder: None,
        };
        Ok((field, looked::Ended::Bound))
    }

    #[test]
    fn other_text_is_said_as_the_looking_ended() {
        let other = |ended| value(Some("HUNTER2")).map(|(field, _)| (field, ended));
        let settled = ReadBack::of_fill("hunter2", other(looked::Ended::Settled));
        let at_the_bound = ReadBack::of_fill("hunter2", other(looked::Ended::Bound));
        assert_eq!(
            settled.why(),
            Some(
                "the field reads back 7 characters that are not the ones typed and read the \
                 same at two looks in a row"
            )
        );
        assert_eq!(
            at_the_bound.why(),
            Some(
                "the field reads back 7 characters that are not the ones typed after looking \
                 until the 3 s bound"
            )
        );
        assert_eq!(settled.read_outcome(), ReadOutcome::Differs);
        assert_eq!(settled.read(), Some(&ReadValue::chars(7)));
        assert_eq!(at_the_bound.read_outcome(), ReadOutcome::Unread);
        assert_eq!(at_the_bound.read(), None);
    }

    #[test]
    fn verified_has_no_why_and_unverified_always_has_one() {
        let yes = ReadBack::verified("read");
        assert_eq!(
            yes.fields(),
            serde_json::json!({ "ok": true, "verified": true, "why": null })
        );
        assert_eq!(yes.text("tapped: id=a"), "tapped: id=a\nverified: true");
        let no = ReadBack::unread(SWIPE);
        assert_eq!(
            no.fields(),
            serde_json::json!({ "ok": true, "verified": false, "why": SWIPE })
        );
        assert_eq!(
            no.text("swiped"),
            "swiped\nverified: false — a swipe names no target to read back"
        );
    }

    /// The three sentences are the ones the command line reads, and say
    /// what they said.
    #[test]
    fn the_reasons_are_the_command_lines() {
        assert_eq!(SWIPE, "a swipe names no target to read back");
        assert_eq!(DRAG, "where a drop lands is the app's to decide");
        // said for keys this crate reads nothing around, back among them
        // where it is sent as a key: it claims no read of the screen
        assert_eq!(
            PRESS_KEY,
            "a device button, a key on Android and a key on a device whose runner reports no \
             keyboard state leave nothing that can be read; on an iPhone or iPad the focused \
             element is read before and after the key"
        );
    }

    #[test]
    fn a_key_is_verified_only_by_focus_read_on_another_element() {
        use smix_sdk::{AfterKey, SentAs};
        // the state as the runner's /keyboard-state answers it
        let state = |focused: Option<&str>| {
            let focused = focused
                .map(|id| serde_json::json!({"identifier": id, "label": id, "role": "button"}));
            serde_json::from_value(serde_json::json!({
                "hardwareKeyboard": "connected", "device": "simulator", "udid": "U",
                "focused": focused, "focusRead": true,
            }))
            .expect("a keyboard state")
        };
        let pressed = |before: Option<&str>, after: Option<&str>| KeyPressed {
            sent_as: SentAs::HardwareKey,
            before: Some(state(before)),
            after: AfterKey::Read(state(after)),
            hardware_keyboard_set: true,
            asks: KeyAsks::FocusMoves,
            looked: None,
        };
        assert_eq!(
            ReadBack::of_key(Some(&pressed(Some("one"), Some("two")))),
            ReadBack::verified("read")
        );
        assert_eq!(
            ReadBack::of_key(Some(&pressed(Some("two"), Some("two")))),
            ReadBack::unread(
                "the focused element is the same before and after the key (the button \"two\"), after looking until the 3 s bound; what else the \
                 key did is the app's state"
            )
        );
        // the key went out and the read after it failed: said, not an error
        let failed = KeyPressed {
            sent_as: SentAs::HardwareKey,
            before: Some(state(Some("one"))),
            after: AfterKey::Unread("runner /keyboard-state answered 500".into()),
            hardware_keyboard_set: true,
            asks: KeyAsks::FocusMoves,
            looked: None,
        };
        assert_eq!(
            ReadBack::of_key(Some(&failed)),
            ReadBack::unread(
                "the key was sent, and the keyboard state could not be read after it: runner \
                 /keyboard-state answered 500"
            )
        );
        let unread = KeyPressed {
            sent_as: SentAs::DeviceButton,
            before: None,
            after: AfterKey::NotAsked,
            hardware_keyboard_set: true,
            asks: KeyAsks::FocusMoves,
            looked: None,
        };
        assert_eq!(ReadBack::of_key(Some(&unread)), ReadBack::unread(PRESS_KEY));
        assert_eq!(ReadBack::of_key(None), ReadBack::unread(PRESS_KEY));
    }

    #[test]
    fn a_touch_is_verified_only_by_a_confirmed_landing() {
        assert_eq!(
            ReadBack::of_touch(&ActVerdict::Confirmed),
            ReadBack::verified("read")
        );
        let unconfirmable = ReadBack::of_touch(&ActVerdict::Unconfirmable("no chain".into()));
        assert_eq!(unconfirmable, ReadBack::unread("no chain"));
        let missed = ReadBack::of_touch(&ActVerdict::Missed("landed on id=b".into()));
        assert!(!missed.is_verified());
        assert!(missed.why().is_some_and(|w| w.contains("landed on id=b")));
    }

    #[test]
    fn a_fill_is_verified_by_the_same_text_and_never_repeats_it() {
        let typed = "hunter2-secret";
        assert_eq!(
            ReadBack::of_fill(typed, value(Some(typed))),
            ReadBack::verified("read")
        );
        let cases: [(Looked, &str); 5] = [
            (value(Some("hunter2")), "7 characters where 14 were typed"),
            (
                value(Some("hunter2-secreT")),
                "14 characters that are not the ones typed",
            ),
            (
                value(Some("••••••••••••••")),
                "masked (14 characters, 14 typed)",
            ),
            (value(None), "no value in the tree"),
            (
                Err("runner gone".into()),
                "could not be read after the fill: runner gone",
            ),
        ];
        let mut walked = 0;
        for (read, said) in cases {
            let back = ReadBack::of_fill(typed, read);
            assert!(!back.is_verified(), "{back:?}");
            let why = back.why().expect("an unverified fill says why");
            assert!(why.contains(said), "{why}");
            assert!(!why.contains("hunter2"), "the text came back out: {why}");
            walked += 1;
        }
        assert_eq!(walked, 5);
    }

    #[test]
    fn a_field_that_reads_back_its_placeholder_is_an_empty_field() {
        let shows_placeholder = || {
            let field = FieldRead {
                value: Some("Search".into()),
                placeholder: Some("Search".into()),
            };
            Ok((field, looked::Ended::Bound))
        };
        // the input was dropped: the field is empty and shows its placeholder
        let cases = [("Search", "6 were typed"), ("abc", "3 were typed")];
        let mut walked = 0;
        for (typed, said) in cases {
            let dropped = ReadBack::of_fill(typed, shows_placeholder());
            assert!(
                !dropped.is_verified(),
                "{typed:?} typed, the placeholder read back, and it was taken as the text"
            );
            let why = dropped.why().expect("an unverified fill says why");
            assert!(why.contains("its placeholder"), "{why}");
            assert!(why.contains(said), "{why}");
            assert!(!why.contains("Search"), "the text came back out: {why}");
            walked += 1;
        }
        assert_eq!(walked, 2);
        // emptied: the placeholder is what an empty field reads as
        assert_eq!(
            ReadBack::of_fill("", shows_placeholder()),
            ReadBack::verified("read")
        );
        // another placeholder: the value is the field's own text
        let filled = FieldRead {
            value: Some("Search".into()),
            placeholder: Some("Find".into()),
        };
        assert_eq!(
            ReadBack::of_fill("Search", Ok((filled, looked::Ended::Answered))),
            ReadBack::verified("read")
        );
    }

    #[test]
    fn an_app_is_verified_by_the_simulators_list_of_running_apps() {
        let b = "com.example.app";
        assert_eq!(
            ReadBack::of_app(b, true, Ok(true)),
            ReadBack::verified("read")
        );
        assert_eq!(
            ReadBack::of_app(b, false, Ok(false)),
            ReadBack::verified("read")
        );
        let not_up = ReadBack::of_app(b, true, Ok(false));
        assert!(
            not_up
                .why()
                .is_some_and(|w| w.contains("is not among") && w.contains(b))
        );
        let still_up = ReadBack::of_app(b, false, Ok(true));
        assert!(
            still_up
                .why()
                .is_some_and(|w| w.contains("is still among") && w.contains(b))
        );
        for wanted in [true, false] {
            let unread = ReadBack::of_app(b, wanted, Err("simctl exited 1".into()));
            assert!(!unread.is_verified());
            assert!(unread.why().is_some_and(|w| w.contains("simctl exited 1")));
        }
    }

    #[test]
    fn a_runner_is_up_when_its_port_answers_and_gone_only_when_it_refuses() {
        let up = ReadBack::of_runner(22087, true, &HealthRead::Answers);
        assert_eq!(up, ReadBack::verified("read"));
        let gone = ReadBack::of_runner(22087, false, &HealthRead::Refused);
        assert_eq!(gone, ReadBack::verified("read"));
        let silent = ReadBack::of_runner(22087, true, &HealthRead::Refused);
        assert!(
            silent
                .why()
                .is_some_and(|w| w.contains("nothing answers") && w.contains("22087"))
        );
        let still = ReadBack::of_runner(22087, false, &HealthRead::Answers);
        assert!(
            still
                .why()
                .is_some_and(|w| w.contains("still answers") && w.contains("22087"))
        );
    }

    #[test]
    fn a_health_read_that_did_not_conclude_verifies_neither_up_nor_down() {
        let timed_out = HealthRead::Inconclusive("no status line within 2s".into());
        let mut walked = 0;
        for wanted_up in [true, false] {
            let back = ReadBack::of_runner(22087, wanted_up, &timed_out);
            assert!(
                !back.is_verified(),
                "wanted_up={wanted_up}: a read that timed out was taken as an answer"
            );
            let why = back.why().expect("an unverified read says why");
            assert!(why.contains("no status line within 2s"), "{why}");
            assert!(why.contains("22087"), "{why}");
            walked += 1;
        }
        assert_eq!(walked, 2);
    }
}
