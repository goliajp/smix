//! The limits the device budget is read with, and why the room for a
//! device could not be counted.

use super::Limits;
use smix_simctl::DeviceControlError;

/// Why the room for devices could not be counted.
#[derive(Debug, thiserror::Error)]
pub enum RoomError<'h> {
    /// `SMIX_DEVICE_BUDGET_GIB` is set to something that is no number of GiB.
    #[error("SMIX_DEVICE_BUDGET_GIB={value:?}: expected a whole number of GiB")]
    BadBudget {
        /// What it is set to.
        value: String,
    },
    /// The machine's memory could not be read, and no budget is set.
    #[error(
        "could not read this machine's memory (sysctl hw.memsize); \
         set SMIX_DEVICE_BUDGET_GIB to say how much devices may use"
    )]
    MemoryUnread,
    /// `SMIX_HEAVY_DEVICES_ALONE` is set to something other than 0 or 1.
    #[error("SMIX_HEAVY_DEVICES_ALONE={value:?}: expected 0 or 1")]
    BadHeavyAlone {
        /// What it is set to.
        value: String,
    },
    /// `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY` is set to something other than 0 or 1.
    #[error("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY={value:?}: expected 0 or 1")]
    BadAvdHomeOnly {
        /// What it is set to.
        value: String,
    },
    /// `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` and neither `ANDROID_AVD_HOME`
    /// nor `HOME` is set: no AVD home to count by, and counting by none
    /// would leave every emulator out of the budget.
    #[error(
        "SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1 counts only the emulators of this machine's AVD \
         home, and there is none: neither ANDROID_AVD_HOME nor HOME is set"
    )]
    NoAvdHome,
    /// The simulators could not be listed on a Mac, which would count the
    /// machine as empty.
    #[error("the simulators could not be listed ({0}), so the room cannot be counted")]
    Unlisted(&'h DeviceControlError),
}

/// The limits from the environment, refusing a value that is not one.
pub fn limits(total_gib: Option<u64>) -> Result<Limits, RoomError<'static>> {
    let budget_gib = match std::env::var("SMIX_DEVICE_BUDGET_GIB") {
        Ok(value) => match value.parse::<u64>() {
            Ok(gib) if gib > 0 => gib,
            Ok(_) | Err(_) => return Err(RoomError::BadBudget { value }),
        },
        Err(_) => total_gib
            .map(|t| t * 6 / 10)
            .ok_or(RoomError::MemoryUnread)?,
    };
    let heavy_alone = match std::env::var("SMIX_HEAVY_DEVICES_ALONE").as_deref() {
        Err(_) | Ok("1") => true,
        Ok("0") => false,
        Ok(value) => {
            return Err(RoomError::BadHeavyAlone {
                value: value.to_string(),
            });
        }
    };
    Ok(Limits {
        budget_gib,
        heavy_alone,
    })
}

/// Whether the budget counts only the emulators of AVDs in this AVD home
/// (`SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1`): for AVD homes that share a
/// machine and each keep a budget of their own.
pub fn avd_home_only() -> Result<bool, RoomError<'static>> {
    match std::env::var("SMIX_DEVICE_BUDGET_AVD_HOME_ONLY").as_deref() {
        Err(_) | Ok("0") => Ok(false),
        Ok("1") => Ok(true),
        Ok(value) => Err(RoomError::BadAvdHomeOnly {
            value: value.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_way_the_room_is_not_counted_says_the_words_it_said() {
        let bad = RoomError::BadBudget {
            value: "nope".into(),
        };
        assert_eq!(
            bad.to_string(),
            "SMIX_DEVICE_BUDGET_GIB=\"nope\": expected a whole number of GiB"
        );
        let heavy = RoomError::BadHeavyAlone { value: "2".into() };
        assert_eq!(
            heavy.to_string(),
            "SMIX_HEAVY_DEVICES_ALONE=\"2\": expected 0 or 1"
        );
        let home = RoomError::BadAvdHomeOnly { value: "2".into() };
        assert_eq!(
            home.to_string(),
            "SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=\"2\": expected 0 or 1"
        );
        assert_eq!(
            RoomError::NoAvdHome.to_string(),
            "SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1 counts only the emulators of this machine's AVD \
             home, and there is none: neither ANDROID_AVD_HOME nor HOME is set"
        );
        assert_eq!(
            RoomError::MemoryUnread.to_string(),
            "could not read this machine's memory (sysctl hw.memsize); \
             set SMIX_DEVICE_BUDGET_GIB to say how much devices may use"
        );
        let exited = DeviceControlError::non_zero_exit("simctl list devices", 1, "refused");
        assert_eq!(
            RoomError::Unlisted(&exited).to_string(),
            format!("the simulators could not be listed ({exited}), so the room cannot be counted")
        );
    }
}
