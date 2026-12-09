//! Whether a tool that changed something read the change back.
//!
//! `verified` is true only when something was read after the act and read
//! as asked: where a touch landed, a field's value, the simulator's list of
//! running apps, the runner's port. A tool whose change leaves nothing to
//! read answers `verified: false` and says why, in the words the command
//! line uses for the same command.

use smix_sdk::ActVerdict;

/// Why `smix_swipe` is never verified; `smix swipe` says the same.
pub const SWIPE: &str = "a swipe names no target to read back";

/// Why `smix_drag` is never verified; `smix drag` says the same.
pub const DRAG: &str = "where a drop lands is the app's to decide";

/// Why `smix_press_key` is never verified; `smix press-key` says the same.
pub const PRESS_KEY: &str =
    "most keys change nothing that can be read; back is read (it fails when nothing went back)";

/// Why `smix_long_press` on a named element is not verified: the check is
/// made, and only its failure reaches the caller.
pub const LONG_PRESS: &str = "where the press landed was checked and a miss would have failed \
     this call, but a press with nothing to be compared against returns the same as one that \
     landed on its target";

/// Why a touch at a point or at text found by OCR is not verified.
pub const NO_TARGET: &str =
    "the touch was aimed at a place, not at an element it could be compared with";

/// What a tool that changed something read afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadBack {
    /// The change was read back and read as asked.
    pub verified: bool,
    /// Why not; `None` when `verified` is true.
    pub why: Option<String>,
}

impl ReadBack {
    /// Read back, and as asked.
    #[must_use]
    pub fn verified() -> Self {
        Self {
            verified: true,
            why: None,
        }
    }

    /// Not read back, or read as something else.
    #[must_use]
    pub fn unverified(why: impl Into<String>) -> Self {
        Self {
            verified: false,
            why: Some(why.into()),
        }
    }

    /// A touch on a named element: the hit check is the read-back.
    #[must_use]
    pub fn of_touch(verdict: &ActVerdict) -> Self {
        match verdict {
            ActVerdict::Confirmed => Self::verified(),
            ActVerdict::Missed(what) => Self::unverified(format!("the touch missed: {what}")),
            ActVerdict::Unconfirmable(why) => Self::unverified(why.clone()),
        }
    }

    /// A field after `typed` went into it. `read` is the field's value as
    /// the tree gives it, `None` for a field with no value. The text is
    /// never repeated: only how many characters each side has.
    #[must_use]
    pub fn of_fill(typed: &str, read: Result<Option<String>, String>) -> Self {
        let typed_len = typed.chars().count();
        match read {
            Err(e) => Self::unverified(format!("the field could not be read after the fill: {e}")),
            Ok(None) => Self::unverified("the field has no value in the tree to read back"),
            Ok(Some(value)) if value == typed => Self::verified(),
            Ok(Some(value)) => {
                let read_len = value.chars().count();
                if read_len > 0 && value.chars().all(|c| c == '•') {
                    Self::unverified(format!(
                        "the field shows its value masked ({read_len} characters, \
                         {typed_len} typed), so the text cannot be compared"
                    ))
                } else if read_len == typed_len {
                    Self::unverified(format!(
                        "the field reads back {read_len} characters that are not the ones typed"
                    ))
                } else {
                    Self::unverified(format!(
                        "the field reads back {read_len} characters where {typed_len} were typed"
                    ))
                }
            }
        }
    }

    /// An app after a launch (`wanted_running`) or a stop: `read` is
    /// whether the simulator lists it among its running apps.
    #[must_use]
    pub fn of_app(bundle: &str, wanted_running: bool, read: Result<bool, String>) -> Self {
        match (read, wanted_running) {
            (Err(e), _) => Self::unverified(format!(
                "the simulator's running apps could not be read: {e}"
            )),
            (Ok(true), true) | (Ok(false), false) => Self::verified(),
            (Ok(false), true) => Self::unverified(format!(
                "{bundle} is not among the simulator's running apps after the launch"
            )),
            (Ok(true), false) => Self::unverified(format!(
                "{bundle} is still among the simulator's running apps after the stop"
            )),
        }
    }

    /// A runner after it was brought up (`wanted_up`) or taken down:
    /// `answers` is whether `/health` on `port` answers.
    #[must_use]
    pub fn of_runner(port: u16, wanted_up: bool, answers: bool) -> Self {
        match (answers, wanted_up) {
            (true, true) | (false, false) => Self::verified(),
            (false, true) => Self::unverified(format!(
                "nothing answers /health on port {port} after the runner was brought up"
            )),
            (true, false) => Self::unverified(format!(
                "a runner still answers /health on port {port} after it was taken down"
            )),
        }
    }

    /// `said`, then one line that says what the fields say.
    #[must_use]
    pub fn text(&self, said: &str) -> String {
        match &self.why {
            None => format!("{said}\nverified: {}", self.verified),
            Some(why) => format!("{said}\nverified: {} — {why}", self.verified),
        }
    }

    /// The fields of a tool's structured result. `ok` is true: a tool
    /// whose act failed answers with an error instead.
    #[must_use]
    pub fn fields(&self) -> serde_json::Value {
        serde_json::json!({ "ok": true, "verified": self.verified, "why": self.why })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_has_no_why_and_unverified_always_has_one() {
        let yes = ReadBack::verified();
        assert_eq!(
            yes.fields(),
            serde_json::json!({ "ok": true, "verified": true, "why": null })
        );
        assert_eq!(yes.text("tapped: id=a"), "tapped: id=a\nverified: true");
        let no = ReadBack::unverified(SWIPE);
        assert_eq!(
            no.fields(),
            serde_json::json!({ "ok": true, "verified": false, "why": SWIPE })
        );
        assert_eq!(
            no.text("swiped"),
            "swiped\nverified: false — a swipe names no target to read back"
        );
    }

    /// The three sentences are the command line's, word for word.
    #[test]
    fn the_reasons_are_the_command_lines() {
        assert_eq!(SWIPE, "a swipe names no target to read back");
        assert_eq!(DRAG, "where a drop lands is the app's to decide");
        assert_eq!(
            PRESS_KEY,
            "most keys change nothing that can be read; back is read (it fails when nothing went back)"
        );
    }

    #[test]
    fn a_touch_is_verified_only_by_a_confirmed_landing() {
        assert_eq!(
            ReadBack::of_touch(&ActVerdict::Confirmed),
            ReadBack::verified()
        );
        let unconfirmable = ReadBack::of_touch(&ActVerdict::Unconfirmable("no chain".into()));
        assert_eq!(unconfirmable, ReadBack::unverified("no chain"));
        let missed = ReadBack::of_touch(&ActVerdict::Missed("landed on id=b".into()));
        assert!(!missed.verified);
        assert!(missed.why.is_some_and(|w| w.contains("landed on id=b")));
    }

    #[test]
    fn a_fill_is_verified_by_the_same_text_and_never_repeats_it() {
        let typed = "hunter2-secret";
        assert_eq!(
            ReadBack::of_fill(typed, Ok(Some(typed.into()))),
            ReadBack::verified()
        );
        let cases: [(Result<Option<String>, String>, &str); 5] = [
            (
                Ok(Some("hunter2".into())),
                "7 characters where 14 were typed",
            ),
            (
                Ok(Some("hunter2-secreT".into())),
                "14 characters that are not the ones typed",
            ),
            (
                Ok(Some("••••••••••••••".into())),
                "masked (14 characters, 14 typed)",
            ),
            (Ok(None), "no value in the tree"),
            (
                Err("runner gone".into()),
                "could not be read after the fill: runner gone",
            ),
        ];
        let mut walked = 0;
        for (read, said) in cases {
            let back = ReadBack::of_fill(typed, read);
            assert!(!back.verified, "{back:?}");
            let why = back.why.expect("an unverified fill says why");
            assert!(why.contains(said), "{why}");
            assert!(!why.contains("hunter2"), "the text came back out: {why}");
            walked += 1;
        }
        assert_eq!(walked, 5);
    }

    #[test]
    fn an_app_is_verified_by_the_simulators_list_of_running_apps() {
        let b = "com.example.app";
        assert_eq!(ReadBack::of_app(b, true, Ok(true)), ReadBack::verified());
        assert_eq!(ReadBack::of_app(b, false, Ok(false)), ReadBack::verified());
        let not_up = ReadBack::of_app(b, true, Ok(false));
        assert!(
            not_up
                .why
                .is_some_and(|w| w.contains("is not among") && w.contains(b))
        );
        let still_up = ReadBack::of_app(b, false, Ok(true));
        assert!(
            still_up
                .why
                .is_some_and(|w| w.contains("is still among") && w.contains(b))
        );
        for wanted in [true, false] {
            let unread = ReadBack::of_app(b, wanted, Err("simctl exited 1".into()));
            assert!(!unread.verified);
            assert!(unread.why.is_some_and(|w| w.contains("simctl exited 1")));
        }
    }

    #[test]
    fn a_runner_is_verified_by_whether_its_port_answers() {
        assert_eq!(ReadBack::of_runner(22087, true, true), ReadBack::verified());
        assert_eq!(
            ReadBack::of_runner(22087, false, false),
            ReadBack::verified()
        );
        let silent = ReadBack::of_runner(22087, true, false);
        assert!(
            silent
                .why
                .is_some_and(|w| w.contains("nothing answers") && w.contains("22087"))
        );
        let still = ReadBack::of_runner(22087, false, true);
        assert!(
            still
                .why
                .is_some_and(|w| w.contains("still answers") && w.contains("22087"))
        );
    }
}
