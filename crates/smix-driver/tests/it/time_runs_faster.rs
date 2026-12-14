//! tokio's paused clock run faster than real time, for a test that sits out
//! one of the driver's bounds against a stand-in runner over HTTP.
//!
//! A paused clock left to itself does not do here: while a request is on
//! its way to a runner on threads of its own the runtime has nothing to do,
//! so tokio moves the clock straight to the client's request timeout and
//! the request fails before the answer arrives. Here tokio never moves the
//! clock by itself, because a blocking task is always running and tokio
//! does not move a paused clock while one runs; the clock moves `SPEED`
//! times as fast as real time, a step after each real tick. The driver's
//! waits pass at that speed, and a request still has its timeout divided
//! by `SPEED` of real time to be answered in.

use smix_driver::TargetLook;
use std::time::Duration;

const SPEED: u32 = 10;
const TICK: Duration = Duration::from_millis(1);

/// Runs the paused clock until the test's runtime ends. The test must start
/// with the clock paused.
pub(crate) fn time_runs_faster() {
    tokio::spawn(async {
        loop {
            // this task spawns the next tick before it waits, so a blocking
            // task is running whenever the runtime could fall idle
            tokio::task::spawn_blocking(|| std::thread::sleep(TICK))
                .await
                .expect("a tick");
            tokio::time::advance(TICK * SPEED).await;
        }
    });
}

/// Asserts that a look begun at `began` lasted at least the tap table's
/// bound for a target read from the tree.
#[track_caller]
pub(crate) fn looked_the_tap_bound(began: tokio::time::Instant) {
    let bound = TargetLook::Tree.default_bound();
    assert!(
        began.elapsed() >= bound,
        "gave up after {:?}, before the tap table's {bound:?}",
        began.elapsed()
    );
}
