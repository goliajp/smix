//! The capsule family: bring a recording session up and down on a device.

use crate::CapsuleAction;
use crate::CliError;
use crate::act;
use crate::capsule;
use crate::cmd::host_read_back as read_back;
use crate::cmd::runner::by_kind;
use crate::cmd::smix_workspace_root;
use crate::outcome::changes;
use smix_error::Cause;
use std::process::ExitCode;

mod whose;

pub(crate) async fn capsule(action: CapsuleAction) -> Result<ExitCode, CliError> {
    let root = smix_workspace_root();
    let port = match &action {
        CapsuleAction::Up { runner_port: p, .. } | CapsuleAction::Down { runner_port: p, .. } => {
            act::runner_port(*p)?
        }
    };
    let capture_endpoint = std::env::var("SMIX_CAPTURE_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
    match action {
        CapsuleAction::Up {
            device,
            app: bundle,
            soft,
            require_hard,
            no_capture,
            no_launch,
            ..
        } => {
            let udid = by_kind::resolved("capsule_up", &device)?;
            capsule::up(capsule::UpOptions {
                root: &root?,
                udid: &udid,
                runner_port: port,
                capture_endpoint: &capture_endpoint,
                bundle: Some(&bundle),
                soft,
                require_hard,
                no_capture,
                no_launch,
            })
            .await
            .map_err(whose::not_up)?;
            let (after, verified) = read_back::capsule(
                true,
                Ok(Some(port)),
                read_back::capsule_port(&udid),
                smix_capsule::runner::read_health,
            );
            changes::CAPSULE_UP
                .done(read_back::device(&udid), verified)
                .after_read(after.as_ref())
                .print();
        }
        CapsuleAction::Down {
            device,
            runner_port: given,
            runner_port_from_env,
        } => {
            let udid = by_kind::resolved("capsule_down", &device)?;
            // the capsule is found from any directory; one with no workspace
            // holds no older record either
            let root = root.ok();
            let old = root.as_deref().map(|root| capsule::old_record(root, &udid));
            let old = old.transpose().map_err(|e| whose::record(&e))?.flatten();
            // the record names the runner's port, and `down` deletes it
            let was = read_back::capsule_port(&udid);
            // looked for only when this smix has none of its own to take down
            let in_checkout = match &was {
                Ok(None) => root
                    .as_deref()
                    .map(|root| capsule::store_record(root, &udid))
                    .transpose()
                    .map_err(|e| whose::record(&e))?
                    .flatten(),
                Ok(Some(_)) | Err(_) => None,
            };
            // the port the record names is the one worked on; one given that
            // differs is refused when typed and said when the environment's
            let recorded = match &was {
                Ok(Some(port)) => Some(*port),
                Ok(None) | Err(_) => old.as_ref().map(|old| old.runner_port),
            };
            let other = given
                .zip(recorded)
                .filter(|(given, recorded)| given != recorded);
            if let Some((given, recorded)) = other.filter(|_| !runner_port_from_env) {
                crate::outcome::failure::say(
                    smix_error::Cause::Flow,
                    &format!(
                        "error: --runner-port {given} is not the port {device}'s capsule is \
                         recorded on, which is {recorded}; nothing was stopped. A capsule's \
                         record names its runner: drop --runner-port to take the capsule \
                         down, or stop the runner on {given} with `smix runner down \
                         --runner-port {given}`."
                    ),
                );
                return Ok(ExitCode::from(2));
            }
            if let (Some(given), None, Ok(None), false) =
                (given, recorded, &was, runner_port_from_env)
            {
                eprintln!(
                    "note: --runner-port {given} was not used: no capsule is recorded for \
                     {udid} by this smix, or in a file an earlier one wrote, so there is no \
                     record to compare the port against and nothing on port {given} was asked \
                     or stopped. Stop a runner by its port with `smix runner down \
                     --runner-port {given}`"
                );
            }
            let from_environment = other.map(|(given, recorded)| {
                eprintln!(
                    "note: SMIX_RUNNER_PORT is {given} and {device}'s capsule is recorded \
                     on port {recorded}; the recorded port is the one worked on"
                );
                crate::outcome::fields!({ "environmentRunnerPort": given })
            });
            capsule::down(&udid).await.map_err(whose::not_down)?;
            let unrecorded = matches!(was, Ok(None));
            let recorded_here = matches!(was, Ok(Some(_)));
            // with no record, the port an old file names is still asked
            let asked = was.map(|port| port.or(old.as_ref().map(|old| old.runner_port)));
            let (after, verified) =
                read_back::capsule(false, asked, read_back::capsule_port(&udid), |port| {
                    if recorded_here {
                        read_back::health_after_capsule_down(&udid, port)
                    } else {
                        smix_capsule::runner::read_health(port)
                    }
                });
            let result = changes::CAPSULE_DOWN
                .done(read_back::device(&udid), verified)
                .after_read(after.as_ref());
            let result = match &from_environment {
                Some(said) => result.with(said),
                None => result,
            };
            // a runner no record of this smix names, on the port the old file names
            let left_running = old.as_ref().filter(|_| {
                unrecorded
                    && after.as_ref().and_then(|a| a.get("answers"))
                        == Some(&serde_json::Value::Bool(true))
            });
            if let Some(old) = left_running {
                let port = old.runner_port;
                // no capsule of this smix is on it; the ledger may still record a runner there
                let why = match recorded_on(port) {
                    Some(device) => format!(
                        "port {port} still answers /health and smix did not stop what answers \
                         there: this machine records a runner for {device} on that port, and \
                         it is not a capsule's. {} names the port and is a capsule record an \
                         earlier smix wrote; nothing is stopped on that file's word. Stop the \
                         runner with `smix runner down --device {device}`",
                        old.path.display()
                    ),
                    None => format!(
                        "port {port} still answers /health and smix did not stop what answers \
                         there: the only record of it is {}, a capsule record an earlier smix \
                         wrote, and nothing is stopped on that file's word. Stop it by its \
                         port with `smix runner down --runner-port {port} \
                         --include-unrecorded`; this version neither writes nor deletes the \
                         file",
                        old.path.display()
                    ),
                };
                eprintln!("capsule down: {why}");
                result
                    .failed(Cause::Host, why)
                    .noted()
                    .with(&crate::outcome::fields!({ "oldRecord": old.path.display().to_string() }))
                    .print();
                return Ok(ExitCode::from(1));
            }
            if let Some(older) = &in_checkout {
                println!(
                    "capsule down: no capsule of this smix is up on {udid}. An older smix \
                     recorded one in this checkout (runner port {}, in {}); it is named here and \
                     not acted on. Take it down with that smix, or `smix runner down --device \
                     {udid}`.",
                    older.runner_port,
                    older.path.display()
                );
            }
            let quiet = after.as_ref().and_then(|a| a.get("answers"))
                != Some(&serde_json::Value::Null)
                || !unrecorded;
            match old {
                Some(old) => {
                    let rest = if quiet {
                        "delete the file when you no longer need it.".to_owned()
                    } else {
                        format!(
                            "port {}, which it names, took a connection and did not answer \
                             /health, so something may still listen there.",
                            old.runner_port
                        )
                    };
                    println!(
                        "capsule down: {} is a capsule record an earlier smix wrote; this \
                         version neither writes nor deletes it, and does not take it for a \
                         capsule that is up. Nothing was stopped on its word; {rest}",
                        old.path.display()
                    );
                    result
                        .with(&crate::outcome::fields!({ "oldRecord": old.path.display().to_string() }))
                        .print();
                }
                None => match in_checkout {
                    Some(older) => result
                        .with(&crate::outcome::fields!({ "oldRecord": older.path.display().to_string() }))
                        .print(),
                    None => result.print(),
                },
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The device whose recorded runner this machine's ledger puts on `port`.
fn recorded_on(port: u16) -> Option<String> {
    let host = crate::host::host();
    // a ledger that cannot be listed names no runner: the port's own sentence is said
    let Ok(ids) = host.leases()?.device_ids() else {
        return None;
    };
    ids.into_iter()
        .find(|id| matches!(host.recorded_runner_port(id), Ok(Some(p)) if p == port))
}
