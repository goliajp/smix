//! Admission before booting a simulator for a runner.

use crate::simulator_boot::{BootClaim, boot_and_record};
use smix_lease::holder::{self, Refusal};
use smix_simctl::SimctlClient;
use smix_target::Host;
use std::time::Duration;

/// Platform-specific runner inputs after CLI or MCP device selection.
pub enum RunnerRequest<'a> {
    /// XCUITest runner configuration and signing destination.
    Apple {
        /// Simulator or signed physical device.
        target: crate::runner::RunnerTarget<'a>,
        /// App the runner should open or attach to.
        bundle: Option<&'a str>,
        /// Explicit Xcode runner project, when supplied.
        project: Option<&'a std::path::Path>,
        /// Recording, attach, supervision and recovery settings.
        options: crate::runner::UpOptions,
    },
    /// Instrumentation runner on an already connected Android serial.
    Android(crate::runner_android::UpOptions),
}

/// Admit, prepare and start the selected runner. Simulator preparation runs
/// after the boot is recorded and ownership checked, before the runner starts.
pub async fn bring_up<F: Future<Output = Result<(), String>>>(
    host: &Host,
    root: &std::path::Path,
    device: &str,
    port: u16,
    request: RunnerRequest<'_>,
    prepare_simulator: impl FnOnce(BootClaim) -> F,
) -> Result<(), String> {
    match request {
        RunnerRequest::Android(options) => {
            crate::runner_android::up_with_options(root, device, port, &options)
        }
        RunnerRequest::Apple {
            target,
            bundle,
            project,
            options,
        } => {
            if matches!(target, crate::runner::RunnerTarget::Simulator) {
                let claim = SimulatorBoot::admit(host, device)?
                    .boot(&SimctlClient::new())
                    .await?;
                crate::device_fence::check(device)?;
                prepare_simulator(claim).await?;
            }
            crate::runner::up_on(root, device, port, bundle, project, options, target)
        }
    }
}

/// A simulator admitted for runner startup. The boot consumes admission for this UDID.
struct SimulatorBoot {
    udid: String,
}

impl SimulatorBoot {
    /// Check the device holder and available memory before boot or capture can start.
    fn admit(host: &Host, udid: &str) -> Result<Self, String> {
        let leases = crate::runner::machine_leases()?;
        Self::after_checks(udid, holder::foreign_holder(&leases, udid), || {
            crate::budget::require_room(host, udid)
        })
    }

    fn after_checks(
        udid: &str,
        held: Result<Option<smix_lease::ProcIdentity>, holder::HolderUnreadable>,
        budget: impl FnOnce() -> Result<(), String>,
    ) -> Result<Self, String> {
        holder::may_end(held, false).map_err(|r| match r {
            Refusal::Foreign(h) => {
                format!("{udid} is held by pid {}; runner startup refused", h.pid)
            }
            Refusal::Unreadable(u) => u.refusal("runner startup"),
        })?;
        budget().map_err(|e| {
            format!(
                "{e}\n  or boot it first, waiting for room: smix sim boot --device {udid} --wait-ms <ms>"
            )
        })?;
        Ok(Self { udid: udid.into() })
    }

    /// Wait for the admitted simulator and record who started it.
    async fn boot(self, simctl: &SimctlClient) -> Result<BootClaim, String> {
        boot_and_record(simctl, &self.udid, Duration::from_secs(120))
            .await
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foreign_or_unreadable_holder_stops_before_budget_admission() {
        let foreign = smix_lease::ProcIdentity {
            pid: 45,
            started_at: "now".into(),
            cmd: "device session".into(),
        };
        let unreadable = holder::HolderUnreadable {
            device: "SIM".into(),
            why: "invalid ledger".into(),
            ledger: None,
            pid: None,
        };
        for (held, reason) in [
            (Ok(Some(foreign)), "pid 45"),
            (Err(unreadable), "invalid ledger"),
        ] {
            let result = SimulatorBoot::after_checks("SIM", held, || {
                panic!("budget evaluated before holder refusal")
            });
            assert!(result.is_err_and(|e| e.contains(reason) && e.contains("SIM")));
        }
    }

    #[test]
    fn budget_refusal_stops_an_unheld_simulator_and_admission_keeps_its_udid() {
        let denied =
            SimulatorBoot::after_checks("SIM", Ok(None), || Err("critical pressure".into()));
        assert!(denied.is_err_and(|e| e.contains("critical pressure")));
        let admitted = SimulatorBoot::after_checks("SIM", Ok(None), || Ok(())).expect("room");
        assert_eq!(admitted.udid, "SIM");
    }
}
