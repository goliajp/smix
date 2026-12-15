//! Recording and taking back the opt-in: granted and revoked for a device,
//! which is every row this registry has for it.

use super::*;

/// What taking a device's consent back found and wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedConsent {
    /// The alias the device ref resolved to.
    pub alias: String,
    /// Whether the device was allowed: every one of its aliases was.
    pub was_allowed: bool,
    /// The aliases whose row carried the opt-in, and no longer does; empty
    /// when there was nothing to take back.
    pub taken_from: Vec<String>,
}

#[derive(Clone, Copy)]
enum Subject<'a> {
    Reference(&'a str),
    Identifier(&'a str),
}

impl<'a> Subject<'a> {
    fn word(self) -> &'a str {
        match self {
            Self::Reference(word) | Self::Identifier(word) => word,
        }
    }
}

impl SimRegistry {
    /// Allow destructive actions on one registered device, once.
    ///
    /// Recorded on every alias this registry has for the device, so each of
    /// its names gets one answer. The registry is held from the read to the
    /// last write, so a registration or a removal made at the same time
    /// comes wholly before or after.
    ///
    /// Returns the alias the ref resolved to and whether every alias was
    /// already allowed — the caller can then say "already allowed"
    /// instead of implying something changed. A write that fails part way
    /// leaves the aliases disagreeing, which reads as refused.
    ///
    /// # Errors
    ///
    /// [`RegistryError::UnknownDevice`] when nothing matches the ref. The
    /// opt-in is per device, so there is nothing to record it against —
    /// and silently creating an entry would mean allowing destruction on
    /// a device nobody registered.
    pub fn allow_destructive(
        path: &Path,
        device_ref: &str,
    ) -> Result<(String, bool), RegistryError> {
        Self::allow_subject(path, Subject::Reference(device_ref))
    }

    /// Grant consent by an identifier already resolved to a device.
    ///
    /// # Errors
    ///
    /// Reports the same errors as the grant by device reference.
    pub fn allow_destructive_by_id(path: &Path, id: &str) -> Result<(String, bool), RegistryError> {
        Self::allow_subject(path, Subject::Identifier(id))
    }

    fn allow_subject(path: &Path, subject: Subject<'_>) -> Result<(String, bool), RegistryError> {
        let Some(store) = read_store(path)? else {
            return Err(Self::default().unknown(subject.word()));
        };
        let reg = Self::rows_in(&store, path)?;
        let (alias, named) = reg.resolve_subject(subject)?;
        let refusing = reg
            .rows_of(&named.udid)
            .filter(|(_, row)| !row.destructive_opt_in.is_on());
        let mut already = true;
        for (alias, row) in refusing {
            Self::put_row(&store, path, alias, &row.allowing(true))?;
            already = false;
        }
        Ok((alias.to_string(), already))
    }

    /// Take back [`Self::allow_destructive`] from a registered device.
    ///
    /// Every alias of the device loses it: the grant is asked for by one
    /// name, and a phone still open under another is not closed. The
    /// registry is held throughout, as a grant holds it.
    ///
    /// # Errors
    ///
    /// [`RegistryError::UnknownDevice`] when nothing matches the ref;
    /// [`RegistryError::StillAllowed`] when a write failed, naming the
    /// aliases that still carry the opt-in.
    pub fn revoke_destructive(
        path: &Path,
        device_ref: &str,
    ) -> Result<RevokedConsent, RegistryError> {
        Self::revoke_subject(path, Subject::Reference(device_ref))
    }

    /// Revoke consent by an identifier already resolved to a device.
    ///
    /// # Errors
    ///
    /// Reports the same errors as the revoke by device reference.
    pub fn revoke_destructive_by_id(
        path: &Path,
        id: &str,
    ) -> Result<RevokedConsent, RegistryError> {
        Self::revoke_subject(path, Subject::Identifier(id))
    }

    fn revoke_subject(path: &Path, subject: Subject<'_>) -> Result<RevokedConsent, RegistryError> {
        let Some(store) = read_store(path)? else {
            return Err(Self::default().unknown(subject.word()));
        };
        let reg = Self::rows_in(&store, path)?;
        let (alias, named) = reg.resolve_subject(subject)?;
        let allowing: Vec<_> = reg
            .rows_of(&named.udid)
            .filter(|(_, row)| row.destructive_opt_in.is_on())
            .collect();
        withhold_each(&allowing, |alias, row| {
            Self::put_row(&store, path, alias, &row.allowing(false))
        })?;
        Ok(RevokedConsent {
            alias: alias.to_string(),
            was_allowed: allowing.len() == reg.rows_of(&named.udid).count(),
            taken_from: allowing.iter().map(|(a, _)| a.to_string()).collect(),
        })
    }

    fn resolve_subject(
        &self,
        subject: Subject<'_>,
    ) -> Result<(&str, &RegisteredSim), RegistryError> {
        match subject {
            Subject::Reference(device_ref) => self.row_named(device_ref),
            Subject::Identifier(id) => self.rows_of(id).next().ok_or_else(|| self.unknown(id)),
        }
    }

    /// The row `device_ref` names, with an alias before a device name or an
    /// identifier, as [`Self::lookup`] has it: consent goes to the device
    /// the same word would erase.
    fn row_named(&self, device_ref: &str) -> Result<(&str, &RegisteredSim), RegistryError> {
        let by_alias = self.sims.get_key_value(device_ref);
        let found = by_alias.or_else(|| {
            self.sims
                .iter()
                .find(|(_, sim)| sim.device_name == device_ref || sim.matches_id(device_ref))
        });
        found
            .map(|(alias, sim)| (alias.as_str(), sim))
            .ok_or_else(|| self.unknown(device_ref))
    }

    pub(super) fn unknown(&self, device_ref: &str) -> RegistryError {
        RegistryError::UnknownDevice {
            device_ref: device_ref.to_string(),
            known: self
                .sims
                .iter()
                .flat_map(|(alias, sim)| [alias.clone(), sim.device_name.clone()])
                .collect(),
        }
    }
}

impl RegisteredSim {
    pub(super) fn allowing(&self, allowed: bool) -> Self {
        Self {
            destructive_opt_in: RowOptIn::of(allowed),
            ..self.clone()
        }
    }
}

/// Write each row in turn; a write that fails leaves it and the rows after
/// it allowing, and the error names them.
fn withhold_each(
    rows: &[(&str, &RegisteredSim)],
    write: impl Fn(&str, &RegisteredSim) -> Result<(), RegistryError>,
) -> Result<(), RegistryError> {
    for (done, (alias, sim)) in rows.iter().enumerate() {
        write(alias, sim).map_err(|source| RegistryError::StillAllowed {
            aliases: rows.iter().skip(done).map(|(a, _)| a.to_string()).collect(),
            source: Box::new(source),
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_revoke_that_stops_part_way_names_what_still_allows() {
        let row: RegisteredSim = serde_json::from_value(serde_json::json!({
            "udid": "FAKEPARTWAY01", "kind": "physicalAndroid", "deviceName": "a phone",
            "runtime": "", "deviceType": "", "destructiveOptIn": true,
        }))
        .expect("a row");
        let rows = [("one", &row), ("two", &row), ("three", &row)];
        let written = std::cell::RefCell::new(Vec::new());
        let stopped = withhold_each(&rows, |alias, _| {
            written.borrow_mut().push(alias.to_string());
            match alias {
                "two" => Err(io_at(Path::new("devices"))("no space left")),
                _ => Ok(()),
            }
        });
        let said = stopped.expect_err("the second write failed").to_string();
        assert_eq!(written.into_inner(), ["one", "two"]);
        assert!(
            said.contains("recorded on two, three") && said.contains("no space left"),
            "{said}"
        );
        assert!(
            said.ends_with("\n  smix sim revoke-destructive --device two"),
            "{said}"
        );
    }
}
