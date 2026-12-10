//! Sentences a device command builds around a typed error: whose failure
//! it is, is read from the error and never from the sentence.

use super::CliError;
use smix_error::Cause;
use smix_lease::store::LeaseError;
use smix_simctl::registry::RegistryError;

impl CliError {
    /// `said`, built around a registry error and judged as that error is.
    pub(crate) fn registry_said(e: &RegistryError, said: impl Into<String>) -> Self {
        Self::said(super::registry_cause(e), said)
    }

    /// `said`, built around an error of a device's ledger.
    pub(crate) fn lease_said(e: &LeaseError, said: impl Into<String>) -> Self {
        Self::said(lease_cause(e), said)
    }
}

/// Whose failure an error of a device's ledger is.
fn lease_cause(e: &LeaseError) -> Cause {
    match e {
        // a file of this machine's that cannot be read or written, or its
        // process table that did not answer
        LeaseError::Io { .. } | LeaseError::Malformed { .. } | LeaseError::Unverifiable { .. } => {
            Cause::Host
        }
        // the device the caller named has an id no file can be named by
        LeaseError::BadDeviceId { .. } => Cause::Flow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn io() -> std::io::Error {
        std::io::Error::other("no")
    }

    #[test]
    fn a_sentence_around_a_registry_error_is_judged_as_the_error() {
        let unread = RegistryError::Io {
            path: "p".into(),
            source: io(),
        };
        let said = CliError::registry_said(&unread, format!("read project device: {unread}"));
        assert_eq!(said.whose(), Cause::Host);
        assert_eq!(
            said.to_string(),
            "read project device: cannot read sim registry p: no"
        );
        let unknown = RegistryError::UnknownDevice {
            device_ref: "made-up".into(),
            known: Vec::new(),
        };
        let said = CliError::registry_said(&unknown, "migrate: x");
        assert_eq!(said.whose(), Cause::Flow);
    }

    #[test]
    fn a_ledger_s_error_is_the_host_s_unless_the_id_names_no_file() {
        let unread = LeaseError::Io {
            path: "p".into(),
            source: io(),
        };
        let malformed = LeaseError::Malformed {
            path: "p".into(),
            detail: "d".into(),
        };
        let unverifiable = LeaseError::Unverifiable {
            pid: 1,
            why: "no".into(),
        };
        let host = [unread, malformed, unverifiable];
        assert_eq!(host.len(), 3);
        for e in &host {
            assert_eq!(CliError::lease_said(e, e.to_string()).whose(), Cause::Host);
        }
        let bad = LeaseError::BadDeviceId {
            device_id: "a/b".into(),
        };
        let said = CliError::lease_said(&bad, bad.to_string());
        assert_eq!(said.whose(), Cause::Flow);
        assert_eq!(said.to_string(), bad.to_string());
    }
}
