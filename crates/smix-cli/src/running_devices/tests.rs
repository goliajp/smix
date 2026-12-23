use super::*;
use smix_simctl::registry::RegisteredSim;

const SIMULATOR: &str = "0F0F0F0F-1111-2222-3333-444444444444";
const PHONE: &str = "MADEUPSERIAL07";
const UNKNOWN: &str = "00000000-MADEUPMADEUP0000";

fn registered(kind: DeviceKind, id: &str) -> SimRegistry {
    let mut registry = SimRegistry::default();
    let sim: RegisteredSim = serde_json::from_value(serde_json::json!({
        "deviceName": "made up", "kind": kind, "udid": id, "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    registry.insert("made-up", sim);
    registry
}

/// The answer with what failed in words, for comparing.
fn worded<T, E: std::fmt::Display>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

fn simctl_unread(registry: SimRegistry) -> Running {
    Running {
        registry,
        simulators: Err(ListUnread::Simulators(DeviceControlError::Spawn(
            std::io::Error::other("xcrun exited 1"),
        )))
        .into(),
        emulators: Ok(vec!["emulator-5998".into(), PHONE.into()]),
        not_ready: Vec::new(),
        process_on: |_| Ok(None),
    }
}

#[test]
fn a_list_that_was_not_read_answers_for_none_of_its_devices() {
    let running = simctl_unread(SimRegistry::default());
    assert_eq!(worded(running.has("emulator-5998")), Ok(Runs::Yes));
    assert_eq!(worded(running.has("emulator-5996")), Ok(Runs::No));
    let unread = worded(running.has(SIMULATOR)).expect_err("simctl's list was not read");
    assert!(
        unread.contains(SIMULATOR) && unread.contains("simctl could not list"),
        "{unread}"
    );
}

/// The registry says which list a device is in. A phone is in neither,
/// whatever adb lists and whatever simctl could not: it is not asked
/// about, and that is said, not failed.
#[test]
fn a_device_is_asked_of_the_list_its_registered_kind_is_in() {
    let mut said = 0;
    for kind in [DeviceKind::PhysicalAndroid, DeviceKind::PhysicalIos] {
        let running = simctl_unread(registered(kind, PHONE));
        match running.has(PHONE) {
            Ok(Runs::NotAsked(of, why)) => {
                assert_eq!(of, Some(kind));
                assert!(
                    why.contains(PHONE)
                        && why.contains("physical device")
                        && why.contains("was not read"),
                    "{why}"
                );
                said += 1;
            }
            other => panic!("{kind:?}: a phone was asked about: {other:?}"),
        }
        assert_eq!(worded(running.runs(PHONE)), Ok(false));
        assert_eq!(
            worded(running.if_running::<_, String>(PHONE, Ok(Some(90)))),
            Ok(None)
        );
    }
    assert_eq!(said, 2);

    // registered as an emulator under a serial of no emulator's shape
    let running = simctl_unread(registered(DeviceKind::Emulator, PHONE));
    assert_eq!(worded(running.has(PHONE)), Ok(Runs::Yes));
    // registered as a simulator under an id of no simulator's shape
    let running = simctl_unread(registered(DeviceKind::Simulator, PHONE));
    let unread = worded(running.has(PHONE)).expect_err("simctl's list was not read");
    assert!(unread.contains("simctl could not list"), "{unread}");

    let running = simctl_unread(SimRegistry::default());
    match running.has(UNKNOWN) {
        Ok(Runs::NotAsked(None, why)) => assert!(
            why.contains(UNKNOWN) && why.contains("what kind of device"),
            "{why}"
        ),
        other => panic!("a device of no known kind was asked about: {other:?}"),
    }
}

#[test]
fn whether_a_device_runs_is_asked_only_when_something_would_hold_of_it() {
    let running = simctl_unread(SimRegistry::default());
    // nothing would hold: the list that was not read is not asked
    let none = running.if_running::<u64, String>(SIMULATOR, Ok(None));
    assert_eq!(worded(none), Ok(None));
    let unread = worded(running.if_running::<_, String>(SIMULATOR, Ok(Some(90))))
        .expect_err("it would be reclaimed if it ran, and that was not read");
    assert!(unread.contains("simctl could not list"), "{unread}");
    let unread =
        running.if_running::<u64, String>(SIMULATOR, Err("its holder could not be read".into()));
    assert!(
        matches!(&unread, Err(IfRunning::NotRead(e)) if e.party() == Some(Cause::Host)),
        "whether it runs was not read, and simctl that did not start is the host's: {unread:?}"
    );
    let unlisted = |e: DeviceControlError| Running {
        registry: SimRegistry::default(),
        simulators: Err(ListUnread::Simulators(e)).into(),
        emulators: Ok(Vec::new()),
        not_ready: Vec::new(),
        process_on: |_| Ok(None),
    };
    let refused = unlisted(DeviceControlError::ListExited {
        subcommand: "list devices".into(),
        code: Some(3),
        stderr: "simctl: the device list is not available".into(),
    });
    let unread = refused.has(SIMULATOR);
    assert!(
        matches!(&unread, Err(e) if e.party().is_none()),
        "simctl exiting in failure says only its own words: {unread:?}"
    );
    let unparsed = unlisted(DeviceControlError::Malformed {
        subcommand: "list devices".into(),
        detail: "expected value at line 1 column 1".into(),
    });
    let unread = unparsed.has(SIMULATOR);
    assert!(
        matches!(&unread, Err(e) if e.party() == Some(Cause::Smix)),
        "a list simctl gave that smix could not read is smix's: {unread:?}"
    );
    let on = running.if_running::<_, String>("emulator-5998", Ok(Some(90)));
    assert_eq!(worded(on), Ok(Some(90)));
    let off = running.if_running::<_, String>("emulator-5996", Ok(Some(90)));
    assert_eq!(worded(off), Ok(None));
    let off = running.if_running::<u64, _>("emulator-5996", Err("unreadable".to_string()));
    assert_eq!(worded(off), Ok(None));
    let on = running.if_running::<u64, _>("emulator-5998", Err("unreadable".to_string()));
    assert!(matches!(on, Err(IfRunning::Would(w)) if w == "unreadable"));
}

/// An emulator adb does not list runs when its process does, and one whose
/// process was not read is not off.
#[test]
fn an_emulator_off_adb_s_list_is_asked_of_the_process_table() {
    const SERIAL: &str = "emulator-5996";
    let runs = Running {
        process_on: |_| {
            Ok(Some(smix_adb::EmulatorProcess {
                pid: 7,
                avd: "phone".into(),
                port: None,
            }))
        },
        ..simctl_unread(SimRegistry::default())
    };
    assert_eq!(
        worded(runs.if_running::<_, String>(SERIAL, Ok(Some(90)))),
        Ok(Some(90))
    );
    let unread = Running {
        process_on: |_| Err("no table".into()),
        ..simctl_unread(SimRegistry::default())
    };
    let why = unread.if_running::<_, String>(SERIAL, Ok(Some(90)));
    assert!(
        matches!(&why, Err(IfRunning::Process(why))
            if why == "whether emulator-5996 is running was not read: no table"),
        "{why:?}"
    );
}
