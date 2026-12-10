use super::*;

/// What to do when a bring-up ran out of time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterTimeout {
    /// End this attempt and make one more, foregrounding the app instead
    /// of asking the runner to launch it.
    RetryAsAttach {
        /// Why a second attempt is worth making, in a form worth printing.
        because: String,
    },
    /// Stop, and say what was tried.
    GiveUp {
        /// What the bring-up was still waiting for when its time ran out.
        waited: StillWaiting,
        /// The whole refusal, ready to print.
        message: String,
    },
}

/// What a bring-up that ran out of time was still waiting for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StillWaiting {
    /// The runner's server never answered `/health` in the time given,
    /// which includes building the runner with xcodebuild.
    ForTheServer,
    /// The server answered and the app session never bound.
    ForTheSession {
        /// The session's last answer, as the runner gave it.
        gap: String,
    },
}

/// Decide what a timed-out bring-up does next.
///
/// Pure, so the whole table is reachable without a device — including
/// the row that stops the second time, which is the only thing keeping
/// "one more attempt" from being an unbounded loop.
#[allow(
    clippy::too_many_arguments,
    reason = "The timeout verdict uses the observed session gap, log and attachment history for this target"
)]
pub fn decide_after_timeout(
    target: RunnerTarget<'_>,
    bundle: Option<&str>,
    attach_requested: bool,
    attach_already_tried: bool,
    last_session_gap: Option<&str>,
    timeout_secs: u64,
    log_tail: &str,
) -> AfterTimeout {
    let waited = match last_session_gap {
        Some(gap) => format!(
            "the runner's server came up within {timeout_secs}s and its session \
             never did: {gap}\n\
             /health answered the whole time — it says the HTTP server is \
             answering and nothing about the app binding."
        ),
        None => format!("the runner did not become usable within {timeout_secs}s."),
    };
    let still_waiting = match last_session_gap {
        Some(gap) => StillWaiting::ForTheSession {
            gap: gap.to_string(),
        },
        None => StillWaiting::ForTheServer,
    };
    let stop = |extra: &str| AfterTimeout::GiveUp {
        waited: still_waiting.clone(),
        message: format!("{waited}\n{extra}\nSent SIGINT; log tail:\n{log_tail}"),
    };

    if attach_already_tried {
        return stop(
            "Both ways were tried: launching the app from the runner, and \
             foregrounding it first and attaching. Neither finished in time.",
        );
    }
    if attach_requested {
        return stop(
            "This attempt already was the attaching one (--no-launch), so \
             retrying that way would ask the same question twice.",
        );
    }
    let Some(app) = bundle else {
        return stop(
            "Retrying would foreground the app first, and no app was named — \
             pass --app <id> to make that possible.",
        );
    };
    if let RunnerTarget::Physical { .. } = target {
        return stop(
            "On a physical device there is no `xcrun simctl launch` to \
             foreground the app with, so the second attempt smix makes on a \
             simulator does not exist here. Launch the app on the device and \
             run the same command with --no-launch.",
        );
    }
    AfterTimeout::RetryAsAttach {
        because: format!(
            "{waited}\nTrying once more the other way round: foreground \
             {app} first, then attach to it instead of asking the runner to \
             launch it."
        ),
    }
}
