//! What a command that failed prints with `--json`: whose failure it is,
//! its code and message, and the screen it failed on when one was read.

use super::Fields;
use super::result::Device;
use crate::settings_cmd::miss::Miss;
use serde::Serialize;
use serde::ser::SerializeMap;
use smix_error::{Cause, FailureCode};
use smix_runner_wire::{READ, READ_OUTCOME};
use smix_screen::{ElementSummary, WindowInfo};
use smix_selector_resolver::failure::ExpectationFailure;

type Object = serde_json::Map<String, serde_json::Value>;

/// The screen a failure happened on.
#[derive(Debug)]
struct Screen {
    windows: Vec<WindowInfo>,
    total: Option<usize>,
    elements: Vec<ElementSummary>,
}

/// One command's failure. There is no way to build one without saying
/// whose failure it is.
#[derive(Debug)]
pub(crate) struct Failure {
    cause: Cause,
    code: FailureCode,
    message: String,
    hint: Option<String>,
    /// `None` when the screen was not read.
    screen: Option<Screen>,
    suggestions: Vec<String>,
    /// What the command read after it failed.
    after: Option<Object>,
    /// The command's own fields, beside the failure's.
    own: Object,
    /// The settings that did not read as asked, when the failure is theirs.
    misses: Vec<Miss>,
}

/// The names a failure's own fields have.
const FAILURE_FIELDS: [&str; 14] = [
    "ok",
    "device",
    "verb",
    "cause",
    "code",
    "message",
    "hint",
    "stepIndex",
    "windows",
    "visibleTotal",
    "visibleElements",
    "suggestions",
    "after",
    "misses",
];

impl Failure {
    /// A failure no driver built: the command's own words for it.
    pub(crate) fn said(cause: Cause, code: FailureCode, message: String) -> Self {
        Failure {
            cause,
            code,
            message,
            hint: None,
            screen: None,
            suggestions: Vec::new(),
            after: None,
            own: Object::new(),
            misses: Vec::new(),
        }
    }

    /// The fields this command's answer has when it does not fail, kept
    /// on the same level as the failure's.
    ///
    /// # Panics
    ///
    /// When one of them has a failure field's name: a mistake in the
    /// command.
    pub(crate) fn with(mut self, own: Object) -> Self {
        if let Some(taken) = own.keys().find(|k| FAILURE_FIELDS.contains(&k.as_str())) {
            panic!("a command's own field is named `{taken}`, which the failure has");
        }
        self.own.extend(own);
        self
    }

    /// Whose failure it is.
    pub(crate) fn cause(&self) -> Cause {
        self.cause
    }

    /// Its sentence.
    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    /// Print it as the command's object, for a command that has said the
    /// failure on stderr and ends by an exit code of its own choosing.
    pub(crate) fn print(&self) {
        use std::sync::atomic::Ordering;
        let Some(verb) = super::ASKED.get() else {
            return;
        };
        if super::ANSWERED.swap(true, Ordering::Relaxed) {
            return;
        }
        let printed = Printed {
            verb: Some(verb),
            device: crate::runner_target::acted_on(),
            failure: self,
        };
        super::put(&printed, !super::STREAMED.load(Ordering::Relaxed));
    }

    /// The settings whose reading the failure is: printed as rows, with
    /// the value the first that differs read.
    pub(crate) fn misses(mut self, rows: &[Miss]) -> Self {
        self.misses = rows.to_vec();
        self
    }

    pub(crate) fn missed(&self) -> &[Miss] {
        &self.misses
    }

    /// The state read after the failure.
    pub(crate) fn after(mut self, read: Option<Object>) -> Self {
        self.after = read;
        self
    }
}

impl From<ExpectationFailure> for Failure {
    fn from(e: ExpectationFailure) -> Self {
        // a failure built without a screen has no count and no elements
        let read = e.visible_total.is_some() || !e.visible_elements.is_empty();
        Failure {
            cause: e.cause,
            code: e.code,
            message: e.message,
            hint: e.hint,
            screen: read.then_some(Screen {
                windows: e.windows,
                total: e.visible_total,
                elements: e.visible_elements,
            }),
            suggestions: e.suggestions,
            after: None,
            own: Object::new(),
            misses: Vec::new(),
        }
    }
}

/// Say `why` on stderr as it is and print it as the command's failure;
/// the caller returns the exit code.
pub(crate) fn say(cause: Cause, why: &str) {
    eprintln!("{why}");
    let message = why.strip_prefix("error: ").unwrap_or(why);
    Failure::said(cause, FailureCode::DriverError, message.to_string()).print();
}

/// A failure as its command prints it.
pub(crate) struct Printed<'a> {
    /// `None` for a line whose words reached no command.
    pub(crate) verb: Option<&'a str>,
    pub(crate) device: Option<Device>,
    pub(crate) failure: &'a Failure,
}

impl Fields for Printed<'_> {}

impl Serialize for Printed<'_> {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let f = self.failure;
        let screen = f.screen.as_ref();
        let mut said = to.serialize_map(None)?;
        said.serialize_entry("ok", &false)?;
        said.serialize_entry("device", &self.device)?;
        said.serialize_entry("verb", &self.verb)?;
        said.serialize_entry("cause", f.cause.as_str())?;
        said.serialize_entry("code", &f.code)?;
        said.serialize_entry("message", &f.message)?;
        said.serialize_entry("hint", &f.hint)?;
        // a command is not inside a flow
        said.serialize_entry("stepIndex", &None::<u32>)?;
        said.serialize_entry("windows", &screen.map(|s| &s.windows))?;
        said.serialize_entry("visibleTotal", &screen.and_then(|s| s.total))?;
        said.serialize_entry("visibleElements", &screen.map(|s| &s.elements))?;
        said.serialize_entry("suggestions", &f.suggestions)?;
        if let Some(after) = &f.after {
            said.serialize_entry("after", after)?;
        }
        if !f.misses.is_empty() {
            let top = crate::settings_cmd::result::read_as_asked(&(), &f.misses);
            if let Some(read) = top.read() {
                said.serialize_entry(READ_OUTCOME, &top.read_outcome())?;
                said.serialize_entry(READ, read)?;
            }
            said.serialize_entry("misses", &f.misses)?;
        }
        for (name, value) in &f.own {
            said.serialize_entry(name, value)?;
        }
        said.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_selector_resolver::failure::FailureInit;

    fn printed(failure: &Failure) -> serde_json::Value {
        serde_json::to_value(Printed {
            verb: Some("tap"),
            device: None,
            failure,
        })
        .expect("a failure serializes")
    }

    #[test]
    fn a_failure_with_no_screen_read_has_the_keys_and_nulls_under_them() {
        let said = printed(&Failure::said(
            Cause::Flow,
            FailureCode::DriverError,
            "invalid selector".into(),
        ));
        assert_eq!(
            said,
            serde_json::json!({
                "ok": false, "device": null, "verb": "tap", "cause": "flow",
                "code": "DRIVER_ERROR", "message": "invalid selector", "hint": null,
                "stepIndex": null, "windows": null, "visibleTotal": null,
                "visibleElements": null, "suggestions": []
            })
        );
    }

    #[test]
    fn a_command_s_own_fields_sit_beside_the_failure_s() {
        let own = crate::outcome::fields!({ "found": false, "waitedMs": 40 });
        let said =
            printed(&Failure::said(Cause::Unknown, FailureCode::Timeout, "late".into()).with(own));
        assert_eq!(said["ok"], false);
        assert_eq!(said["cause"], "unknown");
        assert_eq!(said["code"], "TIMEOUT");
        assert_eq!(said["found"], false);
        assert_eq!(said["waitedMs"], 40);
        // the twelve a failure always has and the two given
        assert_eq!(said.as_object().expect("an object").len(), 14);
    }

    #[test]
    #[should_panic(expected = "named `cause`, which the failure has")]
    fn an_own_field_cannot_take_a_failure_field_s_name() {
        let _ = Failure::said(Cause::Unknown, FailureCode::Timeout, "late".into())
            .with(crate::outcome::fields!({ "cause": "app" }));
    }

    #[test]
    fn a_driver_s_failure_keeps_its_cause_code_hint_and_an_empty_screen_that_was_read() {
        let mut built = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "nothing matched".into(),
            hint: Some("look again".into()),
            suggestions: vec!["id:near".into()],
            ..FailureInit::caused_by(Cause::Unknown)
        });
        built.visible_total = Some(0);
        let after = crate::outcome::fields!({ "keyboard": true });
        let said = printed(&Failure::from(built).after(Some(after)));
        assert_eq!(said["cause"], "unknown");
        assert_eq!(said["code"], "ELEMENT_NOT_FOUND");
        assert_eq!(said["hint"], "look again");
        assert_eq!(said["visibleTotal"], 0);
        assert_eq!(said["visibleElements"], serde_json::json!([]));
        assert_eq!(said["windows"], serde_json::json!([]));
        assert_eq!(said["suggestions"], serde_json::json!(["id:near"]));
        assert_eq!(said["after"], serde_json::json!({ "keyboard": true }));
    }
}
