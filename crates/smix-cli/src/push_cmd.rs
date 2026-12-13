//! `smix sim push` — a whole push payload handed to an app: APNs on a
//! simulator, FCM on an emulator.

use crate::outcome::Failure;
use smix_error::{Cause, FailureCode};
use smix_sdk::android_fcm::{self, PushRefused};
use smix_simctl::SimctlClient;
use smix_simctl::notifications::Authorization;
use smix_simctl::registry::DeviceKind;
use std::io::Read;
use std::process::ExitCode;

/// What `simctl push` takes, in bytes.
const APNS_LIMIT: usize = 4096;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct PushArgs {
    /// Which simulator or emulator, by UDID, serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// The app it is for.
    #[arg(long)]
    pub app: String,
    /// A JSON file, or `-` for standard input. On iOS an APNs payload
    /// (`aps` and the app's own keys, nested as they are); on Android an
    /// FCM message (`notification`, `data`, `android`), with or without
    /// the outer `message`.
    #[arg(long, value_name = "FILE")]
    pub payload: String,
    /// Deliver another way than the default, and fail when that way cannot
    /// be used. `fcm`: through Firebase Cloud Messaging itself. Left out,
    /// an emulator's app is handed the message as the broadcast Play
    /// services would send, and a simulator's through `simctl push`.
    #[arg(long, value_enum)]
    pub via: Option<Via>,
}

/// A way to deliver a push that is used only when named.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// Firebase Cloud Messaging's own delivery.
    Fcm,
}

/// Why the way named by `--via` cannot be used.
fn via_refused(via: Via) -> Refused {
    match via {
        Via::Fcm => Refused::Via(format!("--via fcm: {}", android_fcm::NO_FCM_DELIVERY)),
    }
}

/// The payload to deliver the default way. `via` is judged before anything
/// is read: a refusal does not first wait on standard input.
fn payload_for(
    via: Option<Via>,
    read: impl FnOnce() -> Result<String, Refused>,
) -> Result<String, Refused> {
    match via {
        // never the default way in its place
        Some(via) => Err(via_refused(via)),
        None => read(),
    }
}

/// Why nothing was pushed.
#[derive(Debug)]
enum Refused {
    /// The payload could not be read from where `--payload` said.
    Unread(String),
    /// A way named by `--via` that smix cannot deliver by.
    Via(String),
    Push(PushRefused),
}

impl From<PushRefused> for Refused {
    fn from(why: PushRefused) -> Self {
        Refused::Push(why)
    }
}

/// A refusal as the failure the command ends in: whose it is, its code,
/// and its sentence. Every one exits 1.
fn failure(why: &Refused) -> Failure {
    let (party, code, said) = match why {
        Refused::Unread(said) => (
            Some(Cause::Host),
            FailureCode::DriverError,
            format!("payload: {said}"),
        ),
        // the caller's own word, refused before anything was asked
        Refused::Via(said) => (Some(Cause::Flow), FailureCode::DriverError, said.clone()),
        Refused::Push(push) => {
            let (party, code) = pushed(push);
            let said = match push {
                PushRefused::Payload(_) => format!("payload: {push}"),
                PushRefused::NotInstalled(_)
                | PushRefused::NotAllowed(_)
                | PushRefused::NoReceiver(_)
                | PushRefused::Stopped(_)
                | PushRefused::NoRoot(_)
                | PushRefused::Adb { .. }
                | PushRefused::Simctl(_) => push.to_string(),
            };
            (party, code, said)
        }
    };
    let said = format!("push: {said}");
    match party {
        Some(cause) => Failure::said(cause, code, said),
        None => Failure::unjudged(
            "a typed reason from adb or simctl for the command that exited non-zero",
            code,
            said,
        ),
    }
}

/// Whose failure a refused push is, with its code: nothing when the tool
/// that failed gave words only.
fn pushed(push: &PushRefused) -> (Option<Cause>, FailureCode) {
    let code = FailureCode::DriverError;
    match push {
        PushRefused::Payload(_) => (Some(Cause::Flow), code),
        PushRefused::NotInstalled(_) => (Some(Cause::App), FailureCode::AppNotRunning),
        // the app declares no receiver for the message
        PushRefused::NoReceiver(_) => (Some(Cause::App), code),
        // the device holds the app back, or gives no root shell
        PushRefused::NotAllowed(_) | PushRefused::Stopped(_) | PushRefused::NoRoot(_) => {
            (Some(Cause::Device), code)
        }
        PushRefused::Adb { error, .. } => (crate::error::adb_whose(error), code),
        PushRefused::Simctl(error) => {
            (crate::error::party(crate::error::simctl_cause(error)), code)
        }
    }
}

fn read(from: &str) -> Result<String, Refused> {
    let read = if from == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map(|_| s)
    } else {
        std::fs::read_to_string(from)
    };
    read.map_err(|e| Refused::Unread(format!("cannot read {from}: {e}")))
}

/// The payload as `simctl push` takes it: the key that names the app is
/// dropped, since `--app` says which.
fn apns(payload: &str, bundle: &str) -> Result<String, String> {
    let root: serde_json::Value =
        serde_json::from_str(payload).map_err(|e| format!("not JSON: {e}"))?;
    let serde_json::Value::Object(mut root) = root else {
        return Err("not a JSON object".into());
    };
    if let Some(named) = root.remove("Simulator Target Bundle")
        && named != bundle
    {
        return Err(format!(
            "its `Simulator Target Bundle` is {named}, and --app is {bundle}"
        ));
    }
    match root.get("aps") {
        Some(serde_json::Value::Object(_)) => {}
        Some(_) => return Err("`aps` is not an object".into()),
        None => {
            return Err("no `aps` object, which is what makes it an APNs payload".into());
        }
    }
    let text = serde_json::Value::Object(root).to_string();
    if text.len() > APNS_LIMIT {
        return Err(format!(
            "it is {} bytes, and APNs takes {APNS_LIMIT}",
            text.len()
        ));
    }
    Ok(text)
}

async fn to_simulator(
    simctl: &SimctlClient,
    udid: &str,
    bundle: &str,
    payload: &str,
) -> Result<Vec<String>, PushRefused> {
    let payload = apns(payload, bundle).map_err(PushRefused::Payload)?;
    let device = PushRefused::Simctl;
    if !simctl
        .app_is_installed(udid, bundle)
        .await
        .map_err(device)?
    {
        return Err(PushRefused::NotInstalled(format!(
            "{bundle} is not installed on {udid}"
        )));
    }
    match simctl.push_payload(udid, bundle, &payload).await {
        Ok(()) => Ok(Vec::new()),
        // simctl's words for a push to an app that may not post one
        Err(e) if e.to_string().contains("Source is not authorized") => {
            let read = simctl.notification_authorization(udid, bundle).await.ok();
            Err(PushRefused::NotAllowed(not_allowed(udid, bundle, read)))
        }
        Err(e) => Err(device(e)),
    }
}

/// Why the simulator dropped a push for `bundle`, from its authorization
/// as read afterwards (`None` when it could not be read).
fn not_allowed(udid: &str, bundle: &str, read: Option<Authorization>) -> String {
    let is = match read {
        Some(Authorization::Denied) => "its user refused",
        Some(Authorization::NotDetermined) => "it has not asked, or its answer was reset",
        Some(Authorization::Allowed) | None => "simctl says it is not authorized",
    };
    format!(
        "{bundle} may not show notifications on {udid} ({is}), so the simulator drops the \
         push; `smix sim permission --device {udid} --app {bundle} notifications allow` allows it"
    )
}

/// The result of a payload the device took: nothing reads its delivery.
fn accepted(device: Option<crate::outcome::Device>) -> crate::outcome::Outcome {
    crate::outcome::changes::SIM_PUSH.done(device)
}

pub async fn run(simctl: &SimctlClient, args: PushArgs) -> Result<ExitCode, crate::CliError> {
    let ios = crate::device_kind_of(&args.device) == DeviceKind::Simulator;
    let bundle = args.app.as_str();
    let device = if ios {
        crate::resolve_device(&args.device)?
    } else {
        crate::resolve_android_serial(&args.device)?
    };
    let sent = match payload_for(args.via, || read(&args.payload)) {
        Err(e) => Err(e),
        Ok(payload) if ios => to_simulator(simctl, &device, bundle, &payload)
            .await
            .map_err(Refused::Push),
        Ok(payload) => {
            // the SDK drops a message whose id it has seen
            let id = format!(
                "smix:{}-{}",
                std::process::id(),
                chrono::Utc::now().timestamp_micros()
            );
            android_fcm::push(&smix_adb::AdbClient::new(), &device, bundle, &payload, &id)
                .await
                .map_err(Refused::Push)
        }
    };
    match sent {
        Ok(notes) => {
            println!("push: {device} {bundle}");
            accepted(crate::sim_read_back::device(&args.device, &device)).print();
            for n in notes {
                eprintln!("note: {n}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(why) => {
            let failure = failure(&why);
            Err(crate::CliError::Failed {
                said: failure.message().to_string(),
                failure: Box::new(failure),
            })
        }
    }
}

#[cfg(test)]
mod tests;
