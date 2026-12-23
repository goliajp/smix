//! How a device whose holder did not read is named, and the command that
//! looks at it.

use std::fmt;

/// The device a holder was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnreadDevice {
    /// A device by its ledger id.
    Id(String),
    /// The device behind a port of this machine.
    BehindPort {
        /// The port.
        port: u16,
        /// The ledger that did not read, when one can be named.
        ledger: Option<String>,
    },
}

impl From<&str> for UnreadDevice {
    fn from(id: &str) -> Self {
        Self::Id(id.to_string())
    }
}

impl From<String> for UnreadDevice {
    fn from(id: String) -> Self {
        Self::Id(id)
    }
}

impl fmt::Display for UnreadDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => f.write_str(id),
            Self::BehindPort { port, ledger } => {
                write!(f, "the device behind port {port}")?;
                match ledger {
                    Some(id) => write!(f, " (ledger {id})"),
                    None => Ok(()),
                }
            }
        }
    }
}

impl UnreadDevice {
    /// `smix status` for it: of one device only when its id is known.
    pub(super) fn status_command(&self) -> String {
        match self {
            Self::Id(id)
            | Self::BehindPort {
                ledger: Some(id), ..
            } => format!("smix status {}", device_flag(id)),
            Self::BehindPort { ledger: None, .. } => "smix status".to_string(),
        }
    }
}

/// `--device` with `id`, also for one that looks like an option.
#[must_use]
pub fn device_flag(id: &str) -> String {
    let equals = if id.starts_with('-') { '=' } else { ' ' };
    format!("--device{equals}{}", typed(id))
}

/// `word` as a shell takes it whole.
pub(super) fn typed(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::UnreadDevice;

    #[test]
    fn an_id_that_looks_like_an_option_is_still_the_value() {
        let of = |id: &str| UnreadDevice::Id(id.into()).status_command();
        assert_eq!(of("-bad"), "smix status --device=-bad");
        assert_eq!(of("DEVICE-A"), "smix status --device DEVICE-A");
    }
}
