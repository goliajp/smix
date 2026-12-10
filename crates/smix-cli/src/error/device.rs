//! Sentences a device command builds around a typed error: whose failure
//! it is, is read from the error and never from the sentence.

use super::CliError;
use smix_simctl::registry::RegistryError;

impl CliError {
    /// `said`, built around a registry error and judged as that error is.
    pub(crate) fn registry_said(e: &RegistryError, said: impl Into<String>) -> Self {
        Self::said(super::registry_cause(e), said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_error::Cause;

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
}
