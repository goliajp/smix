//! What runs on this machine now, as the device budget counts it.

use super::{Class, RoomError, Running, avd_class};

/// Every simulator and emulator running here, with its owner and since
/// when, as the ledgers say; an error when the simulators could not be
/// listed on a Mac, which would count the machine as empty.
///
/// With `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` an emulator counts only when
/// this AVD home ([`super::avd_home`]) holds its AVD, and there must be
/// an AVD home to count by.
pub fn running(host: &smix_target::Host) -> Result<Vec<Running>, RoomError<'_>> {
    weighed(host).map(|w| w.running)
}

/// What the device budget weighs, and what it leaves out.
#[derive(Debug, Clone)]
pub struct Weighed {
    /// What runs and counts, as [`running`] returns it.
    pub running: Vec<Running>,
    /// Set while `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` is in effect.
    pub avd_home_only: Option<AvdHomeOnly>,
}

/// What `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` counted by and left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvdHomeOnly {
    /// The AVD home whose emulators were counted.
    pub home: std::path::PathBuf,
    /// The running emulators whose AVD this home does not hold. They hold
    /// memory all the same.
    pub not_counted: Vec<NotCounted>,
}

/// A running emulator the budget did not count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCounted {
    /// Its serial, `None` when its command line names no port.
    pub serial: Option<String>,
    /// The AVD it runs.
    pub avd: String,
}

/// [`running`], with what `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` left out,
/// read from one look at the process table.
pub fn weighed(host: &smix_target::Host) -> Result<Weighed, RoomError<'_>> {
    let home = if super::avd_home_only()? {
        Some(super::avd_home().ok_or(RoomError::NoAvdHome)?)
    } else {
        None
    };
    let devices = host.simulators().map(<[_]>::to_vec);
    let (running, not_counted) =
        running_beside(&listed(devices).map_err(RoomError::Unlisted)?, |avd| {
            home.as_ref().is_none_or(|home| holds(home, avd))
        });
    Ok(Weighed {
        running,
        avd_home_only: home.map(|home| AvdHomeOnly { home, not_counted }),
    })
}

/// Does this AVD home hold `avd`: its `<avd>.ini`, where the emulator
/// itself looks an AVD up.
fn holds(home: &std::path::Path, avd: &str) -> bool {
    home.join(format!("{avd}.ini")).is_file()
}

/// No simctl off a Mac, so no simulators there.
fn listed<E>(
    devices: Result<Vec<smix_simctl::SimctlDevice>, E>,
) -> Result<Vec<smix_simctl::SimctlDevice>, E> {
    match devices {
        Err(_) if !cfg!(target_os = "macos") => Ok(Vec::new()),
        r => r,
    }
}

/// What runs: `devices`' booted simulators and every emulator process
/// whose AVD is `counted`; and the emulators whose AVD is not.
fn running_beside(
    devices: &[smix_simctl::SimctlDevice],
    counted: impl Fn(&str) -> bool,
) -> (Vec<Running>, Vec<NotCounted>) {
    let (mut out, mut not_counted) = (Vec::new(), Vec::new());
    for d in devices
        .iter()
        .filter(|d| matches!(d.state.as_str(), "Booted" | "Booting"))
    {
        out.push(Running {
            class: Class::of_device_type(&d.device_type_identifier),
            id: d.udid.clone(),
            avd: None,
            owner: None,
            since: None,
        });
    }
    for emulator in smix_adb::emulator_processes() {
        if !counted(&emulator.avd) {
            not_counted.push(NotCounted {
                serial: emulator.serial(),
                avd: emulator.avd,
            });
        } else if let Some(id) = emulator.serial() {
            out.push(Running {
                class: avd_class(&emulator.avd),
                id,
                avd: Some(emulator.avd),
                owner: None,
                since: None,
            });
        }
    }
    if let Ok(leases) = crate::runner::machine_leases() {
        for r in &mut out {
            r.owner = match smix_lease::owners::read(&leases, &r.id) {
                Ok(o) => o.names().first().map(|n| (*n).to_string()),
                Err(e) => Some(format!("unreadable ({e})")),
            };
            r.since = match smix_lease::store::read(&leases, &r.id) {
                Ok(held) => held.map(|l| l.acquired_at),
                Err(e) => Some(format!("unreadable ({e})")),
            };
        }
    }
    (out, not_counted)
}

#[cfg(test)]
mod tests {
    use super::{holds, listed};

    #[test]
    fn an_avd_home_holds_the_avds_it_has_an_ini_for() {
        let home = tempfile::tempdir().expect("a temp dir is available in tests");
        std::fs::write(home.path().join("mine.ini"), "").expect("the temp dir is writable");
        assert!(holds(home.path(), "mine"));
        assert!(!holds(home.path(), "theirs"));
    }

    #[test]
    fn a_listing_that_failed_on_a_mac_is_not_an_empty_machine() {
        let got = listed::<String>(Err("simctl timed out".into()));
        if cfg!(target_os = "macos") {
            assert!(
                got.as_ref().is_err_and(|e| e.contains("simctl timed out")),
                "expected the failure said, got {got:?}"
            );
        } else {
            assert_eq!(got.map(|d| d.len()), Ok(0), "no simctl off a Mac");
        }
    }
}
