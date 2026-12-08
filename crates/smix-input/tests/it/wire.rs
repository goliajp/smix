//! Wire round-trip for KeyName + SwipeDirection.

use smix_input::{KeyName, SwipeDirection};

#[test]
fn swipe_direction_camel_case_wire() {
    for (d, expected) in [
        (SwipeDirection::Up, "\"up\""),
        (SwipeDirection::Down, "\"down\""),
        (SwipeDirection::Left, "\"left\""),
        (SwipeDirection::Right, "\"right\""),
    ] {
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(json, expected);
        let parsed: SwipeDirection = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, d);
    }
}

#[test]
fn key_name_camel_case_wire() {
    let cases = [
        (KeyName::Return, "\"return\""),
        (KeyName::Delete, "\"delete\""),
        (KeyName::Tab, "\"tab\""),
        (KeyName::Space, "\"space\""),
        (KeyName::Escape, "\"escape\""),
        (KeyName::ArrowUp, "\"arrowUp\""),
        (KeyName::ArrowDown, "\"arrowDown\""),
        (KeyName::ArrowLeft, "\"arrowLeft\""),
        (KeyName::ArrowRight, "\"arrowRight\""),
    ];
    for (k, expected) in cases {
        let json = serde_json::to_string(&k).unwrap();
        assert_eq!(json, expected);
        let parsed: KeyName = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, k);
    }
}

#[test]
fn display_impl_matches_as_str() {
    assert_eq!(format!("{}", KeyName::ArrowUp), "arrowUp");
    assert_eq!(format!("{}", SwipeDirection::Left), "left");
}

/// The one typed statement of what a swipe direction is: screen y grows
/// downward, so a finger travelling up ends above where it started.
#[test]
fn a_swipe_direction_is_the_way_the_finger_travels() {
    assert_eq!(
        SwipeDirection::Up.finger_path(),
        ((0.5, 0.7), (0.5, 0.3)),
        "up: the finger ends higher on the screen"
    );
    assert_eq!(
        SwipeDirection::Left.finger_path(),
        ((0.7, 0.5), (0.3, 0.5)),
        "left: the finger ends nearer the left edge"
    );
    let mut seen = std::collections::HashSet::new();
    for d in SwipeDirection::ALL {
        seen.insert(d);
        let (from, to) = d.finger_path();
        assert_eq!(
            d.opposite().finger_path(),
            (to, from),
            "{d}: the opposite direction is the same path walked backwards"
        );
        assert_eq!(d.opposite().opposite(), d);
    }
    assert_eq!(seen.len(), 4, "ALL names each direction once");
}

#[test]
fn an_anchored_swipe_travels_the_same_way_and_stays_on_the_screen() {
    let (x, y) = SwipeDirection::Down.finger_end_from((0.2, 0.25));
    assert_eq!(x, 0.2);
    assert!(
        (y - 0.65).abs() < 1e-9,
        "down from 0.25 lifts at 0.65, got {y}"
    );
    assert_eq!(SwipeDirection::Up.finger_end_from((0.5, 0.1)), (0.5, 0.0));
    assert_eq!(
        SwipeDirection::Right.finger_end_from((0.9, 0.5)),
        (1.0, 0.5)
    );
}
