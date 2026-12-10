//! Whose failure it is when a capsule command stops: read from the type of
//! what failed, never from the sentence.

use crate::CliError;
use crate::capsule::CapsuleStateError;
use smix_error::Cause;

/// The caller asked for a capsule on a kind of device that takes none.
pub(crate) fn not_a_simulator(said: String) -> CliError {
    CliError::said(Cause::Flow, said)
}

/// A capsule record of this machine could not be opened, read or written.
pub(crate) fn record(e: &CapsuleStateError) -> CliError {
    let said = e.to_string();
    match e {
        // the store under the workspace, or a file an earlier smix left there
        CapsuleStateError::Open { .. }
        | CapsuleStateError::Record { .. }
        | CapsuleStateError::ReadLegacy { .. }
        | CapsuleStateError::DecodeLegacy { .. } => CliError::host(said),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_that_does_not_open_is_the_host_s() {
        let root = tempfile::tempdir().expect("a directory");
        // a file where the store's directory would be
        std::fs::write(root.path().join(".smix"), "a file").expect("write");
        let unopened = crate::capsule::read_state(root.path(), "made-up").expect_err("no store");
        assert!(
            matches!(unopened, CapsuleStateError::Open { .. }),
            "{unopened}"
        );
        let judged = record(&unopened);
        assert_eq!(judged.whose(), Cause::Host);
        assert_eq!(judged.to_string(), unopened.to_string());
    }
}
