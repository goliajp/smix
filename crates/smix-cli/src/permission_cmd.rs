//! `smix sim permission` — grant, revoke or reset one runtime permission.

mod said;

use crate::outcome::Verified;
use said::{verdict, why_unread};
use smix_sdk::PermissionAction;
use smix_sdk::device_control::{DeviceControl, Permission};
use smix_simctl::notifications::Authorization;
use smix_simctl::registry::DeviceKind;
use smix_simctl::{SimctlClient, SimctlPermission};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct PermissionArgs {
    /// Which device, by UDID, serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// The app the permission belongs to.
    #[arg(long)]
    pub app: String,
    /// Which permission, e.g. `camera`, `location`, `notifications`.
    pub permission: String,
    /// What to do with it: `grant` (or `allow`), `revoke` (or `deny`), or
    /// `reset`, which is as if it had never been asked. None: say what it
    /// is. Either way the device is read afterwards, and the result says
    /// whether a change reads as asked.
    #[arg(value_parser = parse_action)]
    pub action: Option<PermissionAction>,
}

fn parse_action(s: &str) -> Result<PermissionAction, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "grant" | "allow" => Ok(PermissionAction::Grant),
        "revoke" | "deny" => Ok(PermissionAction::Revoke),
        "reset" => Ok(PermissionAction::Reset),
        other => Err(format!(
            "expected `grant` (`allow`), `revoke` (`deny`) or `reset`, got `{other}`"
        )),
    }
}

fn word(action: PermissionAction) -> &'static str {
    match action {
        PermissionAction::Grant => "grant",
        PermissionAction::Revoke => "revoke",
        PermissionAction::Reset => "reset",
    }
}

pub async fn run(simctl: &SimctlClient, args: PermissionArgs) -> Result<(), crate::CliError> {
    let permission = Permission::from_name(&args.permission).map_err(crate::CliError::Other)?;
    let app = args.app.as_str();
    let ios = crate::device_kind_of(&args.device) == DeviceKind::Simulator;
    let id = if ios {
        crate::resolve_device(&args.device)?
    } else {
        crate::resolve_android_serial(&args.device)?
    };
    let Some(action) = args.action else {
        let state = read_back(simctl, ios, &id, app, permission).await?;
        println!(
            "permission: {id} {app} {} {}",
            permission.name(),
            state.unwrap_or_else(|| format!("— ({})", why_unread(ios, permission)))
        );
        return Ok(());
    };
    let not_applied = change(simctl, &args, permission, action).await?;
    let want = match action {
        PermissionAction::Grant => "granted",
        PermissionAction::Revoke => "denied",
        PermissionAction::Reset => "not asked",
    };
    let read = read_back(simctl, ios, &id, app, permission)
        .await
        .map_err(|e| e.to_string());
    let (state, verified) = verdict(
        permission.name(),
        app,
        want,
        || why_unread(ios, permission),
        not_applied,
        read,
    );
    let unreadable = state.is_none();
    match (&state, &verified) {
        (Some(got), Verified::Yes(_)) => println!("  reads back: {got}"),
        (None, Verified::No(why)) => println!("  not read back: {why}"),
        (Some(_), Verified::No(_)) | (None, Verified::Yes(_)) => {}
    }
    let device = crate::outcome::Device {
        id,
        kind: crate::device_kind_of(&args.device),
    };
    let mut result = crate::outcome::changes::SIM_PERMISSION.done(Some(device), verified);
    if let Some(state) = state {
        result = result.after(&crate::outcome::fields!({ "state": state }));
    }
    if unreadable {
        result = result.noted();
    }
    result.print();
    Ok(())
}

/// What the device says of `app` and `permission`: `granted`, `denied`,
/// `limited` or `not asked`; `None` where iOS keeps it out of reach
/// (location, in locationd's encrypted cache).
async fn read_back(
    simctl: &SimctlClient,
    ios: bool,
    id: &str,
    app: &str,
    permission: Permission,
) -> Result<Option<String>, crate::CliError> {
    let err = crate::CliError::Other;
    if ios {
        let Some(p) = permission.to_simctl() else {
            return Ok(None);
        };
        if p == SimctlPermission::Notifications {
            let a = simctl.notification_authorization(id, app).await?;
            return Ok(Some(
                match a {
                    Authorization::Allowed => "granted",
                    Authorization::Denied => "denied",
                    Authorization::NotDetermined => "not asked",
                }
                .into(),
            ));
        }
        return Ok(smix_simctl::tcc::grant(id, app, p)
            .map_err(err)?
            .map(|g| g.word().into()));
    }
    let Some(name) = permission.to_android() else {
        return Ok(None);
    };
    let line = smix_adb::AdbClient::new()
        .runtime_permission(id, app, name)
        .await
        .map_err(|e| err(e.to_string()))?;
    Ok(Some(android_state(line.as_deref()).into()))
}

/// An Android runtime permission's line as a decision: granted, or refused
/// by the user (a flag says the user set it), or never asked.
fn android_state(line: Option<&str>) -> &'static str {
    match line {
        Some(l) if l.contains("granted=true") => "granted",
        Some(l) if l.contains("USER_SET") || l.contains("USER_FIXED") => "denied",
        _ => "not asked",
    }
}

/// Make the change. `Some` is a change that was sent and that the
/// platform's own read afterwards found not made: what it read.
async fn change(
    simctl: &SimctlClient,
    args: &PermissionArgs,
    permission: Permission,
    action: PermissionAction,
) -> Result<Option<String>, crate::CliError> {
    let app = args.app.as_str();
    let failed = |e: smix_simctl::DeviceControlError| crate::CliError::Other(e.to_string());
    let device = if crate::device_kind_of(&args.device) == DeviceKind::Simulator {
        let udid = crate::resolve_device(&args.device)?;
        // the SDK skips such a permission so a cross-platform flow runs
        // on; a command naming one device and one permission says no
        if permission.to_simctl().is_none() {
            return Err(crate::CliError::Other(format!(
                "{} is an Android permission; a simulator has nothing to set for it",
                permission.name()
            )));
        }
        if let Some(why) = said::not_settable_on_a_simulator(permission) {
            return Err(crate::CliError::Other(why));
        }
        if permission.to_simctl() == Some(SimctlPermission::Notifications) {
            notifications(simctl, &udid, app, action).await?;
            return Ok(None);
        }
        smix_sdk::ios_device::IosDeviceControl::new()
            .set_permission(&udid, app, permission, action)
            .await
            .map_err(failed)?;
        (udid, None)
    } else {
        let serial = crate::resolve_android_serial(&args.device)?;
        // as on a simulator: the SDK skips it, a command naming it says no
        if permission.to_android().is_none() {
            return Err(crate::CliError::Other(format!(
                "{} is an iOS permission; an Android device has nothing to set for it",
                permission.name()
            )));
        }
        let set = smix_sdk::android_device::AndroidDeviceControl::new()
            .set_permission(&serial, app, permission, action)
            .await;
        match set {
            Ok(()) => (serial, None),
            // `pm` took the command and the package's line reads otherwise
            Err(smix_simctl::DeviceControlError::NotApplied { detail, .. }) => {
                (serial, Some(detail))
            }
            Err(e) => return Err(failed(e)),
        }
    };
    let (device, not_applied) = device;
    println!(
        "permission: {device} {app} {} {}",
        permission.name(),
        word(action)
    );
    Ok(not_applied)
}

/// A simulator's notification authorization is SpringBoard's record, not
/// a permission `simctl privacy` writes; SpringBoard reads it at start.
async fn notifications(
    simctl: &SimctlClient,
    udid: &str,
    app: &str,
    action: PermissionAction,
) -> Result<(), crate::CliError> {
    let to = match action {
        PermissionAction::Grant => Authorization::Allowed,
        PermissionAction::Revoke => Authorization::Denied,
        PermissionAction::Reset => Authorization::NotDetermined,
    };
    if !simctl.app_is_installed(udid, app).await? {
        return Err(crate::CliError::Other(format!(
            "{app} is not installed on {udid}, and its notification permission goes with it"
        )));
    }
    if simctl.notification_authorization(udid, app).await? == to {
        println!(
            "permission: {udid} {app} notifications {} (already so)",
            word(action)
        );
        return Ok(());
    }
    crate::runner_target::refuse_beside_a_runner(
        udid,
        "setting this restarts SpringBoard, which would end it",
    )?;
    let name = simctl.app_name(udid, app).await?;
    simctl
        .set_notification_authorization(udid, app, &name, to)
        .await?;
    println!(
        "permission: {udid} {app} notifications {} (SpringBoard restarted)",
        word(action)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_vocabularies_are_taken() {
        for (s, a) in [
            ("grant", PermissionAction::Grant),
            ("Allow", PermissionAction::Grant),
            ("revoke", PermissionAction::Revoke),
            ("deny", PermissionAction::Revoke),
            ("reset", PermissionAction::Reset),
        ] {
            assert_eq!(parse_action(s), Ok(a), "{s}");
        }
        assert!(parse_action("maybe").is_err());
    }
}
