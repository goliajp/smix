//! `sim settings hardware-keyboard=on` beside a recorded runner that takes
//! the connection and the request and never answers: what the device
//! reports is not read, and the sentence says how long each read was waited
//! for, not that the runner answered. Debug builds only, as the stand-in for
//! CoreSimulator is.
#![cfg(debug_assertions)]

use super::a_device_change_is_read_back::read_back;
use super::a_keyboard_set_on_is_read_until_the_device_reports_it::{keyboard_reads_of, switched};
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::an_act_is_read_back::{json, ok};
use super::plain_runner::runner;
use serde_json::json as value;
use std::time::Duration;

/// The read before the change (the `before` value) and the one after it
/// are each sent three times and waited for in full; the read after the
/// change ends the looking.
#[test]
#[ignore = "waits out every try of both reads at the route's full wait: about 306 s"]
fn a_keyboard_beside_a_runner_that_never_answers_says_how_long_it_was_waited_for() {
    let never = json(value!({})).held_for(Duration::from_secs(3600));
    let (port, asked) = runner(&[("/keyboard-state", never)], ok());
    let (said, took) = switched("keyboard-unanswered", "on", port, false);
    let reads = keyboard_reads_of(&asked);
    // three tries of the read before the change, three of the read after
    assert_eq!(reads, 6, "took {took:?}: {said}");
    read_back(&said, Err("hardware-keyboard was set to on"));
    let tries = u32::try_from(reads / 2).expect("a few tries");
    let each = smix_runner_client::route_limits::route_wait("/keyboard-state", false)
        .expect("the route's wait is fixed");
    let secs = |d: Duration| d.as_secs_f64();
    assert_eq!(
        said["why"],
        format!(
            "hardware-keyboard was set to on and was not read back: the runner recorded for \
             {SIMULATOR} on port {port} took the /keyboard-state request and did not answer \
             within {} s ({tries} tries of {} s); {}",
            secs(each * tries),
            secs(each),
            smix_runner_client::NO_ANSWER_NEXT
        ),
        "{said}"
    );
    assert!(
        took >= each * tries * 2,
        "it returned after {took:?}: {said}"
    );
}
