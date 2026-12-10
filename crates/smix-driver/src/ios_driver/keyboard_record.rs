//! Which simulators had a hardware keyboard set on through smix, as the
//! key path reads it.

/// The record of simulators whose hardware keyboard was set on through
/// smix. A key is a hardware key only on one of these.
pub trait KeyboardRecord: Send + Sync {
    /// Whether the keyboard of simulator `udid` was set on through smix
    /// and not set off since. `Err` says why the record could not be read,
    /// which is not "it was not set".
    fn set_through_smix(&self, udid: &str) -> Result<bool, String>;

    /// Whether any simulator of this machine is on that record. Where none
    /// is, a key nobody judges goes to the runner unasked, as it did before
    /// there was a keyboard to set.
    fn any_set(&self) -> Result<bool, String>;
}

fn machine() -> Result<std::path::PathBuf, String> {
    smix_lease::store::machine_root().ok_or_else(|| {
        "this machine has no directory for smix's records: none of SMIX_MACHINE_DIR, \
         XDG_DATA_HOME and HOME is set"
            .to_string()
    })
}

/// This machine's record, where `smix sim settings hardware-keyboard=on`
/// writes it.
pub(crate) struct MachineRecord;

impl KeyboardRecord for MachineRecord {
    fn set_through_smix(&self, udid: &str) -> Result<bool, String> {
        smix_lease::owners::keyboard::set_through_smix(&machine()?, udid)
    }

    fn any_set(&self) -> Result<bool, String> {
        smix_lease::owners::keyboard::any_set(&machine()?)
    }
}
