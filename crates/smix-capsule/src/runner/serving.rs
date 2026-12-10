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
        /// The whole refusal, ready to print.
        message: String,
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
    let stop = |extra: &str| AfterTimeout::GiveUp {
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

/// The verdict on "something is already on this port".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlreadyServing {
    /// Ours, and working. Say so and stop.
    ReportUp {
        /// The recorded host pid, so the caller can name it without
        /// reading the record a second time.
        pid: u32,
    },
    /// Ours, not working, and the caller asked for it to be fixed.
    Recover {
        /// Why recovery is happening, in the runner's own words.
        because: String,
        /// The record the decision was made about, so the recovery acts
        /// on that runner rather than reading the ledger a second time.
        runner: Box<RunnerState>,
    },
    /// Say no, out loud, and name what resolves it.
    Refuse {
        /// Whose server answers on the port.
        by: ServedBy,
        /// The whole refusal, ready to print.
        message: String,
    },
}

/// Whose server answers on a port a bring-up was asked to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServedBy {
    /// A runner the ledger records for another device or app.
    Another,
    /// A server the ledger records no runner for.
    Unrecorded,
    /// This very runner, whose session is not usable, and no `--force`.
    ThisUnusable,
}

/// Decide what to do about a port that is already answering `/health`.
///
/// Pure on purpose: every row of it is reachable from a test without a
/// device, and the caller is left with one branch instead of five.
pub fn decide_already_serving(
    record: Option<&RunnerState>,
    port: u16,
    udid: &str,
    bundle: Option<&str>,
    probe: &SessionProbe,
    force: bool,
    unrecorded_evidence: Option<&str>,
) -> AlreadyServing {
    let ours = match record {
        Some(st) if st.udid == udid && st.bundle.as_deref() == bundle => st,
        // Somebody else's, or nobody's. `--force` is not consulted in
        // either branch and that is the whole of its safety: it changes
        // what happens to *our own* wedged runner, and nothing about
        // whose runner this is.
        Some(st) => {
            return AlreadyServing::Refuse {
                by: ServedBy::Another,
                message: format!(
                    "port {port} already serves a runner recorded for udid={} \
                     bundle={:?} — run `smix runner down` first",
                    st.udid, st.bundle
                ),
            };
        }
        None => {
            // The checkout used to keep its own runner record. It is not
            // read any more — the device ledger is the one book — but
            // when a refusal has nothing else to go on, what it says is
            // the best clue a reader has.
            let cited = unrecorded_evidence
                .map(|e| {
                    format!(
                        "\nThe checkout still holds an old runner record, which is no \
                         longer read (the device ledger is): {e}"
                    )
                })
                .unwrap_or_default();
            return AlreadyServing::Refuse {
                by: ServedBy::Unrecorded,
                message: format!(
                    "port {port} already serves /health but the device ledger has \
                     no runner on that port — not killing blindly.{cited}\n\
                     See whose it is:\n  pgrep -fl xcodebuild\n\
                     If it should go:\n  smix runner down --runner-port {port} --include-unrecorded\n\
                     If it should stay, bring this one up elsewhere:\n  \
                     SMIX_RUNNER_PORT=<other> smix runner up …"
                ),
            };
        }
    };

    let (what, told) = match probe {
        SessionProbe::Usable => {
            return AlreadyServing::ReportUp { pid: ours.pid };
        }
        SessionProbe::Gone { reason, hint } => (
            format!("its session is not usable: {reason}"),
            format!("\nthe runner said:\n  {hint}\n"),
        ),
        SessionProbe::Silent { detail } => (
            format!("its session did not answer at all: {detail}"),
            String::new(),
        ),
    };

    if force {
        return AlreadyServing::Recover {
            because: what,
            runner: Box::new(ours.clone()),
        };
    }
    AlreadyServing::Refuse {
        by: ServedBy::ThisUnusable,
        message: format!(
            "port {port} answers /health, but {what}.\n{told}\n\
             /health says the runner's HTTP server is answering. It cannot say \
             more than that: it never touches the app binding, so a session \
             that died under it — a reinstall, a terminated app — leaves \
             /health saying 200 and every real call failing.\n\n\
             Recover it in place (seconds, without restarting xcodebuild):\n  \
             smix runner cycle\n\
             or have this command do it for you:\n  \
             smix runner up --device {udid} --app {} --force",
            bundle.unwrap_or("<id>")
        ),
    }
}

/// Probe a live runner for the in-process soft-cycle and report the
/// outcome. `POST /soft-cycle` asks the surviving XCUITest host to bounce
/// its FlyingFox server (via the in-process restart signal) and rebind
/// the app; a `GET /health` afterwards confirms the server came back on
/// the same port. The whole path costs one app relaunch (~seconds)
/// instead of the ~36 s SIGINT-teardown + xcodebuild respawn a hard cycle
/// pays.
///
/// Only a reachable runner can be soft-cycled: if `/health` does not
/// answer up front the host is dead or wedged and the caller must hard
/// cycle. An older runner that never learned the route answers 404 →
/// [`SoftCycleProbe::Unsupported`], also a hard fallback.
pub(crate) fn try_soft_cycle(port: u16) -> smix_runner_client::SoftCycleProbe {
    use smix_runner_client::SoftCycleProbe;
    // health-not-a-decider: whether there is a live host to ask for a
    // bounce at all. Whether the bounce worked is judged afterwards, by
    // the caller, from a fresh answer.
    if !health_ok(port) {
        return SoftCycleProbe::Unreachable;
    }
    let start = std::time::Instant::now();
    match post_soft_cycle(port) {
        Ok((200, _body)) => {
            // The bounce briefly drops the listening socket; confirm the
            // reborn server answers before declaring recovery.
            if wait_health_back(port, std::time::Duration::from_secs(15)) {
                SoftCycleProbe::Recovered {
                    wall_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
                }
            } else {
                SoftCycleProbe::Failed(
                    "/soft-cycle answered 200 but /health did not return after the bounce"
                        .to_string(),
                )
            }
        }
        Ok((404, _)) | Ok((400, _)) => SoftCycleProbe::Unsupported,
        Ok((status, _)) => SoftCycleProbe::Failed(format!("/soft-cycle returned status {status}")),
        Err(()) => {
            // The response was cut mid-flight. If the server nonetheless
            // came back, the bounce did happen — treat it as recovered;
            // otherwise it genuinely failed.
            if wait_health_back(port, std::time::Duration::from_secs(15)) {
                SoftCycleProbe::Recovered {
                    wall_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
                }
            } else {
                SoftCycleProbe::Failed(
                    "/soft-cycle connection dropped and /health did not return".to_string(),
                )
            }
        }
    }
}

/// `POST /soft-cycle` over raw loopback TCP. Returns `(status, body)`.
/// The handler relaunches the app before it answers, so the read waits as
/// long as the route table says that takes.
fn post_soft_cycle(port: u16) -> Result<(u16, Vec<u8>), ()> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let wait = smix_runner_client::route_limits::route_wait("/soft-cycle", false)
        .expect("/soft-cycle is a fixed-wait route");
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2))
        .map_err(|_| ())?;
    s.set_read_timeout(Some(wait)).map_err(|_| ())?;
    s.write_all(b"POST /soft-cycle HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .map_err(|_| ())?;
    let mut buf = Vec::with_capacity(512);
    s.read_to_end(&mut buf).map_err(|_| ())?;
    if buf.is_empty() {
        return Err(());
    }
    let status = parse_http_status(&buf).ok_or(())?;
    Ok((status, buf))
}
