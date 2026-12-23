use super::*;

use smix_error::Cause;

const APP: &str = "com.example.app";

fn named(package: &str) -> Resumed {
    Resumed::Named {
        package: package.into(),
        activity: ".Main".into(),
        user: None,
        task: None,
    }
}

fn judged(now: &Resumed, previous: Option<&Resumed>) -> Unverified {
    resumed_otherwise((now, previous), "front", |at| said_resumed(now, APP, at))
}

#[test]
fn the_same_other_app_at_the_last_two_looks_differs_and_two_are_still_changing() {
    let (a, b) = (named("com.example.a"), named("com.example.b"));
    let value = |package: Option<&str>| ReadValue::of(json!({ "front": package }));

    let same = judged(&b, Some(&b));
    assert_eq!(same.read(), Some(&value(Some("com.example.b"))));
    assert_eq!(same.whose(), Some(Cause::Device));

    let two = judged(&b, Some(&a));
    assert_eq!(two.read(), None);
    assert_eq!(
        two.last_reads(),
        Some(&[value(Some("com.example.a")), value(Some("com.example.b"))])
    );
    assert!(
        two.why().contains(
            "said com.example.a is resumed at one look and com.example.b is resumed at the next"
        ),
        "{two:?}"
    );

    let gone = judged(&Resumed::NoneResumed, Some(&a));
    assert_eq!(
        gone.last_reads(),
        Some(&[value(Some("com.example.a")), value(None)])
    );
    assert_eq!(
        judged(&Resumed::NoneResumed, Some(&Resumed::NoneResumed)).read(),
        Some(&value(None))
    );
}

/// A dump that says nothing of the app in front is no read of it, at the
/// last look or at the one before.
#[test]
fn a_dump_that_says_nothing_is_told_by_kind_and_never_judged() {
    let other = named("com.example.other");
    let mut checked = 0;
    for (silent, said) in [
        (Resumed::EmptyDump, "an empty dump"),
        (Resumed::NoLine, "with no `ResumedActivity:` line"),
        (Resumed::Unparsed, "names no component smix can read"),
    ] {
        for previous in [None, Some(&silent), Some(&other)] {
            let not = judged(&silent, previous);
            assert_eq!(not.whose(), None, "{not:?}");
            assert_eq!(not.last_reads(), None, "{not:?}");
            assert!(not.why().contains(said), "{not:?}");
        }
        let once = judged(&other, Some(&silent));
        assert_eq!((once.whose(), once.last_reads()), (None, None), "{once:?}");
        checked += 1;
    }
    assert_eq!(checked, 3);
}

/// `pidof` matches one process name: none of the app's says neither that it
/// ended nor that it runs, so only a process it has keeps the failure.
#[test]
fn an_app_not_in_front_fails_only_where_it_has_a_process() {
    let other = named("com.example.other");
    let not = judged(&other, Some(&other));
    let behind = behind_or_unknown(not.clone(), Ok(true), APP);
    assert_eq!(behind, not);
    for (running, said) in [
        (Ok(false), "pidof found no process named com.example.app"),
        (
            Err("device offline".into()),
            "whether com.example.app has a process was not read: device offline",
        ),
    ] {
        let unknown = behind_or_unknown(not.clone(), running, APP);
        assert_eq!(unknown.whose(), None, "{unknown:?}");
        assert!(unknown.why().starts_with(not.why()), "{unknown:?}");
        assert!(unknown.why().contains(said), "{unknown:?}");
    }
}
