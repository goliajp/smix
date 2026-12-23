//! Whether a tool that changed something read the change back.
//!
//! `verified` is true only when something was read after the act and read
//! as asked: where a touch landed, a field's value, the simulator's list of
//! running apps, the runner's port. A tool whose change leaves nothing to
//! read answers `verified: false` and says why, in the words the command
//! line uses for the same command.

use crate::Released;
use serde_json::{Map, Value, json};
use smix_capsule::HealthRead;
use smix_driver::keyboard_left::{self, KeyboardLeft};
use smix_runner_wire::{ReadOutcome, ReadValue};
use smix_sdk::looked::Unverified;
use smix_sdk::{ActVerdict, BackPressed, Cause, ClearedApp, FailureCode, KeyPressed, TypedRead};
use std::time::Duration;

/// Why `smix_swipe` and `smix_drag` are never verified, why
/// `smix_clear_app_data` is not on Android, and why
/// `smix_press_key` is not where no focus was read around the key: the
/// sentences the command line gives for the same.
pub use smix_input::unread::{APP_DATA, DRAG, PRESS_KEY, SWIPE};

/// Why `smix_long_press` on a named element is not verified: the check is
/// made, and only its failure reaches the caller.
pub const LONG_PRESS: &str = "where the press landed was checked and a miss would have failed \
     this call unless SMIX_TAP_HIT_MISMATCH=warn accepts one, but a press with nothing to be compared against returns the same as one that \
     landed on its target";

/// Why `smix_double_tap` on a named element is not verified: as
/// [`LONG_PRESS`], the check is made and only its failure reaches the caller.
pub const DOUBLE_TAP: &str = "where the taps landed was checked and a miss would have failed this \
     call unless SMIX_TAP_HIT_MISMATCH=warn accepts one, but two taps with nothing to be compared against return the same as two that landed \
     on their target";

/// Why `smix_open_url` is never verified.
pub const OPEN_URL: &str = "what a URL opens is the app's or the system's choice";

/// The keys a read-back is said under, spelled once for every surface.
pub use smix_runner_wire::{LAST_READS, READ, READ_OUTCOME};

/// Why a touch at a point or at text found by OCR is not verified.
pub const NO_TARGET: &str =
    "the touch was aimed at a place, not at an element it could be compared with";

/// Why `smix_release` of a device a scope keeps the session off is not
/// verified.
pub const RUNNER_LEFT: &str = "the runner was left as it is, so there was nothing to read back";

/// Why `smix_release` with no device bound is not verified.
pub const NOTHING_BOUND: &str = "nothing was bound, so there was nothing to read back";

/// What a tool that changed something read afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBack {
    not_verified: Option<Unverified>,
    /// How long a read made again until an answer looked; `None` for a
    /// read made once.
    looked: Option<Duration>,
    typed: Map<String, Value>,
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
            typed: Map::new(),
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

    /// The switch that accepted a reading that differs.
    #[must_use]
    pub fn allowed_by(&self) -> Option<&'static str> {
        self.not_verified.as_ref().and_then(Unverified::allowed_by)
    }

    /// Whether the change failed: what was read differs from what was
    /// asked, and no switch accepted it.
    #[must_use]
    pub fn fails(&self) -> bool {
        self.read_outcome() == ReadOutcome::Differs && self.allowed_by().is_none()
    }

    /// A key: verified when the focused element read after it is another
    /// one than before. `pressed` is `None` where the driver reads nothing
    /// around a key; a key with no keyboard state read before it says what
    /// [`KeyPressed::focus_moved`] says, the general reason but for a
    /// device button.
    #[must_use]
    pub fn of_key(pressed: Option<&KeyPressed>) -> Self {
        match pressed.and_then(KeyPressed::focus_moved) {
            Some(Ok(())) => Self::verified(&pressed),
            Some(Err(stayed)) => Self::unread(stayed),
            None => Self::unread(PRESS_KEY),
        }
    }

    /// back: verified when the runner saw a title or the screen change after it, as
    /// [`BackPressed::seen`] judges for every surface.
    #[must_use]
    pub fn of_back(back: &BackPressed) -> Self {
        back.seen()
            .map_or_else(Self::from, |()| Self::verified(back))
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

    /// An app's data cleared: verified when its sandbox was read before the
    /// app started again and nothing of it was on disk.
    #[must_use]
    pub fn of_cleared(cleared: &ClearedApp) -> Self {
        match &cleared.left {
            None => Self::unread(APP_DATA),
            Some(Err(e)) => Self::unread(format!("the read back failed: {e}")),
            Some(Ok(left)) if left.is_empty() => Self::verified(left),
            Some(Ok(left)) => Self::differs(
                Cause::Device,
                ReadValue::of(json!({"paths": left})),
                format!("still on disk: {}", left.join(", ")),
            ),
        }
    }

    /// A keyboard told to go: verified when a read of the tree held none.
    #[must_use]
    pub fn of_keyboard(left: &KeyboardLeft) -> Self {
        match left {
            KeyboardLeft::Gone { .. } => Self::verified(left),
            KeyboardLeft::Stayed { reads, over } => Self::differs(
                Cause::Device,
                ReadValue::flag(true),
                keyboard_left::stayed(*reads, *over),
            ),
            KeyboardLeft::Unread(why) => Self::unread(why.clone()),
        }
    }

    /// What the runner read after typing into a field.
    #[must_use]
    pub fn of_typed(read: &TypedRead) -> Self {
        let mut back = match read.why() {
            None => Self::verified(read),
            Some(why) => match read.last_reads() {
                Some([older, newer]) => Unverified::still_changing(why, older, newer).into(),
                None => Self::unread(why),
            },
        };
        back.typed = Map::from_iter([
            ("before".into(), json!(read.before())),
            ("after".into(), json!(read.after())),
            ("identifiedBy".into(), json!(read.identified_by())),
        ]);
        if let Some(focus) = read.focus_judged() {
            back.typed.insert("focusJudged".into(), json!(focus));
        }
        if let Some(warning) = read.warning() {
            back.typed.insert("warning".into(), json!(warning));
        }
        back
    }

    /// What a launch or stop read of the SDK came to.
    #[must_use]
    pub fn from_verdict(verdict: Result<(), Unverified>) -> Self {
        match verdict {
            Ok(()) => Self::verified(&verdict),
            Err(not) => not.into(),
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

    /// The bound device's `port` once its runner was stopped; not asked when
    /// another device is recorded on it, whose runner may be what answers.
    #[must_use]
    pub fn of_release(port: u16, released: &Released) -> Self {
        let not_asked = match released {
            Released::Apple(stopped) => stopped.port_not_asked(),
            Released::Android => None,
        };
        match not_asked {
            Some(why) => Self::unread(why),
            None => Self::of_runner(port, false, &smix_capsule::read_health(port)),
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
    /// whose act failed, or whose reading differs with no switch that
    /// accepts it, answers with an error instead.
    #[must_use]
    pub fn fields(&self) -> Value {
        let mut fields = self.typed.clone();
        fields.extend([
            ("ok".into(), json!(true)),
            ("verified".into(), json!(self.is_verified())),
            ("why".into(), json!(self.why())),
            (READ_OUTCOME.into(), json!(self.read_outcome())),
        ]);
        if let Some(took) = self.looked {
            let ms = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
            fields.insert("lookedMs".into(), ms.into());
        }
        if let Some(reads) = self.last_reads() {
            fields.insert(LAST_READS.into(), json!(reads));
        }
        if let Some(read) = self.read() {
            fields.insert(READ.into(), json!(read));
        }
        if let Some(switch) = self.allowed_by() {
            fields.insert("allowedBy".into(), json!(switch));
        }
        Value::Object(fields)
    }
}

/// The keys a change that failed carries in its error's `data`, one name
/// each on every tool: `ok` (false), `cause`, `verb` (the tool) and, where
/// a reading decided it, `readOutcome` and `read`, the value read.
#[must_use]
pub fn failed_data(
    verb: &str,
    cause: Cause,
    reading: Option<(ReadOutcome, Option<&ReadValue>)>,
) -> Map<String, Value> {
    let mut data = Map::from_iter([
        ("ok".into(), json!(false)),
        ("cause".into(), json!(cause)),
        ("verb".into(), json!(verb)),
    ]);
    if let Some((outcome, read)) = reading {
        data.insert(READ_OUTCOME.into(), json!(outcome));
        if let Some(read) = read {
            data.insert(READ.into(), json!(read));
        }
    }
    data
}

/// The error `data` of `verb` whose reading differs: the keys of
/// [`failed_data`] and `why`; `None` for a reading that does not differ.
#[must_use]
pub fn differs_data(verb: &str, read: &ReadBack) -> Option<Value> {
    let unverified = read.not_verified.as_ref()?;
    let whose = unverified.whose()?;
    let mut data = failed_data(verb, whose, Some((read.read_outcome(), read.read())));
    data.insert("why".into(), json!(unverified.why()));
    Some(Value::Object(data))
}

impl From<Unverified> for ReadBack {
    fn from(unverified: Unverified) -> Self {
        Self {
            not_verified: Some(unverified),
            looked: None,
            typed: Map::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_sdk::KeyAsks;

    #[test]
    fn differs_and_unread_each_say_what_was_read_back() {
        let value = ReadValue::flag(false);
        let unread = ReadBack::unread("x");
        let differs = ReadBack::differs(Cause::App, value.clone(), "x");
        let matched = ReadBack::verified(&value);
        assert_eq!(unread.read_outcome(), ReadOutcome::Unread);
        assert_eq!(differs.read_outcome(), ReadOutcome::Differs);
        assert_eq!(matched.read_outcome(), ReadOutcome::Matched);
        assert_eq!(differs.text("acted"), unread.text("acted"));
        assert_eq!(differs.read(), Some(&value));
        assert_eq!(
            differs.fields(),
            json!({
                "ok": true, "verified": false, "why": "x", "readOutcome": "differs", "read": false
            })
        );
        assert_eq!(
            unread.fields(),
            json!({ "ok": true, "verified": false, "why": "x", "readOutcome": "unread" })
        );
    }

    #[test]
    fn verified_has_no_why_and_unverified_always_has_one() {
        let yes = ReadBack::verified("read");
        assert_eq!(
            yes.fields(),
            json!({ "ok": true, "verified": true, "why": null, "readOutcome": "matched" })
        );
        assert_eq!(yes.text("tapped: id=a"), "tapped: id=a\nverified: true");
        let no = ReadBack::unread(SWIPE);
        assert_eq!(
            no.fields(),
            json!({ "ok": true, "verified": false, "why": SWIPE, "readOutcome": "unread" })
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
    fn a_launch_or_stop_read_is_answered_as_the_sdk_read_it() {
        assert_eq!(ReadBack::from_verdict(Ok(())), ReadBack::verified("read"));
        let not = Unverified::differs(Cause::App, ReadValue::flag(false), "gone");
        let differs = ReadBack::from_verdict(Err(not.clone()));
        assert_eq!(differs, ReadBack::from(not));
        assert!(differs.fails());
        let unread = ReadBack::from_verdict(Err(Unverified::unread("not asked")));
        assert_eq!(unread.why(), Some("not asked"));
        assert!(!unread.fails());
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
