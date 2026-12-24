//! Admission before booting a simulator for a runner.

use crate::simulator_boot::{BootClaim, BootError, boot_and_record};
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

/// Why a runner was not brought up: which step stopped, with what it knew.
#[derive(Debug, thiserror::Error)]
pub enum BringUpError {
    /// This machine has no place to keep device ledgers; the sentence.
    #[error("{0}")]
    NoLedgers(String),
    /// Another live process holds the simulator.
    #[error("{udid} is held by pid {}; runner startup refused", .holder.pid)]
    Held {
        /// The simulator.
        udid: String,
        /// The process its ledger names.
        holder: smix_lease::ProcIdentity,
    },
    /// Who holds the simulator could not be read.
    #[error("{}", .0.refusal("runner startup"))]
    HolderUnread(holder::HolderUnreadable),
    /// The machine has no room for another booted device; `why` is the
    /// budget's sentence.
    #[error(
        "{why}\n  or boot it first, waiting for room: smix sim boot --device {udid} --wait-ms <ms>"
    )]
    NoRoom {
        /// The simulator.
        udid: String,
        /// The budget's refusal, or why it could not be worked out.
        why: String,
    },
    /// The simulator did not boot.
    #[error(transparent)]
    Boot(#[from] BootError),
    /// The simulator is up and is not smix's to drive.
    #[error(transparent)]
    Fenced(crate::device_fence::Refused),
    /// The caller's preparation of the booted simulator failed; its words.
    #[error("{0}")]
    NotPrepared(String),
    /// The iOS runner did not come up.
    #[error(transparent)]
    Runner(crate::runner::UpError),
    /// The Android runner did not come up.
    #[error(transparent)]
    Android(crate::runner_android::AndroidUpError),
    /// A failure after this command booted the simulator, and what it
    /// leaves there; judged as `error` is.
    #[error("{error}{left}")]
    Left {
        /// The failure's own words and type.
        error: Box<BringUpError>,
        /// What the command leaves on the device.
        left: crate::left::Left,
    },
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
) -> Result<Option<smix_lease::ProcIdentity>, BringUpError> {
    match request {
        RunnerRequest::Android(options) => {
            crate::runner_android::up_with_options(root, device, port, &options)
                .map(|()| None)
                .map_err(BringUpError::Android)
        }
        RunnerRequest::Apple {
            target,
            bundle,
            project,
            options,
        } => {
            let mut booted = BootClaim::LeaveUnclaimed;
            let brought = async {
                if matches!(target, crate::runner::RunnerTarget::Simulator) {
                    booted = SimulatorBoot::admit(host, device)?
                        .boot(&SimctlClient::new())
                        .await?;
                    let leases =
                        crate::runner::machine_leases().map_err(BringUpError::NoLedgers)?;
                    if let Some(fence) = crate::device_fence::refused(&leases, device) {
                        return Err(BringUpError::Fenced(fence));
                    }
                    prepare_simulator(booted)
                        .await
                        .map_err(BringUpError::NotPrepared)?;
                }
                crate::runner::up_on(root, device, port, bundle, project, options, target)
                    .map_err(BringUpError::Runner)
            }
            .await;
            // a failure after this command booted the simulator says it stays booted
            brought.map_err(|error| match booted {
                BootClaim::ClaimAsOurs => BringUpError::Left {
                    error: Box::new(error),
                    left: crate::left::Left::SimulatorBooted {
                        udid: device.to_string(),
                    },
                },
                BootClaim::LeaveUnclaimed => error,
            })
        }
    }
}

/// A simulator admitted for runner startup. The boot consumes admission for this UDID.
struct SimulatorBoot {
    udid: String,
}

impl SimulatorBoot {
    /// Check the device holder and available memory before boot or capture can start.
    fn admit(host: &Host, udid: &str) -> Result<Self, BringUpError> {
        let leases = crate::runner::machine_leases().map_err(BringUpError::NoLedgers)?;
        Self::after_checks(udid, holder::foreign_holder(&leases, udid), || {
            crate::budget::require_room(host, udid)
        })
    }

    fn after_checks(
        udid: &str,
        held: Result<Option<smix_lease::ProcIdentity>, holder::HolderUnreadable>,
        budget: impl FnOnce() -> Result<(), String>,
    ) -> Result<Self, BringUpError> {
        holder::may_end(held, false).map_err(|r| match r {
            Refusal::Foreign(holder) => BringUpError::Held {
                udid: udid.to_string(),
                holder,
            },
            Refusal::Unreadable(u) => BringUpError::HolderUnread(u),
        })?;
        budget().map_err(|why| BringUpError::NoRoom {
            udid: udid.to_string(),
            why,
        })?;
        Ok(Self { udid: udid.into() })
    }

    /// Wait for the admitted simulator and record who started it.
    async fn boot(self, simctl: &SimctlClient) -> Result<BootClaim, BootError> {
        boot_and_record(simctl, &self.udid, Duration::from_secs(120)).await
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
            let said = result.err().expect("a refusal").to_string();
            assert!(said.contains(reason) && said.contains("SIM"), "{said}");
        }
        let held = BringUpError::Held {
            udid: "SIM".into(),
            holder: smix_lease::ProcIdentity {
                pid: 45,
                started_at: "now".into(),
                cmd: "device session".into(),
            },
        };
        assert_eq!(
            held.to_string(),
            "SIM is held by pid 45; runner startup refused"
        );
    }

    #[test]
    fn budget_refusal_stops_an_unheld_simulator_and_admission_keeps_its_udid() {
        let denied =
            SimulatorBoot::after_checks("SIM", Ok(None), || Err("critical pressure".into()));
        let denied = denied.err().expect("no room");
        assert!(matches!(&denied, BringUpError::NoRoom { udid, .. } if udid == "SIM"));
        assert_eq!(
            denied.to_string(),
            "critical pressure\n  or boot it first, waiting for room: smix sim boot --device \
             SIM --wait-ms <ms>"
        );
        let admitted = SimulatorBoot::after_checks("SIM", Ok(None), || Ok(())).expect("room");
        assert_eq!(admitted.udid, "SIM");
    }
}
