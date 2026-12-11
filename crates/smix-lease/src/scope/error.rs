//! Why a scope could not be read, changed or removed, each reason apart.

use std::path::PathBuf;

/// A failure of [`super::ScopeDir`]. Its words are the sentence the
/// failure has always been said in.
#[derive(Debug)]
pub enum ScopeError {
    /// The name is not one a scope's file can have.
    BadName {
        /// The name as the caller gave it.
        name: String,
    },
    /// No scope of the name is declared, or the one there covers no
    /// device.
    Undeclared {
        /// The name as the caller gave it.
        name: String,
        /// The other scopes of this machine, or why they could not be
        /// listed.
        others: Result<Vec<String>, Box<ScopeError>>,
    },
    /// No file of the name exists to remove.
    Absent {
        /// The name as the caller gave it.
        name: String,
    },
    /// A file or directory of the scopes could not be read, written,
    /// created, locked or removed.
    Io {
        /// The file or directory.
        path: PathBuf,
        /// What the system said.
        error: std::io::Error,
    },
    /// A scope's file is there and does not parse.
    Malformed {
        /// The file.
        path: PathBuf,
        /// What the parser said.
        error: serde_json::Error,
    },
    /// A scope could not be turned into the text of its file.
    Unwritable(serde_json::Error),
    /// A scope's file holds a waiter whose `until` cannot be counted, which
    /// the command that queued it checked: the file was changed by hand.
    Unsettled {
        /// The file.
        path: PathBuf,
        /// What counting the `until` said.
        why: String,
    },
}

impl ScopeError {
    pub(super) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |error| Self::Io { path, error }
    }
}

impl std::fmt::Display for ScopeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadName { name } => write!(
                f,
                "scope name {name:?}: use letters, digits, '-', '_' and '.', not starting with '.'"
            ),
            Self::Undeclared { name, others } => {
                let others = match others {
                    Ok(names) => {
                        let others: Vec<&str> = names
                            .iter()
                            .map(String::as_str)
                            .filter(|n| n != name)
                            .collect();
                        if others.is_empty() {
                            "this machine has no other".to_string()
                        } else {
                            format!("this machine has {}", others.join(", "))
                        }
                    }
                    Err(e) => format!("the others could not be listed: {e}"),
                };
                write!(
                    f,
                    "no scope {name} is declared ({others}); \
                     `smix lease scope {name} --device <device>` declares it"
                )
            }
            Self::Absent { name } => write!(f, "no scope {name} on this machine"),
            Self::Io { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Malformed { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Unwritable(error) => write!(f, "{error}"),
            Self::Unsettled { why, .. } => f.write_str(why),
        }
    }
}

impl std::error::Error for ScopeError {}
