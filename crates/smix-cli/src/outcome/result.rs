//! What a command that changes state prints with `--json`: whether it did
//! what was asked, and whether what it changed was read back.

use super::changes::{Read, ReadInPart, Unread};
use super::read_once::ReadOnce;
pub(crate) use super::verified::Verified;
use super::{ExitAsked, Fields};
use crate::settings_cmd::miss::Miss;
use serde::Serialize;
use serde::ser::{SerializeMap, SerializeStruct};
use smix_error::Cause;
use smix_runner_wire::ReadOutcome;
use smix_simctl::registry::DeviceKind;
use std::sync::atomic::Ordering;
use std::time::Duration;

mod once;
mod read_at;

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
    read_from: Option<super::read_from::ReadFrom>,
    verified: Verified,
    /// How long the read back looked, when it read the device again until
    /// what was asked held, the read settled or the bound passed.
    looked: Option<Duration>,
    /// The read-back whose answer can be undone, when one was made, and
    /// its platform where the command knows it without a device.
    read_once: Option<ReadOnce>,
    /// The command's own text already says the change was not verified.
    noted: bool,
    /// Each setting that did not read as asked, in the order asked.
    misses: Vec<Miss>,
    /// The fields the command printed before it had a result, beside it.
    own: Object,
}

const READ_OUTCOME: &str = "readOutcome";
const LAST_READS: &str = "lastReads";
const READ: &str = "read";
const ALLOWED_BY: &str = "allowedBy";
const MISSES: &str = "misses";

/// The names a result's own fields have.
const RESULT_FIELDS: [&str; 15] = [
    "ok",
    "cause",
    "device",
    "verb",
    "before",
    "after",
    "verified",
    "why",
    READ_OUTCOME,
    LAST_READS,
    READ,
    ALLOWED_BY,
    MISSES,
    "lookedMs",
    "readOnce",
];

impl Serialize for Outcome {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let (verified, why) = (
            self.verified.read_outcome() == ReadOutcome::Matched,
            self.verified.why(),
        );
        let fails = self.ok && self.verified.fails();
        let cause = if fails {
            self.verified.whose()
        } else {
            self.cause
        };
        let mut result = to.serialize_map(None)?;
        result.serialize_entry("ok", &(self.ok && !fails))?;
        if let Some(cause) = cause {
            result.serialize_entry("cause", cause.as_str())?;
        }
        result.serialize_entry("device", &self.device)?;
        result.serialize_entry("verb", self.verb)?;
        result.serialize_entry("before", &self.before)?;
        result.serialize_entry("after", &self.after)?;
        result.serialize_entry("verified", &verified)?;
        result.serialize_entry("why", &why)?;
        result.serialize_entry(READ_OUTCOME, &self.verified.read_outcome())?;
        if let Some(reads) = self.verified.last_reads() {
            result.serialize_entry(LAST_READS, reads)?;
        }
        if let Some(read) = self.verified.read() {
            result.serialize_entry(READ, read)?;
        }
        if let Some(switch) = self.verified.allowed_by() {
            result.serialize_entry(ALLOWED_BY, switch)?;
        }
        if !self.misses.is_empty() {
            result.serialize_entry(MISSES, &self.misses)?;
        }
        let kind = self.device.as_ref().map(|d| d.kind);
        if verified && super::read_once::says(self.read_once, kind) {
            result.serialize_entry("readOnce", &true)?;
        }
        if let Some(took) = self.looked {
            let ms = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
            result.serialize_entry("lookedMs", &ms)?;
        }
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
        looked: None,
        read_once: None,
        noted,
        misses: Vec::new(),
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

    /// The state read after the change, and where, for a setting written.
    pub(crate) fn after<T: Fields>(mut self, fields: &T) -> Self {
        let mut after = state(fields);
        after.extend(
            self.read_from
                .map(|from| ("read".into(), from.word().into())),
        );
        self.after = Some(after);
        self
    }

    /// How long the read back looked for what was asked. Only a read back
    /// that reads again until an answer has it; one read once has `None`.
    pub(crate) fn looked(mut self, took: Option<Duration>) -> Self {
        self.looked = took;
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

    /// The settings that did not read as asked, each as a row of its own.
    pub(crate) fn misses(mut self, rows: &[Miss]) -> Self {
        self.misses = rows.to_vec();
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

    /// The line on stderr of a result that fails its command.
    fn failure_line(&self) -> Option<String> {
        // a command that noted it says its failure itself
        let fails = self.ok && self.verified.fails() && !self.noted;
        fails.then(|| format!("error: {}", self.verified.why().unwrap_or_default()))
    }

    fn print_asking(self, asked: &ExitAsked, code_of: fn(&Verified) -> u8) {
        // checked without --json as well, where most runs are made
        printed_by_its_command(super::running(), self.verb);
        if self.ok {
            asked.record(code_of(&self.verified));
        }
        if !super::json() {
            if let Some(line) = self.failure_line() {
                eprintln!("{line}");
            } else if let Some(line) = self.text_line() {
                println!("{line}");
            }
            return;
        }
        super::ANSWERED.store(true, Ordering::Relaxed);
        super::put(&self, true);
    }
}

#[cfg(test)]
mod tests;
