//! A private directory for one test's store.

/// Removed when the returned value is dropped, so keep it for the test.
pub(crate) fn temp_root(name: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(&format!("smix-store-{name}-"))
        .tempdir()
        .expect("temp root")
}
