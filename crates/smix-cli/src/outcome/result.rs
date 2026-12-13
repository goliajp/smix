//! What a command that changes state prints with `--json`: whether it did
//! what was asked, and whether what it changed was read back.

use super::changes::{Read, ReadAt, ReadInPart, Unread};
use super::read_from::ReadFrom;
pub(crate) use super::verified::Verified;
use super::{ExitAsked, Fields};
use serde::Serialize;
use serde::ser::{SerializeMap, SerializeStruct};
use smix_error::Cause;
use smix_runner_wire::ReadOutcome;
use smix_simctl::registry::DeviceKind;
use std::sync::atomic::Ordering;

/// The device a command acted on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    pub(crate) id: String,
    pub(crate) kind: DeviceKind,
}

impl Serialize for Device {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut device = to.serialize_struct("Device", 2)?;
        device.serialize_field("id", &self.id)?;
        device.serialize_field("kind", super::device_kind_word(self.kind))?;
        device.end()
    }
}

type Object = serde_json::Map<String, serde_json::Value>;

/// One command's result. Built from the command's constant in
/// [`super::changes`], so a command that cannot read its change back has
/// no way to say it did.
#[derive(Debug)]
#[must_use = "a result says nothing until it is printed"]
pub(crate) struct Outcome {
    ok: bool,
    /// Whose failure it is; there when the command did not do what was asked.
    cause: Option<Cause>,
    device: Option<Device>,
    verb: &'static str,
    before: Option<Object>,
    after: Option<Object>,
    /// Where a setting the command wrote was read back, said in `after`.
    read_from: Option<ReadFrom>,
    verified: Verified,
    /// The command's own text already says the change was not verified.
    noted: bool,
    /// The fields the command printed before it had a result, beside it.
    own: Object,
}

/// The names a result's own fields have.
const RESULT_FIELDS: [&str; 8] = [
    "ok", "cause", "device", "verb", "before", "after", "verified", "why",
];

impl Serialize for Outcome {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let (verified, why) = (
            self.verified.read_outcome() == ReadOutcome::Matched,
            self.verified.why(),
        );
        let mut result = to.serialize_map(None)?;
        result.serialize_entry("ok", &self.ok)?;
        if let Some(cause) = self.cause {
            result.serialize_entry("cause", cause.as_str())?;
        }
        result.serialize_entry("device", &self.device)?;
        result.serialize_entry("verb", self.verb)?;
        result.serialize_entry("before", &self.before)?;
        result.serialize_entry("after", &self.after)?;
        result.serialize_entry("verified", &verified)?;
        result.serialize_entry("why", &why)?;
        for (name, value) in &self.own {
            result.serialize_entry(name, value)?;
        }
        result.end()
    }
}

/// The reason given when the one handed in is empty. A result is built
/// after the command has acted, often from an error's own words; one that
/// said nothing must not end the command without a result.
fn stated(why: String) -> String {
    if why.trim().is_empty() {
        "what was read to tell gave no reason (an error with no words); smix has none to add".into()
    } else {
        why
    }
}

fn done(verb: &'static str, device: Option<Device>, verified: Verified, noted: bool) -> Outcome {
    let verified = verified.reworded(stated);
    Outcome {
        ok: true,
        cause: None,
        device,
        verb,
        before: None,
        after: None,
        read_from: None,
        verified,
        noted,
        own: Object::new(),
    }
}

impl Read {
    /// The command did what was asked; `verified` is what reading it back
    /// found. `device` is `None` for a command that acts on no device.
    pub(crate) fn done(&self, device: Option<Device>, verified: Verified) -> Outcome {
        done(self.verb(), device, verified, false)
    }
}

impl ReadAt {
    /// The command did what was asked; `verified` is what reading back the
    /// setting it wrote found.
    pub(crate) fn done(&self, device: Option<Device>, verified: Verified) -> Outcome {
        Outcome {
            read_from: Some(self.from()),
            ..done(self.verb(), device, verified, false)
        }
    }
}

impl Unread {
    /// The command did what was asked, and nothing can read it back.
    pub(crate) fn done(&self, device: Option<Device>) -> Outcome {
        let why = Verified::unread(self.why());
        done(self.verb(), device, why, true)
    }
}

impl ReadInPart {
    /// The command did what was asked, in a case where it is read back.
    pub(crate) fn read(&self, device: Option<Device>, verified: Verified) -> Outcome {
        done(self.verb(), device, verified, false)
    }

    /// The command did what was asked, in a case nothing can read back.
    pub(crate) fn unread(&self, device: Option<Device>) -> Outcome {
        let why = Verified::unread(self.why());
        done(self.verb(), device, why, true)
    }
}

/// # Panics
///
/// In a build with debug assertions, when `verb`'s result is printed
/// while another command runs: the result was built from another
/// command's constant. A release build prints it: the command has acted
/// by then, and a result under the wrong name tells more than none.
fn printed_by_its_command(running: Option<&str>, verb: &str) {
    if let Some(running) = running {
        debug_assert_eq!(running, verb, "a result is printed by the command it names");
    }
}

/// `fields` as an object with something in it.
///
/// # Panics
///
/// When it is empty or not an object: a state that was not read is left
/// out, which is a mistake in the command and not something a run causes.
fn state<T: Fields>(fields: &T) -> Object {
    let serde_json::Value::Object(object) =
        serde_json::to_value(fields).expect("a command's fields serialize")
    else {
        panic!("a state read before or after a change is an object");
    };
    assert!(
        !object.is_empty(),
        "a state that was not read is left out, not written as an empty object"
    );
    object
}

impl Outcome {
    /// The state read before the change.
    pub(crate) fn before<T: Fields>(mut self, fields: &T) -> Self {
        self.before = Some(state(fields));
        self
    }

    /// The state read after the change, with where it was read when the
    /// command reads back a setting it wrote.
    ///
    /// # Panics
    ///
    /// When such a command's own fields name `read`.
    pub(crate) fn after<T: Fields>(mut self, fields: &T) -> Self {
        let mut after = state(fields);
        if let Some(from) = self.read_from {
            let before = after.insert("read".into(), from.word().into());
            assert!(before.is_none(), "a command's after already names `read`");
        }
        self.after = Some(after);
        self
    }

    /// The state read after the change, when a read was made.
    pub(crate) fn after_read<T: Fields>(self, fields: Option<&T>) -> Self {
        match fields {
            Some(read) => self.after(read),
            None => self,
        }
    }

    /// The fields this command's `--json` had before it printed a result,
    /// on the same level as the result's.
    ///
    /// # Panics
    ///
    /// When one of them has a result field's name.
    pub(crate) fn with<T: Fields>(mut self, fields: &T) -> Self {
        let own = state(fields);
        if let Some(taken) = own.keys().find(|k| RESULT_FIELDS.contains(&k.as_str())) {
            panic!("a command's own field is named `{taken}`, which the result has");
        }
        self.own.extend(own);
        self
    }

    /// The command did not do what was asked, and exits non-zero: the
    /// change is not there to verify either. `cause` is whose failure it
    /// is, said by the place that knows why it failed.
    pub(crate) fn failed(mut self, cause: Cause, why: String) -> Self {
        self.ok = false;
        self.cause = Some(cause);
        self.verified = Verified::unread(stated(why));
        self
    }

    /// The command's text already says the change was not verified, so the
    /// text mode adds no line of its own.
    pub(crate) fn noted(mut self) -> Self {
        self.noted = true;
        self
    }

    /// Print the result: with `--json` the object; in text, one line when
    /// a change that is read back was not verified and the command's own
    /// text has not said so.
    ///
    /// # Panics
    ///
    /// When the result was built from another command's constant.
    pub(crate) fn print(self) {
        self.print_asking(&super::EXIT_ASKED, super::exit_code);
    }

    fn text_line(&self) -> Option<String> {
        if let (false, Some(why)) = (self.noted, self.verified.why()) {
            Some(format!("  not verified: {why}"))
        } else {
            None
        }
    }

    fn print_asking(self, asked: &ExitAsked, code_of: fn(&Verified) -> u8) {
        // checked without --json as well, where most runs are made
        printed_by_its_command(super::running(), self.verb);
        if self.ok {
            asked.record(code_of(&self.verified));
        }
        if !super::json() {
            if let Some(line) = self.text_line() {
                println!("{line}");
            }
            return;
        }
        super::ANSWERED.store(true, Ordering::Relaxed);
        super::put(&self, true);
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes;
    use super::*;

    fn printed(outcome: &Outcome) -> String {
        serde_json::to_string(outcome).expect("a result serializes")
    }

    #[test]
    fn a_verified_result_has_no_reason_and_nulls_where_nothing_was_read() {
        let said = printed(&changes::TAP.done(None, Verified::read_in_a_test()));
        assert_eq!(
            said,
            r#"{"ok":true,"device":null,"verb":"tap","before":null,"after":null,"verified":true,"why":null}"#
        );
    }

    #[test]
    fn an_unread_change_gives_the_table_s_reason() {
        let device = Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        };
        let said = printed(&changes::SWIPE.done(Some(device)));
        assert_eq!(
            said,
            r#"{"ok":true,"device":{"id":"emulator-5998","kind":"emulator"},"verb":"swipe","before":null,"after":null,"verified":false,"why":"a swipe names no target to read back"}"#
        );
        let said = printed(&changes::PRESS_KEY.unread(None));
        assert!(said.contains(r#""verified":false,"why":"a device button, a key on Android"#));
        let said = printed(&changes::PRESS_KEY.read(None, Verified::read_in_a_test()));
        assert!(said.ends_with(r#""verified":true,"why":null}"#), "{said}");
    }

    /// `after.read` is the row's word on a command that reads back a
    /// setting it wrote, absent on any other, and never makes an `after`
    /// of its own where nothing was read.
    #[test]
    fn only_a_setting_read_back_where_it_was_written_says_where() {
        let said = |o: Outcome| serde_json::to_value(&o).expect("a result serializes");
        let state = crate::outcome::fields!({ "state": "granted" });
        let read = said(
            changes::SIM_PERMISSION
                .done(None, Verified::read_in_a_test())
                .after(&state),
        );
        assert_eq!(
            read["after"],
            serde_json::json!({ "state": "granted", "read": "grant-record" })
        );
        let launched = said(
            changes::SIM_LAUNCH
                .done(None, Verified::read_in_a_test())
                .after(&state),
        );
        assert_eq!(launched["after"], serde_json::json!({ "state": "granted" }));
        let unread = said(changes::SIM_PERMISSION.done(None, Verified::unread("x")));
        assert!(unread["after"].is_null(), "{unread}");
    }

    #[test]
    fn unread_and_differs_print_the_same_json() {
        use smix_runner_wire::ReadValue;

        let why = "reads back at 800x600 dp";
        let differs = Verified::differs(
            Cause::Device,
            ReadValue::of(serde_json::json!({ "widthDp": 400 })),
            why,
        );
        for verified in [differs, Verified::unread(why)] {
            let read = changes::WINDOW_SIZE
                .done(None, verified)
                .before(&crate::outcome::fields!({ "widthDp": 400 }))
                .after(&crate::outcome::fields!({ "widthDp": 800 }));
            assert_eq!(
                printed(&read),
                r#"{"ok":true,"device":null,"verb":"window-size","before":{"widthDp":400},"after":{"read":"runner-set-value","widthDp":800},"verified":false,"why":"reads back at 800x600 dp"}"#
            );
        }
    }

    #[test]
    fn a_failure_is_never_verified() {
        let failed = changes::SIM_BOOT
            .done(None, Verified::read_in_a_test())
            .failed(Cause::Device, "the device went offline".into());
        let said = printed(&failed);
        assert!(
            said.starts_with(r#"{"ok":false,"cause":"device","device":null,"#),
            "{said}"
        );
        assert!(
            said.ends_with(r#""verified":false,"why":"the device went offline"}"#),
            "{said}"
        );
    }

    #[test]
    fn printing_records_a_code_for_the_successful_result_only() {
        use smix_runner_wire::ReadValue;
        use std::process::ExitCode;

        let differs = || Verified::differs(Cause::Device, ReadValue::flag(true), "x");
        let code_of =
            |verified: &Verified| u8::from(verified.read_outcome() == ReadOutcome::Differs);
        let asked = ExitAsked::new();
        changes::WINDOW_SIZE
            .done(None, differs())
            .print_asking(&asked, code_of);
        assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::from(1));

        let asked = ExitAsked::new();
        changes::WINDOW_SIZE
            .done(None, differs())
            .failed(Cause::Device, "x".into())
            .print_asking(&asked, |_| 1);
        assert_eq!(asked.exit(ExitCode::SUCCESS), ExitCode::SUCCESS);
    }

    #[test]
    fn unverified_text_uses_the_words_unless_the_command_already_noted_it() {
        use smix_runner_wire::ReadValue;

        let differs = || Verified::differs(Cause::Device, ReadValue::flag(true), "x");
        let text = |read| changes::WINDOW_SIZE.done(None, read);
        assert_eq!(
            text(differs()).text_line().as_deref(),
            Some("  not verified: x")
        );
        assert_eq!(
            text(Verified::unread("x")).text_line().as_deref(),
            Some("  not verified: x")
        );
        assert_eq!(text(Verified::read_in_a_test()).text_line(), None);
        assert_eq!(text(differs()).noted().text_line(), None);
    }

    #[test]
    fn a_command_s_own_fields_sit_beside_the_result_s() {
        let said = printed(
            &changes::MIGRATE
                .done(None)
                .with(&crate::outcome::fields!({ "warnings": ["one"] })),
        );
        assert!(
            said.starts_with(r#"{"ok":true,"device":null,"verb":"migrate","#),
            "{said}"
        );
        assert!(
            said.ends_with(r#"not by reading a device","warnings":["one"]}"#),
            "{said}"
        );
    }

    #[test]
    #[should_panic(expected = "named `verified`, which the result has")]
    fn an_own_field_cannot_take_a_result_field_s_name() {
        let _ = changes::MIGRATE
            .done(None)
            .with(&crate::outcome::fields!({ "verified": true }));
    }

    /// An empty reason used to end the command in a panic, after it had
    /// acted and before it printed; the reason is an error's words at
    /// several places, and those are not always there.
    #[test]
    fn a_no_without_a_reason_still_ends_in_a_result_that_says_so() {
        let said = serde_json::to_string(&changes::TAP.done(None, Verified::unread("  ")))
            .expect("a result");
        assert!(
            said.contains(r#""verified":false,"why":"what was read to tell gave no reason"#),
            "{said}"
        );
        let failed = changes::TAP
            .done(None, Verified::unread("x"))
            .failed(Cause::Unknown, String::new());
        let said = serde_json::to_string(&failed).expect("a result");
        assert!(
            said.contains(r#""ok":false"#) && said.contains("gave no reason"),
            "{said}"
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a result is printed by the command it names")]
    fn a_result_printed_under_another_command_is_refused() {
        printed_by_its_command(Some("sim boot"), "tap");
    }

    #[test]
    fn a_result_is_printed_by_its_own_command_or_where_no_command_line_was_read() {
        printed_by_its_command(Some("tap"), "tap");
        printed_by_its_command(None, "tap");
    }

    #[test]
    #[should_panic(expected = "not written as an empty object")]
    fn a_state_with_nothing_in_it_is_refused() {
        let _ = changes::TAP
            .done(None, Verified::read_in_a_test())
            .after(&crate::outcome::fields!({}));
    }
}
