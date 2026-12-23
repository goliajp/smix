//! The runner bundle id prefix this machine keeps for a physical iPhone,
//! and what goes with a device when its last alias is unregistered.
//!
//! Kept by the device's id under the machine directory, never in the
//! registry row and never in a checkout.

use crate::CliError;
use smix_error::Cause;
use smix_lease::owners::runner_bundle_prefix as kept;
use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry, runner_bundle_prefix_refusal};
use std::path::PathBuf;

fn machine() -> Option<PathBuf> {
    smix_lease::store::machine_root()
}

/// Whether a device of `kind` has a prefix, and a record of how its
/// runner was signed: nothing here looks at the id of one that has not.
fn carries(kind: DeviceKind) -> bool {
    runner_bundle_prefix_refusal(kind).is_none()
}

/// The prefix kept for device `id`. A machine with no directory for
/// records keeps none, and so does a device that is no physical iPhone.
///
/// # Errors
///
/// The file is there and does not read as a prefix.
pub(crate) fn stored(kind: DeviceKind, id: &str) -> Result<Option<String>, String> {
    match machine() {
        Some(machine) if carries(kind) => kept::recorded(&machine, id).map_err(|e| e.to_string()),
        Some(_) | None => Ok(None),
    }
}

/// What one registration does to the prefix kept for its device, settled
/// before the registry row is written.
pub(crate) struct Registration {
    id: String,
    /// Where it is kept and what is kept there after; `None` leaves it.
    write: Option<(PathBuf, Option<String>)>,
    note: Option<String>,
}

/// What registering `alias` for device `id` with `flag` does to the
/// prefix kept for the device, given the `rows` the registry holds now.
///
/// The prefix is the device's, and a registration says the whole of its
/// alias's settings: the flag sets it, the same alias again without the
/// flag removes it, and another alias for a device that already has one
/// leaves it alone.
///
/// # Errors
///
/// The prefix could not be kept: no directory for records, an id that
/// cannot name a file, or a value that is no prefix.
pub(crate) fn registration<'a>(
    kind: DeviceKind,
    alias: &str,
    id: &str,
    flag: Option<&str>,
    rows: impl Iterator<Item = (&'a str, &'a RegisteredSim)>,
) -> Result<Registration, CliError> {
    let leave = |note| Registration {
        id: id.to_string(),
        write: None,
        note,
    };
    if !carries(kind) {
        return Ok(leave(None));
    }
    let machine = match (machine(), flag) {
        (Some(machine), _) => machine,
        (None, None) => return Ok(leave(None)),
        (None, Some(_)) => {
            return Err(CliError::host(
                "--runner-bundle-prefix: this machine has no directory for smix's records \
                 (none of SMIX_MACHINE_DIR, XDG_DATA_HOME and HOME is set), and the prefix is \
                 kept there, so nothing was registered",
            ));
        }
    };
    // the one way a path is refused is an id that names no file, and the
    // id is the one the caller is registering
    kept::path(&machine, id).map_err(|e| {
        let said = format!(
            "{e}: a physical iPhone's runner bundle id prefix is kept in a file named by \
             the device's id, so nothing was registered"
        );
        CliError::said(Cause::Flow, said)
    })?;
    if let Some(prefix) = flag
        && !kept::well_formed(prefix)
    {
        let said = format!("{prefix:?} is not a bundle id prefix, so nothing was registered");
        return Err(CliError::said(Cause::Flow, said));
    }
    let mut again = false;
    let mut others = Vec::new();
    for (name, row) in rows {
        if carries(row.kind) && row.udid.eq_ignore_ascii_case(id) {
            if name == alias {
                again = true;
            } else {
                others.push(name);
            }
        }
    }
    if flag.is_none() && !again && !others.is_empty() {
        return Ok(leave(None));
    }
    let was = kept::recorded(&machine, id);
    let unchanged = was.as_ref().ok().map(Option::as_deref) == Some(flag);
    let note = (!others.is_empty() && !unchanged).then(|| {
        let was = match &was {
            Ok(Some(prefix)) => prefix.as_str(),
            Ok(None) => "none",
            Err(_) => "unreadable",
        };
        format!(
            "{id} is also registered as {}: the runner bundle id prefix kept for it was \
             {was} and is now {}",
            others.join(", "),
            flag.unwrap_or("none")
        )
    });
    Ok(Registration {
        write: Some((machine, flag.map(str::to_string))),
        ..leave(note)
    })
}

impl Registration {
    /// Do it, once the row is written. The line it returns is for whoever
    /// reads the output: another alias of the device now has another prefix.
    ///
    /// # Errors
    ///
    /// The file could not be written or removed.
    pub(crate) fn apply(self) -> Result<Option<String>, CliError> {
        // `registration` refused an id that names no file and a value that
        // is no prefix: what is left to fail is the file itself
        match &self.write {
            Some((machine, Some(prefix))) => kept::record(machine, &self.id, prefix),
            Some((machine, None)) => kept::forget(machine, &self.id),
            None => Ok(()),
        }
        .map_err(kept_failure)?;
        Ok(self.note)
    }
}

/// A prefix that a registration settled and could not then keep or remove.
fn kept_failure(e: kept::PrefixError) -> CliError {
    use kept::PrefixError as E;
    let cause = match &e {
        // `registration` refused an id that names no file and a value that
        // is no prefix before the row was written
        E::BadId(_) | E::DotId { .. } | E::NotAPrefix { .. } => Cause::Smix,
        // the file of this machine's, which is what is left to fail
        E::Io { .. } | E::StillThere { .. } | E::NotHeld { .. } => Cause::Host,
    };
    CliError::said(cause, e.to_string())
}

/// Whose failure it is that the prefix of a device no alias names any more
/// was not removed.
fn forgotten(e: &kept::PrefixError) -> Cause {
    use kept::PrefixError as E;
    match e {
        // the id is read from this machine's registry, a ledger of its own,
        // and the file is this machine's
        E::BadId(_) | E::DotId { .. } | E::Io { .. } | E::StillThere { .. } => Cause::Host,
        // removing never reads or writes a prefix
        E::NotAPrefix { .. } | E::NotHeld { .. } => Cause::Smix,
    }
}

/// Whether an alias names the device `id` still: in the registry this
/// command reads, or in this machine's own when `SMIX_SIMS_JSON` names
/// another. One that does not read may name it.
pub(crate) fn still_named(id: &str) -> bool {
    let in_book = |book: &SimRegistry| book.all().any(|(_, r)| r.udid.eq_ignore_ascii_case(id));
    in_book(&crate::load_registry().registry)
        || SimRegistry::machine_dir()
            .is_some_and(|own| SimRegistry::load(&own).map_or(true, |own| in_book(&own)))
}

/// What `forget_device` could not remove, and whose failure that is.
#[derive(Debug)]
pub(crate) struct Unforgotten {
    pub(crate) cause: Cause,
    pub(crate) said: String,
}

/// Remove what this machine keeps by the id of a device no alias names any
/// more: its prefix, and the record of how its runner was signed. Each is
/// looked for again after it is removed. Only a physical iPhone has either.
///
/// # Errors
///
/// Every file that could not be removed, by name.
pub(crate) fn forget_device(kind: DeviceKind, id: &str) -> Result<(), Unforgotten> {
    if !carries(kind) {
        return Ok(());
    }
    let (Some(machine), Ok(leases)) = (machine(), smix_capsule::runner::machine_leases()) else {
        return Ok(());
    };
    let build_record = || {
        use smix_capsule::runner::build_record;
        build_record::remove(&leases, id).map_err(|e| e.to_string())?;
        let at = build_record::path(&leases, id).map_err(|e| e.to_string())?;
        match at.try_exists() {
            Ok(false) => Ok(()),
            Ok(true) => Err(format!(
                "{} is still there after it was removed",
                at.display()
            )),
            Err(e) => Err(format!("{}: {e}", at.display())),
        }
    };
    let prefix = kept::forget(&machine, id).map_err(|e| (forgotten(&e), e.to_string()));
    // the record of the build is a file of this machine's in each way it fails
    let record = build_record().map_err(|said| (Cause::Host, said));
    let failed: Vec<(Cause, String)> = [prefix, record]
        .into_iter()
        .filter_map(Result::err)
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    let cause = if failed.iter().any(|(cause, _)| *cause == Cause::Smix) {
        Cause::Smix
    } else {
        Cause::Host
    };
    let said: Vec<String> = failed.into_iter().map(|(_, said)| said).collect();
    Err(Unforgotten {
        cause,
        said: said.join("; "),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of each way keeping a prefix fails, at the file `at`.
    fn every_failure() -> [(kept::PrefixError, Cause); 6] {
        use kept::PrefixError as E;
        let at = || {
            PathBuf::from("m")
                .join("runner-bundle-prefix")
                .join("made-up")
        };
        let bad = smix_lease::store::LeaseError::BadDeviceId {
            device_id: "a b".into(),
        };
        [
            // `registration` refused these before `apply` was reached
            (E::BadId(bad), Cause::Smix),
            (E::DotId { id: "..".into() }, Cause::Smix),
            (
                E::NotAPrefix {
                    prefix: "team".into(),
                    at: at(),
                },
                Cause::Smix,
            ),
            // a file of this machine's
            (
                E::Io {
                    at: at(),
                    source: std::io::Error::other("denied"),
                },
                Cause::Host,
            ),
            (E::StillThere { at: at() }, Cause::Host),
            (
                E::NotHeld {
                    at: at(),
                    id: "00008999-000A11C0FFEE007E".into(),
                    held: None,
                },
                Cause::Host,
            ),
        ]
    }

    #[test]
    fn a_prefix_a_registration_could_not_keep_says_whose_failure_it_is() {
        let mut judged = 0;
        for (e, cause) in every_failure() {
            let words = e.to_string();
            let failed = kept_failure(e);
            assert_eq!(failed.whose(), cause, "{words}");
            assert_eq!(failed.to_string(), words);
            judged += 1;
        }
        assert_eq!(judged, 6);
    }

    #[test]
    fn a_prefix_of_a_device_no_alias_names_that_was_not_removed_says_whose_failure_it_is() {
        let forgetting = [
            Cause::Host,
            Cause::Host,
            Cause::Smix,
            Cause::Host,
            Cause::Host,
            Cause::Smix,
        ];
        let mut judged = 0;
        for ((e, _), cause) in every_failure().into_iter().zip(forgetting) {
            assert_eq!(forgotten(&e), cause, "{e}");
            judged += 1;
        }
        assert_eq!(judged, 6);
    }

    // the command line refuses such a value first, so only a call reaches it
    #[test]
    fn a_value_that_is_no_prefix_is_the_caller_s_writing() {
        assert!(machine().is_some(), "the test's machine has a directory");
        let id = "00008999-000A11C0FFEE007E";
        let rows = std::iter::empty();
        let Err(refused) = registration(DeviceKind::PhysicalIos, "phone", id, Some("nope"), rows)
        else {
            panic!("a value of one segment is no prefix");
        };
        assert_eq!(refused.whose(), Cause::Flow);
        assert_eq!(
            refused.to_string(),
            "\"nope\" is not a bundle id prefix, so nothing was registered"
        );
    }
}
