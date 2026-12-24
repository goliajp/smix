//! The lists this look has from adb. One that was not read ends the asking:
//! the questions after it have its answer, since each would wait as long
//! for an adb that does not come back.

use smix_adb::{AdbError, EmulatorProcess, ListedDevice, listing::empty_without_adb};

use super::{Host, Sources};

impl<S: Sources> Host<S> {
    /// Why adb gave no list, once one of this look's questions ended so. A
    /// machine with no adb has no Android devices, which is an answer.
    pub fn adb_unread(&self) -> Option<&AdbError> {
        let of = [
            self.beside.get(),
            self.adb.get().and_then(|r| r.as_ref().err()),
            self.live.get().and_then(|r| r.as_ref().err()),
            self.here.get().and_then(|r| r.as_ref().err()),
        ];
        of.into_iter().flatten().next()
    }

    /// Take `why` as what adb says for the rest of this look: it was asked
    /// beside it and gave no list.
    pub fn adb_gave_no_list(&self, why: AdbError) -> &AdbError {
        self.beside.get_or_init(|| why)
    }

    /// Serials adb listed as ready; none on a machine with no adb.
    ///
    /// # Errors
    ///
    /// Why adb gave no list, the first time it was asked for one.
    pub fn adb_serials(&self) -> Result<&[String], &AdbError> {
        if let Some(why) = self.adb_unread() {
            return Err(why);
        }
        self.adb
            .get_or_init(|| empty_without_adb(self.src.adb_serials()))
            .as_deref()
    }

    /// Running emulators as `(serial, AVD)`; none on a machine with no adb.
    ///
    /// # Errors
    ///
    /// As [`Self::adb_serials`].
    pub fn live_emulators(&self) -> Result<&[(String, String)], &AdbError> {
        if let Some(why) = self.adb_unread() {
            return Err(why);
        }
        self.live
            .get_or_init(|| empty_without_adb(self.src.live_emulators()))
            .as_deref()
    }

    /// Every emulator adb lists, in any state, and every emulator process.
    pub(crate) fn emulators_here(
        &self,
    ) -> Result<(&[ListedDevice], &[EmulatorProcess]), &AdbError> {
        if let Some(why) = self.adb_unread() {
            return Err(why);
        }
        let listed = self
            .here
            .get_or_init(|| empty_without_adb(self.src.listed_emulators()))
            .as_deref()?;
        let processes = self
            .processes
            .get_or_init(|| self.src.emulator_processes())
            .as_deref()?;
        Ok((listed, processes))
    }
}
