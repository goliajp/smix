//! What a command that failed prints with `--json`: whose failure it is,
//! its code and message, and the screen it failed on when one was read.

use super::Fields;
use super::result::Device;
use serde::Serialize;
use serde::ser::SerializeMap;
use smix_error::{Cause, FailureCode};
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
}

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
        }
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
            verb,
            device: crate::runner_target::acted_on(),
            failure: self,
        };
        super::put(&printed, !super::STREAMED.load(Ordering::Relaxed));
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
pub(super) struct Printed<'a> {
    pub(super) verb: &'a str,
    pub(super) device: Option<Device>,
    pub(super) failure: &'a Failure,
}

impl Fields for Printed<'_> {}

impl Serialize for Printed<'_> {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let f = self.failure;
        let screen = f.screen.as_ref();
        let mut said = to.serialize_map(None)?;
        said.serialize_entry("ok", &false)?;
        said.serialize_entry("device", &self.device)?;
        said.serialize_entry("verb", self.verb)?;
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
        said.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_selector_resolver::failure::FailureInit;

    fn printed(failure: &Failure) -> serde_json::Value {
        serde_json::to_value(Printed {
            verb: "tap",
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
