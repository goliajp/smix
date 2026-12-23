//! A foldable simulator turned by its own screens, and what that leaves
//! for the runner's turn.

use smix_driver::looked::Unverified;
use smix_driver::turn_read::{self, TurnRead};
use smix_simctl::posture::Turned;

/// Where a foldable simulator's own turn leaves the turn.
#[derive(Debug, PartialEq)]
pub(super) enum Foldable {
    /// Read back from the device's screens.
    Read(TurnRead),
    /// The runner turns it; `may_fold` when devicectl could not tell whether
    /// it folds.
    ByRunner { may_fold: bool },
}

pub(super) fn foldable_read(turned: Turned) -> Foldable {
    match turned {
        Turned::Done => Foldable::Read(Ok(())),
        Turned::ReadOtherwise { now, why } => {
            Foldable::Read(Err(turn_read::turned_otherwise(now, why)))
        }
        Turned::StillChanging { older, newer, why } => {
            Foldable::Read(Err(turn_read::still_turning(older, newer, why)))
        }
        Turned::NotRead(why) => Foldable::Read(Err(Unverified::unread(why))),
        Turned::NotFoldable => Foldable::ByRunner { may_fold: false },
        Turned::CannotTell => Foldable::ByRunner { may_fold: true },
    }
}

/// The runner's read of its turn; not a read at all when the device may fold.
pub(super) fn read_by_runner(read: TurnRead, may_fold: bool) -> TurnRead {
    if may_fold {
        return Err(Unverified::unread(turn_read::MAY_FOLD));
    }
    read
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_driver::{ReadOutcome, ReadValue};

    #[test]
    fn a_foldable_turn_not_read_is_unread_with_its_reason() {
        let Foldable::Read(Err(not)) = foldable_read(Turned::NotRead("no displays".into())) else {
            panic!("a turn not read is no read");
        };
        assert_eq!(
            (not.read_outcome(), not.why()),
            (ReadOutcome::Unread, "no displays")
        );
        assert_eq!(not.read(), None);
    }

    #[test]
    fn a_foldable_still_turning_keeps_its_last_two_facings_older_first() {
        let still = Turned::StillChanging {
            older: "landscapeRight".into(),
            newer: "portrait".into(),
            why: "turning".into(),
        };
        let Foldable::Read(Err(not)) = foldable_read(still) else {
            panic!("a facing still changing is no read");
        };
        assert_eq!(not.read_outcome(), ReadOutcome::Unread);
        assert_eq!(
            not.last_reads(),
            Some(&[
                ReadValue::word("landscapeRight"),
                ReadValue::word("portrait")
            ])
        );
    }

    #[test]
    fn a_simulator_that_may_fold_is_turned_by_the_runner_and_not_read() {
        let Foldable::ByRunner { may_fold } = foldable_read(Turned::CannotTell) else {
            panic!("a simulator whose screens were not read is turned by the runner");
        };
        let not = read_by_runner(Ok(()), may_fold).expect_err("the runner's read is no read");
        assert_eq!(
            (not.read_outcome(), not.why()),
            (ReadOutcome::Unread, turn_read::MAY_FOLD)
        );
        assert_eq!(not.whose(), None, "an unread turn fails nothing");
        assert_eq!(
            foldable_read(Turned::NotFoldable),
            Foldable::ByRunner { may_fold: false }
        );
        assert_eq!(read_by_runner(Ok(()), false), Ok(()));
    }
}
