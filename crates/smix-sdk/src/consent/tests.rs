use super::*;
use smix_simctl::registry::RegisteredSim;

const PHONE: &str = "FAKEPHONE01";

fn phone() -> RegisteredSim {
    let mut row: RegisteredSim = serde_json::from_value(serde_json::json!({
        "deviceName": "made-up", "udid": PHONE, "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    row.kind = DeviceKind::PhysicalAndroid;
    row
}

#[test]
fn the_device_s_current_consent_counts_under_each_alias() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let path = dir.path();
    SimRegistry::register(path, "a-first", phone()).expect("first alias");
    SimRegistry::register(path, "z-last", phone()).expect("second alias");
    let read = |name| from_registry(&MergedRegistry::of_machine(path).expect("registry"), name);
    assert_eq!(read(PHONE), Consent::Missing);
    SimRegistry::allow_destructive(path, "a-first").expect("grant");
    for named in ["a-first", "z-last", PHONE] {
        assert_eq!(read(named), Consent::Given, "{named}");
    }
    SimRegistry::revoke_destructive(path, "z-last").expect("revoke");
    assert_eq!(read("a-first"), Consent::Missing);
    assert_eq!(read("FAKEPHONE02"), Consent::NotRegistered);
}

#[test]
fn each_refusal_names_the_action_and_what_to_do_about_it() {
    let said = |consent| {
        answer(PHONE, "clear_app_sandbox", consent)
            .expect_err("no consent")
            .to_string()
    };
    let grant = format!("smix sim allow-destructive --device {PHONE}");
    let missing = said(Consent::Missing);
    assert!(missing.contains(&grant), "{missing}");
    assert!(missing.contains("clearing the app's data"), "{missing}");
    let mut asked = 0;
    for action in ["clear_app_sandbox", "uninstall", "pasteboard_set"] {
        for consent in [
            Consent::Missing,
            Consent::NotRegistered,
            Consent::Refused(Refusal::NotTakenOver {
                file: "sims.json".into(),
                alias: PHONE.into(),
            }),
        ] {
            let why = answer(PHONE, action, consent).expect_err("no consent");
            let why = why.to_string();
            let owner = why.find("the person who owns FAKEPHONE01 to decide");
            assert!(
                owner.is_some() && owner < why.find(&grant),
                "{action}: {why}"
            );
            asked += 1;
        }
    }
    assert_eq!(asked, 9);
    let unregistered = said(Consent::NotRegistered);
    assert!(unregistered.contains(&grant), "{unregistered}");
    assert!(unregistered.contains("smix sim register"), "{unregistered}");
    let unread = said(Consent::Unread("torn".into()));
    assert!(unread.contains("could not be read"), "{unread}");
    assert!(unread.contains("torn"), "{unread}");
    assert_eq!(answer(PHONE, "uninstall", Consent::Given).ok(), Some(()));
}

#[test]
fn a_registry_that_does_not_open_is_not_an_empty_one() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let read = || from_registry(&SimRegistry::open_books(Some(dir.path()), &[]), PHONE);
    assert_eq!(read(), Consent::NotRegistered, "a machine with no registry");
    std::fs::create_dir(dir.path().join("kv")).expect("a store directory");
    std::fs::create_dir(dir.path().join("store.lock")).expect("the lock path is a directory");
    let Consent::Unread(why) = read() else {
        panic!("an unreadable store read as an empty registry")
    };
    assert!(why.contains("store.lock"), "{why}");
}
