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
    /// No such record of a phone's runner: nothing says who signed it.
    /// How the device is known for a phone is said in words.
    PhoneUnsaid(&'static str),
    /// Neither: a simulator.
    Simulator,
}

/// How the runner the ledger records for `udid` was signed.
///
/// A record names the runner process it was written for. When the ledger
/// now records another process, an smix that keeps no such record took
/// that runner down and brought one up, signed however it was told: the
/// record says nothing of the runner there, and is read as none.
///
/// # Errors
///
/// The ledger or the record could not be read.
pub fn signed_as(leases: &LeaseDir, udid: &str) -> Result<Option<build_record::Signed>, String> {
    let Some((signed, written_for)) = build_record::read_with_its_runner(leases, udid)? else {
        return Ok(None);
    };
    let lease = smix_lease::store::read(leases, udid)
        .map_err(|e| format!("read the ledger for {udid}: {e}"))?;
    let there = lease
        .iter()
        .flat_map(|l| l.known_resources())
        .find_map(|r| {
            if let Resource::Runner { proc, .. } = r {
                Some(proc)
            } else {
                None
            }
        });
    Ok(match (written_for, there) {
        (Some(written_for), Some(there)) if !written_for.is(there) => None,
        (Some(_) | None, Some(_) | None) => Some(signed),
    })
}

/// Whether this machine's registry says `udid` is a physical device. The
/// registry stands beside the ledgers, in the same machine directory.
fn registered_as_physical(leases: &LeaseDir, udid: &str) -> Result<bool, String> {
    let book = leases.path().with_file_name("devices");
    let registry = smix_simctl::registry::SimRegistry::load(&book)
        .map_err(|e| format!("read the device registry at {}: {e}", book.display()))?;
    Ok(registry
        .lookup(udid)
        .is_some_and(|device| device.kind.is_physical()))
}

fn record(leases: &LeaseDir, udid: &str) -> Result<Record, String> {
    let lease = smix_lease::store::read(leases, udid)
        .map_err(|e| format!("read the ledger for {udid}: {e}"))?;
    // the record stands beside a ledger: with none, no runner is recorded
    // for a file left behind to describe
    let Some(lease) = lease else {
        return Ok(Record::Simulator);
    };
    if let Some(signed) = signed_as(leases, udid)? {
        return Ok(Record::Build(RunnerBuild::Physical {
            team: signed.team,
            bundle_prefix: signed.bundle_prefix,
        }));
    }
    let forwarded = lease
        .known_resources()
        .any(|r| matches!(r, Resource::PortForward { .. }));
    // a forward row is pruned when its process ends, and the runner an
    // older smix brought up on a phone has no other row that says phone
    Ok(if forwarded {
        Record::PhoneUnsaid("is reached through a port forward")
    } else if registered_as_physical(leases, udid)? {
        Record::PhoneUnsaid("is on a device registered as a physical one")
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

/// Clear the ledger closed by this cleanup and the signing owned by its runner.
/// A replacement ledger or signing record is kept.
#[doc(hidden)]
pub fn forget_after_cleanup(
    leases: &LeaseDir,
    udid: &str,
    original: &smix_lease::Lease,
) -> Result<bool, String> {
    use smix_lease::store::{read, retain_resources_if};
    if read(leases, udid).map_err(|e| e.to_string())?.is_some()
        && !retain_resources_if(
            leases,
            udid,
            |current| {
                crate::runner_rows::same_lease(original, current)
                    && current
                        .resources
                        .iter()
                        .all(|row| original.resources.contains(row))
            },
            |_| false,
        )
        .map_err(|e| e.to_string())?
    {
        return Ok(false);
    }
    let runner = original.known_resources().find_map(|row| match row {
        Resource::Runner { proc, .. } => Some(proc),
        _ => None,
    });
    match runner {
        Some(proc) => build_record::forget_for(leases, udid, proc)?,
        None => build_record::forget_unowned(leases, udid)?,
    }
    Ok(true)
}

/// The refusal for a phone with no record of how its runner was signed.
fn unsaid(udid: &str, phone_because: &str) -> String {
    format!(
        "the runner on {udid} {phone_because}, so it runs on a physical device, and what \
         this machine recorded of it does not say which team signed it or under which \
         bundle id prefix: it was brought up by an smix that did not record that. Building \
         it again here would guess both, and a guess iOS takes for another app is refused \
         at install. Nothing was stopped. Run `smix runner down --device {udid}`, then \
         `smix runner up --device {udid} --app <bundle-id> --team <TEAM>`, with \
         `--runner-bundle-prefix <PREFIX>` when the runner on the device was signed under one."
    )
}

/// How a runner is built for the physical device `udid`: signed by `team`,
/// or by the one team this machine's identities name.
///
/// # Errors
///
/// No team was said and the identities here name none, or several.
pub fn build_signed(
    udid: &str,
    team: Option<&str>,
    bundle_prefix: Option<&str>,
) -> Result<RunnerBuild, crate::signing::SigningError> {
    let team = crate::signing::team_for(team, || crate::signing::collect_facts(udid))?;
    Ok(RunnerBuild::Physical {
        team,
        bundle_prefix: bundle_prefix.map(str::to_string),
    })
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
        } => build_signed(udid, team, bundle_prefix).map_err(|e| e.to_string()),
        BuildAsked::Recorded => match record(leases, udid)? {
            Record::Build(build) => Ok(build),
            Record::Simulator => Ok(RunnerBuild::Simulator),
            Record::PhoneUnsaid(because) => Err(unsaid(udid, because)),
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
            Record::PhoneUnsaid(_),
            Some(RunnerTarget::Physical {
                team,
                bundle_prefix,
            }),
        ) => RunnerBuild::Physical {
            team: team.to_string(),
            bundle_prefix: bundle_prefix.map(str::to_string),
        },
        (Record::PhoneUnsaid(because), Some(RunnerTarget::Simulator) | None) => {
            return Err(unsaid(udid, because));
        }
    };
    let note = said.filter(|said| *said != recorded.target()).map(|said| {
        format!(
            "the runner on {udid} is built again as it was recorded ({}), not as this \
             command would build one ({}); `smix runner down --device {udid}`, then this \
             command again, builds it anew",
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
