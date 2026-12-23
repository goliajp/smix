use super::*;
use smix_lease::ProcIdentity;
use smix_lease::store::add_resource;

const PHONE: &str = "00008999-000A11C0FFEE004E";

fn ledger() -> (tempfile::TempDir, LeaseDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path().join("leases"));
    (dir, leases)
}

fn nobody() -> ProcIdentity {
    ProcIdentity {
        pid: 999_999,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "smix runner forward".into(),
    }
}

fn forwarded(leases: &LeaseDir) {
    let forward = Resource::PortForward {
        local_port: 22195,
        device_port: 22195,
        proc: nobody(),
    };
    add_resource(leases, PHONE, forward).expect("record the forward");
}

fn built(leases: &LeaseDir, prefix: Option<&str>) {
    let build = build_record::Signed {
        team: "ZZTEAM0002".into(),
        bundle_prefix: prefix.map(str::to_string),
    };
    build_record::write(leases, PHONE, Some(&build)).expect("record the build");
}

fn signed(prefix: Option<&str>) -> RunnerBuild {
    RunnerBuild::Physical {
        team: "ZZTEAM0002".into(),
        bundle_prefix: prefix.map(str::to_string),
    }
}

#[test]
fn a_recorded_build_is_what_a_rebuild_is() {
    let mut read = 0;
    for prefix in [Some("com.example.team"), None] {
        let (_dir, leases) = ledger();
        forwarded(&leases);
        built(&leases, prefix);
        assert_eq!(
            build_for(&leases, PHONE, BuildAsked::Recorded),
            Ok(signed(prefix))
        );
        read += 1;
    }
    assert_eq!(read, 2);
}

#[test]
fn a_phone_with_no_record_is_refused_by_name_and_a_simulator_is_not() {
    let (_dir, leases) = ledger();
    assert_eq!(
        build_for(&leases, PHONE, BuildAsked::Recorded),
        Ok(RunnerBuild::Simulator),
        "no ledger: nothing says it is a phone"
    );
    built(&leases, None);
    assert_eq!(
        build_for(&leases, PHONE, BuildAsked::Recorded),
        Ok(RunnerBuild::Simulator),
        "a record left behind by a ledger that is gone was read as a runner's"
    );
    build_record::write(&leases, PHONE, None).expect("forget");
    forwarded(&leases);
    let why = build_for(&leases, PHONE, BuildAsked::Recorded).expect_err("a phone, unsaid");
    for part in [
        "does not say which team signed it",
        "Nothing was stopped",
        "smix runner down --device 00008999-000A11C0FFEE004E",
        "smix runner up --device 00008999-000A11C0FFEE004E --app <bundle-id> --team <TEAM>",
        "--runner-bundle-prefix <PREFIX>",
    ] {
        assert!(why.contains(part), "{part:?} missing from: {why}");
    }
}

#[test]
fn a_new_build_is_a_simulator_s_unless_the_registry_says_a_phone() {
    let (_dir, leases) = ledger();
    let asked = |physical| BuildAsked::New {
        physical,
        team: Some("ZZTEAM0002"),
        bundle_prefix: Some("com.example.team"),
    };
    assert_eq!(
        build_for(&leases, PHONE, asked(false)),
        Ok(RunnerBuild::Simulator)
    );
    assert_eq!(
        build_for(&leases, PHONE, asked(true)),
        Ok(signed(Some("com.example.team")))
    );
}

#[test]
fn a_rebuild_follows_the_record_and_says_when_the_command_would_build_another() {
    let (_dir, leases) = ledger();
    forwarded(&leases);
    let said = RunnerTarget::Physical {
        team: "ZZTEAM0009",
        bundle_prefix: None,
    };
    // nothing recorded: the team the command names is the only one known
    assert_eq!(
        rebuild_for(&leases, PHONE, Some(said)),
        Ok((
            RunnerBuild::Physical {
                team: "ZZTEAM0009".into(),
                bundle_prefix: None
            },
            None
        ))
    );
    assert!(rebuild_for(&leases, PHONE, Some(RunnerTarget::Simulator)).is_err());
    assert!(rebuild_for(&leases, PHONE, None).is_err());

    built(&leases, Some("com.example.team"));
    let (build, note) = rebuild_for(&leases, PHONE, Some(said)).expect("recorded");
    assert_eq!(build, signed(Some("com.example.team")));
    let note = note.expect("the two differ");
    assert!(
        note.contains("team ZZTEAM0002, bundle ids under com.example.team")
            && note.contains("team ZZTEAM0009, bundle ids under dev.smix"),
        "{note}"
    );
    let same = signed(Some("com.example.team"));
    assert_eq!(
        rebuild_for(&leases, PHONE, Some(same.target())),
        Ok((same.clone(), None))
    );
    assert_eq!(rebuild_for(&leases, PHONE, None), Ok((same, None)));
}

#[test]
fn a_record_that_does_not_parse_stops_a_rebuild_and_is_not_read_as_none() {
    let (dir, leases) = ledger();
    forwarded(&leases);
    let file = dir
        .path()
        .join("runner-builds")
        .join(format!("{PHONE}.json"));
    std::fs::create_dir_all(file.parent().expect("a directory")).expect("mkdir");
    std::fs::write(&file, "{not json").expect("a broken file");
    let said = RunnerTarget::Physical {
        team: "ZZTEAM0009",
        bundle_prefix: None,
    };
    let mut refused = 0;
    for why in [
        build_for(&leases, PHONE, BuildAsked::Recorded).expect_err("recorded"),
        rebuild_for(&leases, PHONE, Some(said)).expect_err("a rebuild that names a team"),
        rebuild_for(&leases, PHONE, None).expect_err("a rebuild"),
    ] {
        assert!(
            why.contains(&file.display().to_string())
                && why.contains("does not read as the record of how the runner on"),
            "{why}"
        );
        refused += 1;
    }
    assert_eq!(refused, 3);
}

#[test]
fn a_ledger_that_is_dropped_whole_takes_the_record_with_it() {
    let (dir, leases) = ledger();
    forwarded(&leases);
    built(&leases, Some("com.example.team"));
    let file = dir
        .path()
        .join("runner-builds")
        .join(format!("{PHONE}.json"));
    assert!(
        file.is_file(),
        "the record was not written where it is read"
    );
    forget_device(&leases, PHONE).expect("forget the device");
    assert_eq!(
        smix_lease::store::read(&leases, PHONE).expect("read"),
        None,
        "the ledger is still there"
    );
    assert!(
        !file.exists(),
        "the record outlived the ledger it stood beside"
    );
    forget_device(&leases, PHONE).expect("forgetting twice is not an error");
}

fn runner_row(leases: &LeaseDir, proc: ProcIdentity) {
    let runner = Resource::Runner {
        port: 22195,
        proc,
        bundle: Some("dev.fixture".into()),
        log: None,
    };
    add_resource(leases, PHONE, runner).expect("record the runner");
}

fn a_runner(pid: u32) -> ProcIdentity {
    ProcIdentity {
        pid,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "xcodebuild test-without-building".into(),
    }
}

#[test]
fn a_record_written_for_another_runner_says_nothing_of_the_one_there() {
    let (_dir, leases) = ledger();
    forwarded(&leases);
    let build = build_record::Signed {
        team: "ZZTEAM0002".into(),
        bundle_prefix: Some("com.example.team".into()),
    };
    build_record::write_for(&leases, PHONE, &build, &a_runner(4242)).expect("record");

    // the runner the record was written for
    runner_row(&leases, a_runner(4242));
    assert_eq!(signed_as(&leases, PHONE), Ok(Some(build.clone())));
    assert_eq!(
        build_for(&leases, PHONE, BuildAsked::Recorded),
        Ok(signed(Some("com.example.team")))
    );

    // an smix that keeps no record took it down and brought another up
    let (_dir, leases) = ledger();
    forwarded(&leases);
    build_record::write_for(&leases, PHONE, &build, &a_runner(4242)).expect("record");
    runner_row(&leases, a_runner(5151));
    assert_eq!(
        signed_as(&leases, PHONE),
        Ok(None),
        "a record of a runner that is gone was read as the one there"
    );
    let why = build_for(&leases, PHONE, BuildAsked::Recorded)
        .expect_err("a rebuild signed as a runner that is gone was");
    assert!(why.contains("does not say which team signed it"), "{why}");
    let said = RunnerTarget::Physical {
        team: "ZZTEAM0009",
        bundle_prefix: None,
    };
    assert_eq!(
        rebuild_for(&leases, PHONE, Some(said)),
        Ok((
            RunnerBuild::Physical {
                team: "ZZTEAM0009".into(),
                bundle_prefix: None
            },
            None
        ))
    );
}

fn registered(dir: &std::path::Path, kind: smix_simctl::registry::DeviceKind) {
    let device = smix_simctl::registry::RegisteredSim {
        device_name: "fixture".into(),
        kind,
        destructive_opt_in: Default::default(),
        udid: PHONE.into(),
        runtime: String::new(),
        device_type: String::new(),
        avd_name: None,
        locale: None,
        runner_port: None,
    };
    smix_simctl::registry::SimRegistry::register(&dir.join("devices"), "fixture", device)
        .expect("register");
}

#[test]
fn a_registered_phone_whose_forward_row_is_gone_is_not_rebuilt_for_a_simulator() {
    use smix_simctl::registry::DeviceKind;
    let mut judged = 0;
    for (kind, phone) in [
        (Some(DeviceKind::PhysicalIos), true),
        (Some(DeviceKind::Simulator), false),
        (None, false),
    ] {
        let (dir, leases) = ledger();
        if let Some(kind) = kind {
            registered(dir.path(), kind);
        }
        runner_row(&leases, a_runner(4242));
        let rebuilt = build_for(&leases, PHONE, BuildAsked::Recorded);
        if phone {
            let why = rebuilt.expect_err("a phone's runner was rebuilt for a simulator");
            for part in [
                "is on a device registered as a physical one",
                "does not say which team signed it",
                "Nothing was stopped",
            ] {
                assert!(why.contains(part), "{part:?} missing from: {why}");
            }
            assert!(rebuild_for(&leases, PHONE, None).is_err());
        } else {
            assert_eq!(rebuilt, Ok(RunnerBuild::Simulator), "{kind:?}");
        }
        judged += 1;
    }
    assert_eq!(judged, 3);
}
