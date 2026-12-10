//! An Android bring-up is finished when the automation behind the runner
//! sees an app, not when `/health` answers: an instrumentation that
//! crashed and was restarted answers `/health` while every tree it reads
//! is empty.
//!
//! The question is asked by one call, in the function that waits for
//! `/health`. Deleting the call alone does not compile, since nothing
//! else calls what it calls; deleting both, or answering for the runner
//! in that arm, compiles and says "runner up" for a runner that sees
//! nothing. Driving the bring-up itself takes a device and `adb install`,
//! so the wiring is read from the source.

use std::path::Path;

const ASKED_BY: &str = "confirm_android_ready(serial, port, opts)";

/// What `runner_or_nothing` does once the wait for `/health` is over:
/// the arms of its match on that wait.
fn after_health(source: &str) -> Option<&str> {
    let (_, body) = source.split_once("fn runner_or_nothing(")?;
    let (_, arms) = body.split_once("match wait_for_health(")?;
    let (arms, _) = arms.split_once("\n}\n")?;
    Some(arms)
}

/// Whether the arm for a runner that answered asks what it sees.
fn asks_what_the_runner_sees(source: &str) -> bool {
    after_health(source).is_some_and(|arms| {
        arms.lines().any(|line| {
            let line = line.trim();
            line.starts_with("Ok(") && line.contains(ASKED_BY)
        })
    })
}

#[test]
fn a_runner_that_answers_health_is_asked_what_it_sees_before_up_says_so() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runner_android/unfinished.rs");
    let source = std::fs::read_to_string(&path).expect("the bring-up's source is readable");
    assert!(
        asks_what_the_runner_sees(&source),
        "{}: a runner that answered /health is no longer asked what its automation sees",
        path.display()
    );

    // the same source with that arm answering for the runner is told apart
    let answered = source.replace(ASKED_BY, "Ok(())");
    assert_ne!(answered, source);
    assert!(!asks_what_the_runner_sees(&answered));
    // and so is one where the call sits outside the match
    let moved = source.replace("fn runner_or_nothing(", "fn another(");
    assert!(!asks_what_the_runner_sees(&moved));
}
