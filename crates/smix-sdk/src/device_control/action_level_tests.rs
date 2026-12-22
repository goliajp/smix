use super::*;

/// The trait's method names, read out of this file's own source.
///
/// Reading the source rather than listing them again is the point: a
/// second hand-written list is a second thing to forget to update,
/// and the failure mode of forgetting is a device action nobody
/// classified — which, once admission is enforced, means an action
/// that slipped in without anyone deciding what it costs.
fn trait_methods() -> Vec<String> {
    let src = include_str!("../device_control.rs");
    let start = src
        .find("pub trait DeviceControl")
        .expect("trait declaration");
    // Brace-count to the end of the trait. Stopping at the first `}`
    // would stop inside `as_ios_simctl`'s default body and report a
    // trait with two methods — a parser that finds nothing agrees
    // with a table that lists nothing, and the test would pass while
    // checking air.
    let body = &src[start..];
    let mut depth = 0usize;
    let mut end = body.len();
    let mut seen_open = false;
    for (i, c) in body.char_indices() {
        match c {
            '{' => {
                depth += 1;
                seen_open = true;
            }
            '}' => {
                depth -= 1;
                if seen_open && depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &body[..end];
    let mut names = Vec::new();
    for line in body.lines() {
        let t = line.trim();
        let sig = t
            .strip_prefix("async fn ")
            .or_else(|| t.strip_prefix("fn "));
        if let Some(sig) = sig
            && let Some(name) = sig.split(['(', '<', ' ']).next()
            && !name.is_empty()
        {
            names.push(name.to_string());
        }
    }
    names
}

#[test]
fn the_parser_actually_finds_the_trait() {
    // The check above is only as good as this: a parser that returned
    // an empty list would make both parity tests vacuously true.
    let methods = trait_methods();
    assert!(
        methods.len() > 15,
        "parsed only {} methods — the parser, not the trait, is wrong: {methods:?}",
        methods.len()
    );
    assert!(methods.iter().any(|m| m == "uninstall"));
    assert!(methods.iter().any(|m| m == "screenshot"));
}

#[test]
fn every_trait_method_has_a_level() {
    let missing: Vec<_> = trait_methods()
        .into_iter()
        .filter(|m| action_level(m).is_none())
        .collect();
    assert!(
        missing.is_empty(),
        "DeviceControl methods with no level: {missing:?}\n\
             An unclassified action is one nobody decided the cost of."
    );
}

#[test]
fn every_trait_method_says_what_it_does_on_every_kind_of_device() {
    let missing: Vec<_> = trait_methods()
        .into_iter()
        .filter(|m| !ACTION_PLATFORMS.iter().any(|(name, _)| name == m))
        .collect();
    assert!(
        missing.is_empty(),
        "DeviceControl methods with no platform row: {missing:?}\n\
             §9 #1 requires a loud refusal when a capability is not there. A \
             method nobody answered for is the quiet degradation it forbids."
    );
}

/// A refusal on an Apple device has to leave the caller somewhere
/// to go, and for these two the somewhere differs: a simulator
/// needs no route because it already shares this machine's
/// loopback; a phone has no route to open at all.
///
/// Asserted on the text because that is what a caller reads. A cell
/// that merely said `RefusedByName` with an empty `instead` would
/// satisfy the type and strand the reader — which is the dead end
/// `Availability`'s own doc says it exists to prevent.
#[test]
fn the_two_apple_refusals_of_a_reverse_say_where_to_go_instead() {
    use smix_simctl::registry::DeviceKind;

    for action in ["reverse_port", "reverse_port_remove"] {
        let Some(Availability::RefusedByName { why, instead, .. }) =
            availability(action, DeviceKind::Simulator)
        else {
            panic!("{action} on a simulator should refuse by name");
        };
        assert!(why.contains("network stack"), "{action}: {why}");
        assert!(instead.contains("127.0.0.1"), "{action}: {instead}");

        let Some(Availability::RefusedByName { why, instead, .. }) =
            availability(action, DeviceKind::PhysicalIos)
        else {
            panic!("{action} on a phone should refuse by name");
        };
        assert!(why.contains("host-to-device"), "{action}: {why}");
        assert!(instead.contains("over the"), "{action}: {instead}");

        for kind in [DeviceKind::Emulator, DeviceKind::PhysicalAndroid] {
            assert_eq!(
                availability(action, kind),
                Some(Availability::Works),
                "{action} is driven on {kind:?}"
            );
        }
    }
}

#[test]
fn the_platform_table_names_no_method_that_does_not_exist() {
    let methods = trait_methods();
    let phantom: Vec<_> = ACTION_PLATFORMS
        .iter()
        .map(|(m, _)| *m)
        .filter(|m| !methods.iter().any(|t| t == m))
        .collect();
    assert!(
        phantom.is_empty(),
        "the platform table names methods the trait does not have: {phantom:?}"
    );
}

#[test]
fn a_refusal_that_cannot_say_what_to_do_instead_is_a_dead_end() {
    let mut mute = Vec::new();
    for (name, row) in ACTION_PLATFORMS {
        for (idx, cell) in row.iter().enumerate() {
            if let Availability::RefusedByName { why, instead, .. } = cell
                && (why.trim().is_empty() || instead.trim().is_empty())
            {
                mute.push(format!("{name} on {:?}", DeviceKind::ALL[idx]));
            }
        }
    }
    assert!(
        mute.is_empty(),
        "refusals with nothing to say: {mute:?}\n\
             'Refused by name' means it can name what it refused, why, and \
             what to do instead. Two out of three is a dead end."
    );
}

#[test]
fn the_table_is_indexed_the_way_it_says_it_is() {
    // The rows are `[Availability; 4]` and the reader is told they
    // are in `DeviceKind::ALL` order. Nothing in the type says so,
    // so a fifth kind — or a reordering — would silently shift every
    // cell by one, and each cell would still be a valid answer to
    // the wrong question.
    assert_eq!(
        DeviceKind::ALL.len(),
        4,
        "the platform rows are fixed-width; a new DeviceKind needs a column, \
             and every row filled in for it"
    );
    assert_eq!(
        availability("send_push", DeviceKind::Simulator),
        Some(Availability::Works),
        "a simulator can be sent a push"
    );
    assert!(
        matches!(
            availability("send_push", DeviceKind::PhysicalIos),
            Some(Availability::RefusedByName { .. })
        ),
        "a phone cannot; if this passes as Works the row is off by one"
    );
    assert_eq!(availability("no_such_action", DeviceKind::Simulator), None);
}

#[test]
fn the_table_names_no_method_that_does_not_exist() {
    let methods = trait_methods();
    let phantom: Vec<_> = ACTION_LEVELS
        .iter()
        .map(|(m, _)| *m)
        .filter(|m| !methods.iter().any(|t| t == m))
        .collect();
    assert!(
        phantom.is_empty(),
        "the level table names methods the trait does not have: {phantom:?}"
    );
}

#[test]
fn the_methods_that_destroy_data_are_marked_as_such() {
    // Named one by one rather than derived, because this is the list
    // whose wrongness costs the most, and deriving it from the same
    // table it checks would prove nothing.
    for m in [
        "uninstall",
        "keychain_reset",
        "privacy_reset_all",
        "clear_app_sandbox",
        "user_defaults_delete",
    ] {
        assert_eq!(
            action_level(m),
            Some(ActionLevel::Destructive),
            "{m} takes data away and must be classed Destructive"
        );
    }
}

#[test]
fn reads_are_not_dressed_up_as_writes() {
    for m in [
        "screenshot",
        "capture_bgra",
        "pasteboard_get",
        "frontmost_app",
        "crash_reports",
    ] {
        assert_eq!(
            action_level(m),
            Some(ActionLevel::Observe),
            "{m} only reads"
        );
    }
}

/// Arranging a handset is Android's alone, and each Apple cell has
/// to say which tool was asked and what to do instead.
///
/// The `instead` half is what makes a refusal usable: a message that
/// only says no gets worked around rather than read, which is why
/// the table's own type demands one. Asserting it is non-empty keeps
/// a future cell from satisfying the type with `""`.
#[test]
fn arranging_a_phone_is_android_only_and_apple_says_where_to_go() {
    use smix_simctl::registry::DeviceKind::{Emulator, PhysicalAndroid, PhysicalIos, Simulator};

    for action in ["wake", "set_stay_awake", "frontmost_app", "crash_reports"] {
        for kind in [Emulator, PhysicalAndroid] {
            assert_eq!(
                availability(action, kind),
                Some(Availability::Works),
                "{action} is driven over adb on {kind:?}"
            );
        }
        // a simulator's crash reports are on this machine and name it
        let apple: &[_] = if action == "crash_reports" {
            assert_eq!(
                availability(action, Simulator),
                Some(Availability::Works),
                "a simulator's reports name the coalition it ran in"
            );
            &[PhysicalIos]
        } else {
            &[Simulator, PhysicalIos]
        };
        for &kind in apple {
            match availability(action, kind) {
                Some(Availability::RefusedByName { why, instead, .. }) => {
                    assert!(
                        !why.is_empty(),
                        "{action} on {kind:?} refuses without a reason"
                    );
                    assert!(
                        !instead.is_empty(),
                        "{action} on {kind:?} refuses without a way forward"
                    );
                }
                other => panic!("{action} on {kind:?} should refuse by name, got {other:?}"),
            }
        }
    }
}

/// One name table, and every variant reachable through it.
///
/// The count is the number of variants, so adding one without a
/// spelling fails here rather than in whichever surface asks first.
#[test]
fn every_permission_has_exactly_one_spelling_that_parses() {
    assert_eq!(Permission::ALL.len(), 18, "one entry per enum variant");
    for permission in Permission::ALL {
        assert_eq!(
            Permission::from_name(permission.name()),
            Ok(*permission),
            "{} does not parse from its own name",
            permission.name()
        );
    }
}

/// Case and the older spellings both land, and a misspelling is an
/// error naming every alternative — never a silent no-op, which
/// would grant nothing while the flow went on reporting success.
#[test]
fn a_misspelled_permission_is_an_error_that_lists_the_real_ones() {
    assert_eq!(Permission::from_name("CAMERA"), Ok(Permission::Camera));
    assert_eq!(
        Permission::from_name(" media-library "),
        Ok(Permission::Media)
    );
    assert_eq!(
        Permission::from_name("locationalways"),
        Ok(Permission::LocationAlways)
    );
    // Both of these were unreachable from the yaml name table until
    // it was folded into this one.
    assert_eq!(Permission::from_name("storage"), Ok(Permission::Storage));
    assert_eq!(
        Permission::from_name("post-notifications"),
        Ok(Permission::PostNotifications)
    );
    assert_eq!(
        Permission::from_name("local-network"),
        Ok(Permission::LocalNetwork)
    );
    assert_eq!(
        Permission::LocalNetwork.to_android(),
        Some("android.permission.ACCESS_LOCAL_NETWORK")
    );
    assert_eq!(Permission::LocalNetwork.to_simctl(), None);

    let err = Permission::from_name("camra").expect_err("a misspelling is not a permission");
    assert!(err.contains("camra"), "says what it could not read: {err}");
    assert!(err.contains("camera"), "lists the real ones: {err}");
}
