use super::*;
use smix_capsule::capsule_runner;
use smix_capsule::left::Left;
use smix_capsule::simulator_boot::BootClaim;

/// End-to-end `capsule up`: guard + boot + capture start + stream URL +
/// runner up (record mode) + the machine's record of it. Each step fails
/// fast to stderr and skips the rest; the record is written only on full
/// success, so a partial failure leaves no residue.
///
/// This is an async fn because embedding a `Builder::new_current_thread()
/// .block_on(...)` inside the `#[tokio::main]` runtime is a nested-runtime
/// error under tokio 1.x. The surface is async and `main` awaits it
/// directly rather than spinning up a new runtime in the cement layer.
pub(crate) async fn up(opts: UpOptions<'_>) -> Result<(), CapsuleUpError> {
    let records = Records::machine().map_err(CapsuleUpError::Record)?;
    // that smix reads its store, and with nothing there the file from before it
    let older = match store_record(opts.root, opts.udid).map_err(CapsuleUpError::Record)? {
        None => old_record(opts.root, opts.udid).map_err(CapsuleUpError::Record)?,
        in_the_store => in_the_store,
    };
    if let Some(older) = older {
        return Err(CapsuleUpError::RecordedByAnOlderSmix {
            udid: opts.udid.to_string(),
            older,
        });
    }
    let leases = smix_capsule::runner::machine_leases().map_err(CapsuleUpError::RunnerUnread)?;
    no_other_runner(&leases, &records, opts.udid)?;
    let mut booted_here = false;
    // a boot an earlier `up` made is the capsule's for as long as it is on
    let mut booted = records.read(opts.udid).map_or_else(
        |why| {
            eprintln!(
                "warning: an earlier capsule's record does not read, so what that one left on is \
                 not known: a simulator it turned on, a capture. This capsule's record will take \
                 its place: {why}"
            );
            None
        },
        |before| before.and_then(|c| c.booted),
    );
    let simctl = smix_simctl::SimctlClient::new();
    let devices = simctl
        .list_devices()
        .await
        .map_err(CapsuleUpError::SimulatorsUnread)?;
    let name = devices
        .iter()
        .find(|d| d.udid.eq_ignore_ascii_case(opts.udid))
        .map_or("", |d| d.name.as_str());
    let name_is_unique = !name.is_empty() && devices.iter().filter(|d| d.name == name).count() == 1;
    let hub = crate::device_hub::probe(opts.udid, name, name_is_unique);
    let reason = on_screen_reason(simulator_app_running(), &hub);
    let on_screen = reason.is_some();
    let (mode, warning) = decide_mode(reason.as_deref(), opts.soft, opts.require_hard)
        .map_err(|e| CapsuleUpError::Guard(e.hint))?;
    if let Some(w) = warning {
        eprintln!("capsule up: {w}");
    }

    let request = smix_capsule::bring_up::RunnerRequest::Apple {
        target: smix_capsule::runner::RunnerTarget::Simulator,
        bundle: opts.bundle,
        project: None,
        options: smix_capsule::runner::UpOptions {
            record_enabled: true,
            attach_without_relaunch: opts.no_launch,
            ..Default::default()
        },
    };
    let mut rollback_token = None;
    let mut capture = None;
    let mut capture_started = false;
    let mut another_s = None;
    let runner = smix_capsule::bring_up::bring_up(
        crate::host::host(),
        opts.root,
        opts.udid,
        opts.runner_port,
        request,
        |claim| {
            booted_here = claim == BootClaim::ClaimAsOurs;
            if booted_here {
                booted = the_boot_of(opts.udid);
            }
            // a boot takes long enough for somebody else's to come up
            if let Err(error) = no_other_runner(&leases, &records, opts.udid) {
                let said = error.to_string();
                another_s = Some(error);
                return std::future::ready(Err(said));
            }
            std::future::ready(match start_capture(&opts, mode) {
                Ok(token) => {
                    capture_started = !opts.no_capture;
                    rollback_token = token;
                    Ok(())
                }
                Err(error) => {
                    let said = error.to_string();
                    capture = Some(error);
                    Err(said)
                }
            })
        },
    )
    .await;
    let brought = match (runner, another_s) {
        (_, Some(other)) => Err(Stopped::Overtaken(other)),
        (Err(error), None) => Err(Stopped::BringUp(error)),
        (Ok(Some(started)), None) => Ok(Some(started)),
        // one that answered already was left as it was: this capsule's, or
        // somebody else's
        (Ok(None), None) => no_other_runner(&leases, &records, opts.udid)
            .map(|goes_on| {
                let goes_on = goes_on?;
                if !booted_here {
                    // also of another `up` that finished since the first look
                    booted = goes_on.booted;
                }
                goes_on.runner
            })
            .map_err(Stopped::Overtaken),
    };
    let runner = brought.map_err(|stopped| {
        // a capture that started and gave no token is still running
        let unstopped = capture_started && rollback_token.is_none();
        let rollback = rollback_token.and_then(|token| {
            let url = format!("{}/api/capture/rollback", opts.capture_endpoint);
            let body = serde_json::json!({ "udid": opts.udid, "token": token });
            post_json(&url, &body.to_string()).err()
        });
        let udid = opts.udid.to_string();
        let error = match stopped {
            Stopped::Overtaken(refused) => {
                let error = CapsuleUpError::Overtaken {
                    error: Box::new(refused),
                    udid: udid.clone(),
                    rollback,
                };
                if booted_here {
                    CapsuleUpError::left(error, Left::SimulatorBooted { udid: udid.clone() })
                } else {
                    error
                }
            }
            Stopped::BringUp(error) => CapsuleUpError::Runner {
                error: Box::new(error),
                capture,
                udid: udid.clone(),
                rollback,
            },
        };
        if unstopped {
            CapsuleUpError::left(error, Left::CaptureNotRolledBack { udid })
        } else {
            error
        }
    })?;

    // 6. Record the capsule. The process this command started is its runner,
    // whichever the ledger names by now.
    let state = CapsuleState {
        mode,
        udid: opts.udid.to_string(),
        started_at: chrono::Utc::now().to_rfc3339(),
        runner_port: opts.runner_port,
        runner,
        booted,
        capture_endpoint: opts.capture_endpoint.to_string(),
        window_was_on_screen: on_screen,
        no_capture: opts.no_capture,
    };
    records.write(opts.udid, &state).map_err(|unwritten| {
        CapsuleUpError::left(
            CapsuleUpError::Record(unwritten),
            Left::CapsuleUnrecorded {
                udid: opts.udid.to_string(),
                port: opts.runner_port,
                capture: !opts.no_capture,
            },
        )
    })?;
    Ok(())
}

/// What stopped an `up` once the simulator was on.
enum Stopped {
    BringUp(smix_capsule::bring_up::BringUpError),
    /// A runner of somebody else's is there by now.
    Overtaken(CapsuleUpError),
}

/// The process of the simulator that was just booted, by which `down` knows
/// this boot from a later one.
fn the_boot_of(udid: &str) -> Option<smix_lease::ProcIdentity> {
    let there = crate::footprint::simulator_process(udid);
    if there.is_none() {
        eprintln!(
            "warning: the process of {udid} was not found, so `smix capsule down` will leave the \
             simulator on"
        );
    }
    there
}

/// The capsule recorded on `udid` whose runner runs there, which goes on
/// being the one that is up; `None` when no runner runs.
///
/// # Errors
///
/// A runner runs that no capsule of this smix has, or none of it was read.
fn no_other_runner(
    leases: &smix_lease::store::LeaseDir,
    records: &Records,
    udid: &str,
) -> Result<Option<CapsuleState>, CapsuleUpError> {
    let live = capsule_runner::live_runner(leases, udid).map_err(CapsuleUpError::RunnerUnread)?;
    let Some(live) = live else {
        return Ok(None);
    };
    let recorded = records.read(udid).map_err(CapsuleUpError::Record)?;
    recorded
        .filter(|c| capsule_runner::is_the_capsule_s(c.runner.as_ref(), &live))
        .map(Some)
        .ok_or_else(|| CapsuleUpError::RunnerNotACapsuleS {
            udid: udid.to_string(),
            runner: live.to_string(),
        })
}

fn start_capture(opts: &UpOptions<'_>, mode: CapsuleMode) -> Result<Option<String>, CaptureStart> {
    // 3. Capture start. Skipped when --no-capture (releases the
    // simctl io recordVideo lock for in-scenario recording segments).
    let mut rollback_token = None;
    if !opts.no_capture {
        let capture_start_url = format!("{}/api/capture/start", opts.capture_endpoint);
        let body = format!("{{\"udid\":\"{}\"}}", opts.udid);
        let response = post_json(&capture_start_url, &body).map_err(|error| CaptureStart {
            error,
            endpoint: opts.capture_endpoint.to_string(),
        })?;
        // Older capture servers have no conditional rollback.
        match serde_json::from_str::<serde_json::Value>(&response) {
            Ok(reply) => rollback_token = reply["rollbackToken"].as_str().map(str::to_owned),
            Err(error) => eprintln!(
                "capsule up: capture accepted but its rollback token could not be read: {error}"
            ),
        }
    }

    // 4. Print where the live stream is (or the skip-capture banner).
    // smix-server serves the HLS playlist under /streams; `/live` is a page
    // of the dashboard, not a path this server has.
    if opts.no_capture {
        println!(
            "capsule up: mode={mode:?} device={} no-capture (simctl io recordVideo lock free for in-scenario use)",
            opts.udid
        );
    } else {
        println!(
            "capsule up: mode={mode:?} device={} stream={}/streams/{}/index.m3u8",
            opts.udid, opts.capture_endpoint, opts.udid
        );
    }

    Ok(rollback_token)
}

/// Why `capsule up` did not leave a capsule up.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CapsuleUpError {
    /// A window is on screen and a hard capsule was required; the hint.
    #[error("{0}")]
    Guard(String),
    /// simctl gave no list to find the simulator in, so whether a window
    /// shows it was not asked.
    #[error("the simulators of this machine were not read, so nothing was started: {0}")]
    SimulatorsUnread(smix_simctl::DeviceControlError),
    /// The checkout's store holds a capsule an older smix recorded. That
    /// smix's `capsule down` goes by it, whatever is on the device by then.
    #[error(
        "an older smix recorded a capsule for {udid} in this checkout (runner port {}, in {}). \
         While that record is there, that smix's `capsule down` run from this directory would \
         take down whatever is on the device, a capsule of this smix included. Take it down \
         with that smix (`smix capsule down --device {udid}` from this directory), or have a \
         person remove the record; then bring the capsule up again.",
        .older.runner_port, .older.path.display()
    )]
    RecordedByAnOlderSmix {
        /// The simulator.
        udid: String,
        /// What it recorded, and where.
        older: OldRecord,
    },
    /// Which runner runs on the simulator was not read.
    #[error("{0}; no capsule was brought up")]
    RunnerUnread(String),
    /// A runner runs on the simulator that no capsule of this smix has: its
    /// `capsule down` would take away what somebody else brought up.
    #[error(
        "a runner is running on {udid} that no capsule of this smix has: {runner}. A capsule \
         would end it on its way down, so none was brought up. It is for whoever owns it to \
         take it down: with the smix that brought it up, by `smix capsule down --device {udid}` \
         for a capsule and `smix runner down --device {udid}` for a runner. Then bring the \
         capsule up again."
    )]
    RunnerNotACapsuleS {
        /// The simulator.
        udid: String,
        /// Which it is and whose, as far as the ledger knows.
        runner: String,
    },
    /// The runner was not brought up, and the capture it started was
    /// rolled back or could not be.
    #[error("{error}{}", rolled_back(.udid, .rollback.as_ref()))]
    Runner {
        /// Why the bring-up stopped.
        error: Box<smix_capsule::bring_up::BringUpError>,
        /// The capture start that stopped it, when it was that.
        capture: Option<CaptureStart>,
        /// The simulator.
        udid: String,
        /// Why the capture could not be rolled back, when it could not.
        rollback: Option<CaptureError>,
    },
    /// A runner of somebody else's came up while this one was coming up; the
    /// capture it started was rolled back or could not be.
    #[error("{error}{}", rolled_back(.udid, .rollback.as_ref()))]
    Overtaken {
        /// Which runner, or why it was not read.
        error: Box<CapsuleUpError>,
        /// The simulator.
        udid: String,
        /// Why the capture could not be rolled back, when it could not.
        rollback: Option<CaptureError>,
    },
    /// The capsule's record was not written.
    #[error(transparent)]
    Record(CapsuleStateError),
    /// A failure after the runner or the capture started, and what it
    /// leaves on the device; judged as `error` is.
    #[error("{error}{left}")]
    Left {
        /// The failure's own words and type.
        error: Box<CapsuleUpError>,
        /// What the command leaves on the device.
        left: Left,
    },
}

impl CapsuleUpError {
    fn left(error: CapsuleUpError, left: Left) -> Self {
        CapsuleUpError::Left {
            error: Box::new(error),
            left,
        }
    }
}

fn rolled_back(udid: &str, rollback: Option<&CaptureError>) -> String {
    rollback
        .map(|cleanup| format!("\ncapture rollback for {udid}: {cleanup}"))
        .unwrap_or_default()
}

/// The capture server did not start a capture.
#[derive(Debug, thiserror::Error)]
#[error("capsule up: capture start failed: {error}\ntried {endpoint} — {CAPTURE_HINT}")]
pub(crate) struct CaptureStart {
    /// What the request said.
    pub(crate) error: CaptureError,
    /// The capture server asked.
    pub(crate) endpoint: String,
}
