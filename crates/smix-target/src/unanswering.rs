//! What this machine shows of an AVD's emulator when adb will not carry a
//! command to it: its row in another state, a row that names no AVD, or
//! only its process.

use smix_adb::{AdbError, EmulatorProcess, ListedDevice};
use smix_simctl::registry::{self, EmulatorAddress, RegisteredSim, Unanswering};

use crate::{Host, Sources};

/// The state adb gives a device it will carry commands to.
const READY: &str = "device";

/// The emulators adb lists as ready that named their AVD, as
/// `(serial, AVD)`.
fn ready(listed: &[ListedDevice]) -> Vec<(String, String)> {
    listed
        .iter()
        .filter(|row| row.state == READY)
        .filter_map(|row| Some((row.serial.clone(), row.avd.clone()?)))
        .collect()
}

/// What is here of the emulator for `avd`, which is not among the ready
/// emulators that named themselves; `None` when nothing is.
///
/// A row is this AVD's when its console named it, or when it named
/// nothing and the process started for this AVD took its port. A row that
/// named nothing and that no process claims may be any AVD's, this one
/// included, and is said as that.
fn unanswering(
    avd: &str,
    listed: &[ListedDevice],
    processes: &[EmulatorProcess],
) -> Option<Unanswering> {
    let process = processes.iter().find(|p| p.avd == avd);
    let started_as = process.and_then(EmulatorProcess::serial);
    let named = listed
        .iter()
        .find(|row| row.state != READY && row.avd.as_deref() == Some(avd));
    let claimed = listed
        .iter()
        .find(|row| row.avd.is_none() && Some(&row.serial) == started_as.as_ref());
    if let Some(row) = named.or(claimed) {
        let (serial, state) = (row.serial.clone(), row.state.clone());
        return Some(if row.state == READY {
            Unanswering::Unnamed {
                serial,
                state,
                pid: process.map(|p| p.pid),
                unread: unread(row),
            }
        } else {
            Unanswering::Listed { serial, state }
        });
    }
    if let Some(process) = process {
        return Some(Unanswering::Unlisted {
            pid: process.pid,
            serial: started_as,
        });
    }
    listed
        .iter()
        .find(|row| row.avd.is_none())
        .map(|row| Unanswering::Unnamed {
            serial: row.serial.clone(),
            state: row.state.clone(),
            pid: None,
            unread: unread(row),
        })
}

/// Why the row's AVD name could not be read, in words.
fn unread(row: &ListedDevice) -> Option<String> {
    row.name_unread.as_ref().map(ToString::to_string)
}

impl<S: Sources> Host<S> {
    /// Where the emulator `sim` is running, read against one look at adb;
    /// for an AVD that look does not show, against a second one that
    /// keeps every row's state and the emulator processes.
    ///
    /// # Errors
    ///
    /// adb gave no list, so where the emulator is, or whether it runs, was
    /// not read. A row with no AVD name is answered without asking.
    pub fn emulator_address(&self, sim: &RegisteredSim) -> Result<EmulatorAddress, &AdbError> {
        if sim.avd_name().is_none_or(str::is_empty) {
            return Ok(registry::emulator_address(None, &sim.udid, &[]));
        }
        let first = registry::emulator_address(sim.avd_name(), &sim.udid, self.live_emulators()?);
        let EmulatorAddress::NotRunning { avd, slot_now } = first else {
            return Ok(first);
        };
        let (listed, processes) = self.emulators_here()?;
        // the second look is the later one: an emulator ready in it is ready
        let second = registry::emulator_address(Some(&avd), &sim.udid, &ready(listed));
        let EmulatorAddress::NotRunning { avd, .. } = second else {
            return Ok(second);
        };
        Ok(match unanswering(&avd, listed, processes) {
            Some(seen) => EmulatorAddress::NotAnswering { avd, seen },
            None => EmulatorAddress::NotRunning { avd, slot_now },
        })
    }
}
