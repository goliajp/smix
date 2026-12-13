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
        RunnerTarget::Simulator,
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
    assert_eq!(
        build_for(&leases, "UDID-REC", BuildAsked::Recorded),
        Ok(RunnerBuild::Simulator),
        "a simulator's runner was recorded as signed"
    );
}

/// The two ways a runner's row is dropped: by the bring-up that did not
/// finish, and by the teardown.
const FORGETS: [fn(&smix_lease::store::LeaseDir, &str); 2] = [forget_runner_row, |leases, udid| {
    forget_runner_lease(leases, &recorded(leases, udid)).expect("forget");
}];

fn recorded(
    leases: &smix_lease::store::LeaseDir,
    udid: &str,
) -> crate::runner_state::RecordedRunner {
    crate::runner_state::find_recorded(leases, crate::runner_state::Lookup::Device(udid))
        .expect("read")
        .expect("a runner was recorded")
}

#[test]
fn how_a_phone_s_runner_was_signed_is_recorded_with_it_and_dropped_with_it() {
    const PHONE: &str = "00008999-000A11C0FFEE006E";
    let mut dropped = 0;
    for forget in FORGETS {
        let dir = tempfile::tempdir().expect("tempdir");
        let leases = smix_lease::store::LeaseDir::at(dir.path().join("leases"));
        let signed = RunnerBuild::Physical {
            team: "ZZTEAM0002".into(),
            bundle_prefix: Some("com.example.team".into()),
        };
        record_runner_lease(
            &leases,
            PHONE,
            22095,
            std::process::id(),
            None,
            Path::new("/tmp/runner-22095.log"),
            signed.target(),
        )
        .expect("record");
        assert_eq!(
            build_for(&leases, PHONE, BuildAsked::Recorded),
            Ok(signed),
            "nothing says how the runner just recorded was signed"
        );
        let file = dir
            .path()
            .join("runner-builds")
            .join(format!("{PHONE}.json"));
        assert!(file.is_file(), "it is not said in the device's own file");
        // the ledger holds the runner's row and no row for how it was built:
        // every smix on the machine reads this file, and a kind one of them
        // has no name for is a ledger it cannot read
        let ledger: serde_json::Value = serde_json::from_slice(
            &std::fs::read(smix_lease::store::lease_path(&leases, PHONE).expect("a path"))
                .expect("the ledger file"),
        )
        .expect("json");
        let kinds: Vec<&str> = ledger["resources"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|row| row["kind"].as_str().expect("a kind"))
            .collect();
        assert_eq!(kinds, ["runner"], "{ledger:#}");

        forget(&leases, PHONE);
        let left = smix_lease::store::read(&leases, PHONE).expect("read the ledger");
        assert_eq!(
            left.map(|l| l.resources.len()),
            None,
            "a row outlived the runner it describes"
        );
        assert!(
            !file.exists(),
            "the record of how the runner was signed outlived it"
        );
        dropped += 1;
    }
    assert_eq!(dropped, 2);
}

#[test]
fn a_teardown_returns_the_build_record_it_could_not_drop() {
    const PHONE: &str = "00008999-000A11C0FFEE005E";
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(dir.path().join("leases"));
    record_runner_lease(
        &leases,
        PHONE,
        22095,
        std::process::id(),
        None,
        Path::new("/tmp/runner-22095.log"),
        RunnerTarget::Simulator,
    )
    .expect("record");
    let file = build_record::path(&leases, PHONE).expect("a path");
    std::fs::create_dir_all(file.parent().expect("a directory")).expect("mkdir");
    // a link to itself: there, and reading it fails
    std::os::unix::fs::symlink(&file, &file).expect("a link");
    let why = forget_runner_lease(&leases, &recorded(&leases, PHONE))
        .expect_err("the record is still there and the teardown did not say so");
    assert!(why.contains(&file.display().to_string()), "{why}");
    assert!(why.contains(PHONE), "{why}");
    assert!(file.symlink_metadata().is_ok(), "the record is gone");
}
