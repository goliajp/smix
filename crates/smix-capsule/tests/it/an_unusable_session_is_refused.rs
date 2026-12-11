//! A runner of ours whose `/health` answers and whose session does not is
//! refused, and the refusal keeps what the probe of the session read.

use smix_capsule::runner::{AlreadyServing, ServedBy, SessionProbe, decide_already_serving};

use super::session_split::state;

#[test]
fn ours_and_dead_refuses_with_both_facts_and_the_way_out() {
    let st = state("UDID-1", Some("com.example.app"));
    let probe = SessionProbe::Gone {
        reason: "not-running".into(),
        hint: "reinstalled out from under the runner".into(),
    };
    let AlreadyServing::Refuse {
        by: ServedBy::ThisUnusable { probe: kept },
        message,
    } = decide_already_serving(
        Some(&st),
        22087,
        "UDID-1",
        Some("com.example.app"),
        &probe,
        false,
        None,
    )
    else {
        panic!("a dead session must not be reported as up");
    };
    assert_eq!(kept, probe, "the refusal keeps what the probe read");
    assert!(
        message.contains("/health"),
        "say what did answer: {message}"
    );
    assert!(
        message.contains("session"),
        "say what did not answer: {message}"
    );
    assert!(
        message.contains("not-running"),
        "the runner's own reason belongs in the sentence: {message}"
    );
    assert!(
        message.contains("smix runner cycle"),
        "name the command that recovers it: {message}"
    );
    assert!(
        message.contains("--force"),
        "name the flag that recovers it in place: {message}"
    );
}

#[test]
fn ours_and_silent_is_the_same_refusal() {
    let st = state("UDID-1", None);
    let probe = SessionProbe::Silent {
        detail: "connected, then nothing before the deadline".into(),
    };
    let verdict = decide_already_serving(Some(&st), 22087, "UDID-1", None, &probe, false, None);
    assert!(
        matches!(&verdict, AlreadyServing::Refuse { by: ServedBy::ThisUnusable { probe: kept }, message } if kept == &probe && message.contains("smix runner cycle")),
        "silence is not usability either: {verdict:?}"
    );
}
