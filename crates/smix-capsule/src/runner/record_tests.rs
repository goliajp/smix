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
const FORGETS: [fn(&smix_lease::store::LeaseDir, &str); 2] = [
    |leases, udid| forget_runner_row(leases, udid, &recorded(leases, udid).proc),
    |leases, udid| forget_runner_lease(leases, &recorded(leases, udid)).expect("forget"),
];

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

#[test]
fn a_runner_whose_row_cannot_be_written_leaves_no_build_record() {
    const PHONE: &str = "00008999-000A11C0FFEE003E";
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(dir.path().join("leases"));
    // where this process writes the ledger before it is moved into place
    let next = format!(".{PHONE}.{}.tmp", std::process::id());
    std::fs::create_dir_all(leases.path().join(next)).expect("take the place of the next write");
    let why = record_runner_lease(
        &leases,
        PHONE,
        22095,
        std::process::id(),
        None,
        Path::new("/tmp/runner-22095.log"),
        RunnerTarget::Physical {
            team: "ZZTEAM0002",
            bundle_prefix: None,
        },
    )
    .expect_err("the ledger cannot be written");
    assert!(!why.contains("still there"), "{why}");
    let builds = dir.path().join("runner-builds");
    assert!(builds.is_dir(), "no build record was written: {why}");
    assert_eq!(build_record::read(&leases, PHONE), Ok(None));
}

// red when the row is told apart by its kind or its pid alone
#[test]
fn a_bring_up_takes_back_no_row_that_cannot_be_told_to_be_its_own() {
    use smix_lease::ProcIdentity;
    const PHONE: &str = "00008999-000A11C0FFEE004E";
    let at = |pid, started_at: &str| ProcIdentity {
        pid,
        started_at: started_at.into(),
        cmd: "xcodebuild test".into(),
    };
    let then = "Sun Dec 20 10:00:00 2026";
    let later = "Sun Dec 20 10:00:07 2026";
    for (recorded, started, goes) in [
        (at(4242, then), at(4242, then), true),
        (at(4343, then), at(4242, then), false),
        (at(4242, later), at(4242, then), false),
        (at(4242, ""), at(4242, then), false),
        (at(4242, ""), at(4242, ""), false),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let leases = smix_lease::store::LeaseDir::at(dir.path().join("leases"));
        let signed = build_record::Signed {
            team: "ZZTEAM0002".into(),
            bundle_prefix: None,
        };
        build_record::write_for(&leases, PHONE, &signed, &recorded).expect("its build");
        let row = smix_lease::Resource::Runner {
            port: 22095,
            proc: recorded.clone(),
            bundle: None,
            log: None,
        };
        smix_lease::store::add_resource(&leases, PHONE, row).expect("its row");
        crate::runner_rows::take_back_runner_row(&leases, PHONE, &started).expect("asked");
        let lease = smix_lease::store::read(&leases, PHONE).expect("the ledger reads");
        let build = build_record::read(&leases, PHONE).expect("the record reads");
        assert_eq!(
            (lease.is_none(), build.is_none()),
            (goes, goes),
            "{recorded:?} for {started:?}"
        );
    }
}

#[test]
fn a_bring_up_whose_row_is_gone_already_still_takes_its_build_record() {
    const PHONE: &str = "00008999-000A11C0FFEE006E";
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(dir.path().join("leases"));
    let mine = |pid| smix_lease::ProcIdentity {
        pid,
        started_at: "Sun Dec 20 10:00:00 2026".into(),
        cmd: "xcodebuild test".into(),
    };
    let signed = build_record::Signed {
        team: "ZZTEAM0002".into(),
        bundle_prefix: None,
    };
    for (of, goes) in [(4242, true), (4343, false)] {
        build_record::write_for(&leases, PHONE, &signed, &mine(of)).expect("a build");
        crate::runner_rows::take_back_runner_row(&leases, PHONE, &mine(4242)).expect("asked");
        let build = build_record::read(&leases, PHONE).expect("the record reads");
        assert_eq!(build.is_none(), goes, "the build of {of}");
    }
}
