//! A setting that did not read back as asked.

use smix_driver::looked::Unverified;
use smix_error::Cause;

use super::key::{Key, Value};

/// One miss, with the setting and value asked for when it belongs to one.
#[derive(Debug, Clone)]
pub(crate) struct Miss {
    #[expect(dead_code, reason = "kept for the structured misses result")]
    setting: Option<Key>,
    #[expect(dead_code, reason = "kept for the structured misses result")]
    asked: Option<Value>,
    not: Unverified,
    #[expect(dead_code, reason = "kept for the structured misses result")]
    read_failed: Option<Cause>,
}

impl Miss {
    pub(crate) fn of(setting: Key, asked: &Value, not: Unverified) -> Self {
        Self {
            setting: Some(setting),
            asked: Some(asked.clone()),
            not,
            read_failed: None,
        }
    }

    /// A miss that belongs to no one setting.
    pub(crate) fn beside(not: Unverified) -> Self {
        Self {
            setting: None,
            asked: None,
            not,
            read_failed: None,
        }
    }

    /// A read that could not be made, with the transport failure's cause.
    pub(crate) fn read_failed(cause: Cause, why: impl Into<String>) -> Self {
        Self {
            read_failed: Some(cause),
            ..Self::beside(Unverified::unread(why))
        }
    }

    pub(crate) fn not(&self) -> &Unverified {
        &self.not
    }

    pub(crate) fn why(&self) -> &str {
        self.not.why()
    }
}

pub(crate) fn words(missed: &[Miss]) -> String {
    missed.iter().map(Miss::why).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::{ReadOutcome, ReadValue};

    #[test]
    fn each_kind_of_miss_keeps_its_own_reason() {
        let wanted = Value::Bool(true);
        let differs = Miss::of(
            Key::BoldText,
            &wanted,
            Unverified::differs(Cause::Device, ReadValue::flag(false), "still off"),
        );
        let beside = Miss::beside(Unverified::unread("no reading"));
        let failed = Miss::read_failed(Cause::Host, "transport failed");
        assert_eq!(differs.not().read_outcome(), ReadOutcome::Differs);
        assert_eq!(differs.why(), "still off");
        assert_eq!(beside.not().read_outcome(), ReadOutcome::Unread);
        assert_eq!(failed.not().read_outcome(), ReadOutcome::Unread);
        assert_eq!(failed.not().whose(), None);
        assert_eq!(failed.why(), "transport failed");
    }
}
