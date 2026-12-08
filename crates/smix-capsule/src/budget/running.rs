//! What runs on this machine now, as the device budget counts it.

use super::{Class, Running, avd_class};

/// Every simulator and emulator running here, with its owner and since
/// when, as the ledgers say; an error when the simulators could not be
/// listed on a Mac, which would count the machine as empty.
pub fn running(host: &smix_target::Host) -> Result<Vec<Running>, String> {
    let devices = host
        .simulators()
        .map(<[_]>::to_vec)
        .map_err(|e| e.to_string());
    Ok(running_beside(&listed(devices)?))
}

/// No simctl off a Mac, so no simulators there.
fn listed(
    devices: Result<Vec<smix_simctl::SimctlDevice>, String>,
) -> Result<Vec<smix_simctl::SimctlDevice>, String> {
    match devices {
        Err(_) if !cfg!(target_os = "macos") => Ok(Vec::new()),
        r => r.map_err(|e| {
            format!("the simulators could not be listed ({e}), so the room cannot be counted")
        }),
    }
}

/// What runs: `devices`' booted simulators and every emulator process.
fn running_beside(devices: &[smix_simctl::SimctlDevice]) -> Vec<Running> {
    let mut out = Vec::new();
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
    for line in smix_lease::procinfo::list().into_iter().map(|r| r.cmd) {
        if !line.contains("qemu-system") {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = |flag: &str| {
            words
                .windows(2)
                .find(|w| w[0] == flag)
                .map(|w| w[1].to_string())
        };
        if let (Some(avd), Some(port)) = (after("-avd"), after("-port")) {
            out.push(Running {
                class: avd_class(&avd),
                id: format!("emulator-{port}"),
                avd: Some(avd),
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
    out
}

#[cfg(test)]
mod tests {
    use super::listed;

    #[test]
    fn a_listing_that_failed_on_a_mac_is_not_an_empty_machine() {
        let got = listed(Err("simctl timed out".into()));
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
