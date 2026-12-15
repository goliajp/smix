//! Which device a `smix sim` verb names.

use crate::SimAction;

/// The device a `sim` verb was pointed at, if it names one.
///
/// Exhaustive for the same reason as [`crate::sim_guard::sim_verb_supports`]: a new verb
/// has to say whether it takes a device before this compiles.
pub(crate) fn sim_action_device(action: &SimAction) -> Option<&str> {
    match action {
        SimAction::List { .. } | SimAction::Budget(_) => None,
        SimAction::Create(_) => None,
        SimAction::Unregister { .. } => None,
        SimAction::Settings(args) => args.device.as_deref().filter(|_| !args.default),
        SimAction::Register(crate::args::RegisterArgs { device, .. })
        | SimAction::Resolve { device, .. }
        | SimAction::Boot { device, .. }
        | SimAction::Shutdown { device }
        | SimAction::Delete { device }
        | SimAction::Erase { device }
        | SimAction::Repair { device }
        | SimAction::Screenshot { device, .. }
        | SimAction::Posture { device, .. }
        | SimAction::Launch { device, .. }
        | SimAction::Terminate(crate::terminate_cmd::TerminateArgs { device, .. })
        | SimAction::Install { device, .. }
        | SimAction::Uninstall { device, .. }
        | SimAction::ClearData(crate::app_data_cmd::ClearDataArgs { device, .. })
        | SimAction::Reverse { device, .. }
        | SimAction::Wake { device }
        | SimAction::StayAwake { device, .. }
        | SimAction::Permission(crate::permission_cmd::PermissionArgs { device, .. })
        | SimAction::Push(crate::push_cmd::PushArgs { device, .. })
        | SimAction::Lock(crate::lock_cmd::LockArgs { device })
        | SimAction::Frontmost { device, .. }
        | SimAction::Crashes { device, .. }
        | SimAction::Log(crate::sim_log::LogArgs { device, .. })
        | SimAction::Split(crate::sim_split::SplitArgs { device, .. })
        | SimAction::Openurl { device, .. }
        | SimAction::Accessibility(crate::accessibility_cmd::AccessibilityArgs {
            device, ..
        })
        | SimAction::Navigation(crate::navigation_cmd::NavigationArgs { device, .. })
        | SimAction::Orientation(crate::orientation_cmd::OrientationArgs { device, .. })
        | SimAction::AllowDestructive(crate::destructive_consent::AllowArgs { device })
        | SimAction::RevokeDestructive(crate::destructive_consent::RevokeArgs { device })
        | SimAction::KeychainReset { device }
        | SimAction::Locale(crate::locale_cmd::LocaleArgs { device, .. })
        | SimAction::Keyboard(crate::keyboard_cmd::KeyboardArgs { device, .. })
        | SimAction::Exec { device, .. } => Some(device),
        SimAction::Notification(args) => Some(args.device()),
    }
}
