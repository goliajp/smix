use super::*;
use smix_simctl::registry::RegisteredSim;

const PHONE: &str = "FAKEPHONE01";

fn row(kind: DeviceKind, udid: &str, allowed: bool) -> RegisteredSim {
    let mut row: RegisteredSim = serde_json::from_value(serde_json::json!({
        "deviceName": "made-up", "udid": udid, "runtime": "", "deviceType": "",
        "destructiveOptIn": allowed,
    }))
    .expect("a registry row");
    row.kind = kind;
    row
}

#[test]
fn a_phone_is_open_when_one_of_its_aliases_is() {
    let mut registry = SimRegistry::default();
    registry.insert("a-first", row(DeviceKind::PhysicalAndroid, PHONE, false));
    assert_eq!(in_registry(&registry, PHONE), Consent::Missing);
    registry.insert("z-last", row(DeviceKind::PhysicalAndroid, PHONE, true));
    for named in ["a-first", "z-last", PHONE] {
        assert_eq!(in_registry(&registry, named), Consent::Given, "{named}");
    }
    assert_eq!(
        in_registry(&registry, "FAKEPHONE02"),
        Consent::NotRegistered
    );
}

#[test]
fn a_row_that_calls_the_phone_an_emulator_opens_nothing() {
    let mut registry = SimRegistry::default();
    registry.insert("odd", row(DeviceKind::Emulator, PHONE, true));
    assert_eq!(in_registry(&registry, PHONE), Consent::Missing);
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
    assert_eq!(why_unread(dir.path()), None, "a machine with no registry");
    std::fs::write(dir.path().join("sims.json"), "{ not json").expect("written");
    let why = why_unread(dir.path()).expect("a torn registry read as one");
    assert!(why.contains("sims.json"), "{why}");
}
