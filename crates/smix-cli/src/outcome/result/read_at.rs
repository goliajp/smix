//! The result of a command that reads back a setting it wrote itself: it
//! says in `after.read` where that read was made.

use super::super::changes::{ReadAt, ReadAtOneOf};
use super::super::read_from::ReadFrom;
use super::{Device, Outcome, Verified, done};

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

impl ReadAtOneOf {
    /// [`ReadAt::done`] for a read made at `from`, one of the words of the
    /// command's row.
    pub(crate) fn done(
        &self,
        device: Option<Device>,
        verified: Verified,
        from: ReadFrom,
    ) -> Outcome {
        Outcome {
            read_from: Some(from),
            ..done(self.verb(), device, verified, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::changes;
    use super::*;

    /// `after.read` is the row's word on a command that reads back a
    /// setting it wrote, the word handed in on one that chooses among its
    /// row's, absent on any other, and never makes an `after` of its own
    /// where nothing was read.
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
        let turned = said(
            changes::SIM_ORIENTATION
                .done(None, Verified::read_in_a_test(), ReadFrom::DevicectlDisplay)
                .after(&state),
        );
        assert_eq!(turned["after"]["read"], "devicectl-display", "{turned}");
        let launched = said(
            changes::SIM_LAUNCH
                .done(None, Verified::read_in_a_test())
                .after(&state),
        );
        assert_eq!(launched["after"], serde_json::json!({ "state": "granted" }));
        let unread = said(changes::SIM_PERMISSION.done(None, Verified::unread("x")));
        assert!(unread["after"].is_null(), "{unread}");
    }
}
