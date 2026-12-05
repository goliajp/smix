//! Words passed to and read from an Android device's shell.

/// `s` as one word for the device's `sh`: single-quoted, with any single
/// quote inside closed, escaped and reopened.
pub(crate) fn shell_quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
