//! A setting that did not read back as asked.

use serde::Serialize;
use serde::ser::SerializeStruct;
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::{LAST_READS, READ, READ_OUTCOME, ReadOutcome, ReadValue};

use super::key::{Key, Value};

/// One miss, with the setting and value asked for when it belongs to one.
#[derive(Debug, Clone)]
pub(crate) struct Miss {
    setting: Option<Key>,
    asked: Option<Value>,
    not: Unverified,
    read_failed: Option<Cause>,
}

/// A miss as a result prints it, its keys in the order of its fields.
pub(crate) struct Row<'a> {
    setting: Option<&'static str>,
    asked: Option<serde_json::Value>,
    read: Option<&'a ReadValue>,
    read_outcome: ReadOutcome,
    cause: Option<&'static str>,
    why: &'a str,
    last_reads: Option<&'a [ReadValue; 2]>,
}

impl Serialize for Row<'_> {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut row = to.serialize_struct("Row", 7)?;
        row.serialize_field("setting", &self.setting)?;
        row.serialize_field("asked", &self.asked)?;
        row.serialize_field(READ, &self.read)?;
        row.serialize_field(READ_OUTCOME, &self.read_outcome)?;
        row.serialize_field("cause", &self.cause)?;
        row.serialize_field("why", self.why)?;
        match self.last_reads {
            Some(reads) => row.serialize_field(LAST_READS, reads)?,
            None => row.skip_field(LAST_READS)?,
        }
        row.end()
    }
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

    /// Whose the miss is: a reading's that differs, or a read's that
    /// failed in transport.
    pub(crate) fn whose(&self) -> Option<Cause> {
        self.not.whose().or(self.read_failed)
    }

    pub(crate) fn row(&self) -> Row<'_> {
        Row {
            setting: self.setting.map(Key::name),
            asked: self.asked.as_ref().map(Value::json),
            read: self.not.read(),
            read_outcome: self.not.read_outcome(),
            cause: self.whose().map(Cause::as_str),
            why: self.not.why(),
            last_reads: self.not.last_reads(),
        }
    }
}

impl Serialize for Miss {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.row().serialize(to)
    }
}

pub(crate) fn words(missed: &[Miss]) -> String {
    missed.iter().map(Miss::why).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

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
