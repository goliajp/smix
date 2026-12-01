//! Words passed to and read from an Android device's shell.

/// `s` as one word for the device's `sh`: single-quoted, with any single
/// quote inside closed, escaped and reopened.
pub(crate) fn shell_quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The activity `cmd package resolve-activity --brief` names for
/// `bundle_id`, in the form `am start -n <pkg>/<this>` takes.
pub(crate) fn activity_from_brief(text: &str, bundle_id: &str) -> Option<String> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with(&format!("{bundle_id}/")))
        .and_then(|l| l.strip_prefix(bundle_id))
        .map(|rest| rest.trim_start_matches('/').to_string())
        // `.Main` is relative to the package; `com.x.ui.Main` is a
        // class named in full, which an app whose namespace differs from
        // its applicationId prints — a dot in front of that names a
        // class that does not exist, and the app did not start.
        .map(|a| {
            if a.starts_with('.') || a.contains('.') {
                a
            } else {
                format!(".{a}")
            }
        })
        .filter(|a| a.len() > 1)
}
