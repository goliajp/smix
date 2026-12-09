//! How the runner for one device is built: for a simulator or for a
//! phone, and for a phone signed by which team under which bundle ids.
//!
//! One answer for every path that starts `xcodebuild`. A path that built
//! its own target built a phone's runner for a simulator destination, and
//! would have dropped the prefix its bundle ids were signed under.

pub mod build_record;

use super::RunnerTarget;
use smix_lease::Resource;
use smix_lease::store::LeaseDir;

/// A [`RunnerTarget`] that owns what it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerBuild {
    /// A simulator of any platform: unsigned.
    Simulator,
    /// A physical device.
    Physical {
        /// Apple developer team id.
        team: String,
        /// What the runner's bundle ids start with, when not the project's.
        bundle_prefix: Option<String>,
    },
}

impl RunnerBuild {
    /// The target `xcodebuild` is started for.
    #[must_use]
    pub fn target(&self) -> RunnerTarget<'_> {
        match self {
            RunnerBuild::Simulator => RunnerTarget::Simulator,
            RunnerBuild::Physical {
                team,
                bundle_prefix,
            } => RunnerTarget::Physical {
                team,
                bundle_prefix: bundle_prefix.as_deref(),
            },
        }
    }
}

/// Which build is asked about.
#[derive(Debug, Clone, Copy)]
pub enum BuildAsked<'a> {
    /// A runner that is not there yet, as the caller and the registry
    /// say it: `team` is the one said outright, `bundle_prefix` the one
    /// said or registered.
    New {
        /// Whether the registry says the device is a physical one.
        physical: bool,
        /// The team said outright.
        team: Option<&'a str>,
        /// The bundle id prefix said or registered.
        bundle_prefix: Option<&'a str>,
    },
    /// The runner recorded on the device, built again as it was.
    Recorded,
}

/// What this machine recorded of how the runner on a device was built.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Record {
    /// The build's own record.
    Build(RunnerBuild),
    /// No such record, and a port forward: a phone, and nothing says who
    /// signed its runner.
    PhoneUnsaid,
    /// Neither: a simulator.
    Simulator,
}

fn record(leases: &LeaseDir, udid: &str) -> Result<Record, String> {
    let lease = smix_lease::store::read(leases, udid)
        .map_err(|e| format!("read the ledger for {udid}: {e}"))?;
    // the record stands beside a ledger: with none, no runner is recorded
    // for a file left behind to describe
    let Some(lease) = lease else {
        return Ok(Record::Simulator);
    };
    if let Some(signed) = build_record::read(leases, udid)? {
        return Ok(Record::Build(RunnerBuild::Physical {
            team: signed.team,
            bundle_prefix: signed.bundle_prefix,
        }));
    }
    let forwarded = lease
        .known_resources()
        .any(|r| matches!(r, Resource::PortForward { .. }));
    Ok(if forwarded {
        Record::PhoneUnsaid
    } else {
        Record::Simulator
    })
}

/// Drop a device's ledger, and with it the record of how its runner was
/// signed: the runner that record describes is no longer written down.
pub fn forget_device(leases: &LeaseDir, udid: &str) -> Result<(), smix_lease::store::LeaseError> {
    smix_lease::store::remove(leases, udid)?;
    build_record::remove(leases, udid)
}

/// The refusal for a phone with no record of how its runner was signed.
fn unsaid(udid: &str) -> String {
    format!(
        "the runner on {udid} is reached through a port forward, so it runs on a physical \
         device, and what this machine recorded of it does not say which team signed it or \
         under which bundle id prefix: it was brought up by an smix that did not record that. Building it again \
         here would guess both, and a guess iOS takes for another app is refused at \
         install. Nothing was stopped. Run `smix runner down --device {udid}`, then \
         `smix runner up --device {udid} --team <TEAM>`, with `--runner-bundle-prefix \
         <PREFIX>` when the runner on the device was signed under one."
    )
}

/// How the runner for `udid` is built.
pub fn build_for(
    leases: &LeaseDir,
    udid: &str,
    asked: BuildAsked<'_>,
) -> Result<RunnerBuild, String> {
    match asked {
        BuildAsked::New {
            physical: false, ..
        } => Ok(RunnerBuild::Simulator),
        BuildAsked::New {
            physical: true,
            team,
            bundle_prefix,
        } => {
            let facts = crate::signing::collect_facts(udid);
            let team = crate::signing::resolve_team(team, &facts).map_err(|e| e.to_string())?;
            Ok(RunnerBuild::Physical {
                team,
                bundle_prefix: bundle_prefix.map(str::to_string),
            })
        }
        BuildAsked::Recorded => match record(leases, udid)? {
            Record::Build(build) => Ok(build),
            Record::Simulator => Ok(RunnerBuild::Simulator),
            Record::PhoneUnsaid => Err(unsaid(udid)),
        },
    }
}

/// How the recorded runner on `udid` is built again, when the command
/// doing it would build `said`, and what to tell whoever reads the
/// output when the two differ.
///
/// The record wins: a cycle brings the same runner back. A phone with no
/// record is built as `said` when that names a team.
pub(super) fn rebuild_for(
    leases: &LeaseDir,
    udid: &str,
    said: Option<RunnerTarget<'_>>,
) -> Result<(RunnerBuild, Option<String>), String> {
    let recorded = match (record(leases, udid)?, said) {
        (Record::Build(build), _) => build,
        (Record::Simulator, _) => RunnerBuild::Simulator,
        (
            Record::PhoneUnsaid,
            Some(RunnerTarget::Physical {
                team,
                bundle_prefix,
            }),
        ) => RunnerBuild::Physical {
            team: team.to_string(),
            bundle_prefix: bundle_prefix.map(str::to_string),
        },
        (Record::PhoneUnsaid, Some(RunnerTarget::Simulator) | None) => return Err(unsaid(udid)),
    };
    let note = said.filter(|said| *said != recorded.target()).map(|said| {
        format!(
            "the runner on {udid} is built again as it was recorded ({}), not as this \
             command would build one ({}); `smix runner down` then `smix runner up` builds \
             it anew",
            words(recorded.target()),
            words(said)
        )
    });
    Ok((recorded, note))
}

fn words(target: RunnerTarget<'_>) -> String {
    match target {
        RunnerTarget::Simulator => "for a simulator, unsigned".to_string(),
        RunnerTarget::Physical {
            team,
            bundle_prefix,
        } => format!(
            "team {team}, bundle ids under {}",
            bundle_prefix.unwrap_or(super::DEFAULT_BUNDLE_PREFIX)
        ),
    }
}

#[cfg(test)]
mod tests;
