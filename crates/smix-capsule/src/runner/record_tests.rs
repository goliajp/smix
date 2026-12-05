use super::*;

#[test]
fn a_recorded_runner_reads_back_with_its_bundle_and_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(dir.path().join("leases"));
    record_runner_lease(
        &leases,
        "UDID-REC",
        22093,
        std::process::id(),
        Some("com.example.app"),
        Path::new("/tmp/runner-22093.log"),
    )
    .expect("record");
    let st = crate::runner_state::find(&leases, crate::runner_state::Lookup::Port(22093))
        .expect("reads")
        .expect("the runner just recorded is not found on its port");
    assert_eq!(st.udid, "UDID-REC");
    assert_eq!(
        st.bundle.as_deref(),
        Some("com.example.app"),
        "the bundle `up` was given is not in the record — `up --force` would refuse its own runner"
    );
    assert_eq!(st.log.as_deref(), Some(Path::new("/tmp/runner-22093.log")));
}
