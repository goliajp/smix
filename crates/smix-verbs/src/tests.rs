use super::*;

#[test]
fn find_by_maestro_hits() {
    let e = find_by_maestro("tapOn").unwrap();
    assert_eq!(e.smix_name, "tap");
    assert_eq!(e.category, VerbCategory::Tap);
}

#[test]
fn find_by_smix_hits() {
    let e = find_by_smix("tap").unwrap();
    assert_eq!(e.maestro_name, "tapOn");
}

#[test]
fn find_by_smix_returns_first_when_multiple_match() {
    // `pressKey` is the smix name for both `pressKey` and `back`
    // entries. find_by_smix returns the FIRST hit — that's
    // documented behavior; consumers wanting disambiguation
    // must scan VERB_TABLE directly.
    let e = find_by_smix("pressKey").unwrap();
    assert!(e.maestro_name == "pressKey" || e.maestro_name == "back");
}

#[test]
fn is_known_covers_both_forms() {
    assert!(is_known_verb("tapOn"));
    assert!(is_known_verb("tap"));
    assert!(is_known_verb("assertVisible"));
    assert!(is_known_verb("expect"));
    assert!(!is_known_verb("nonexistent"));
}

#[test]
fn extendedwait_maps_to_expect() {
    let e = find_by_maestro("extendedWaitUntil").unwrap();
    assert_eq!(e.smix_name, "expect");
    assert_eq!(e.category, VerbCategory::Assert);
    assert_eq!(e.arg_shape, ArgShape::Mapping);
}

#[test]
fn table_has_no_duplicate_maestro_names() {
    let mut seen = Vec::new();
    for e in VERB_TABLE {
        if seen.contains(&e.maestro_name) {
            panic!("duplicate maestro_name: {}", e.maestro_name);
        }
        seen.push(e.maestro_name);
    }
}

#[test]
fn each_category_has_at_least_one_entry() {
    for cat in [
        VerbCategory::Tap,
        VerbCategory::Input,
        VerbCategory::Assert,
        VerbCategory::ControlFlow,
        VerbCategory::Lifecycle,
        VerbCategory::Media,
        VerbCategory::Gesture,
        VerbCategory::Device,
        VerbCategory::SmixNative,
        VerbCategory::Utility,
    ] {
        let count = verbs_in_category(cat).count();
        assert!(count > 0, "category {cat:?} has no entries");
    }
}

#[test]
fn table_covers_v0_2_5_migrate_default_rules() {
    // Sanity: every maestro name from smix-migrate's original
    // DEFAULT_RULES table is present here.
    for name in [
        "tapOn",
        "assertVisible",
        "assertNotVisible",
        "extendedWaitUntil",
        "inputText",
        "eraseText",
        "clearState",
        "clearKeychain",
        "runFlow",
        "launchApp",
        "stopApp",
        "killApp",
        "openLink",
        "back",
        "hideKeyboard",
        "pressKey",
        "scroll",
        "scrollUntilVisible",
        "swipe",
        "retry",
    ] {
        assert!(
            find_by_maestro(name).is_some(),
            "v0.2.5 DEFAULT_RULES verb {name:?} missing from VERB_TABLE"
        );
    }
}

#[test]
fn table_covers_smix_native_verbs() {
    for name in [
        "fixture",
        "webviewEval",
        "drag",
        "pinch",
        "hoverOn",
        "hoverAway",
        "rightClickOn",
        "mouseWheel",
        "mouseDrag",
        "setWindowSize",
    ] {
        assert!(
            find_by_smix(name).is_some() || find_by_maestro(name).is_some(),
            "smix-native verb {name:?} missing from VERB_TABLE"
        );
    }
}
