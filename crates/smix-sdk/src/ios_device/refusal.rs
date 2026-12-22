use crate::device_control::{Availability, availability};
use smix_simctl::DeviceControlError;
use smix_simctl::registry::DeviceKind;

/// Say no on a simulator, with the reason and the way out the platform
/// table already holds.
///
/// The sentence is not written here: `ACTION_PLATFORMS` is where every
/// other refusal's wording lives, and a second copy beside the code is
/// the one that goes stale (`code/derive-dont-copy`).
pub(super) fn refused_on_a_simulator(action: &str) -> DeviceControlError {
    match availability(action, DeviceKind::Simulator) {
        Some(Availability::RefusedByName { why, instead, .. }) => {
            DeviceControlError::non_zero_exit(
                action,
                -1,
                format!("{action} is not available on a simulator: {why}\nInstead: {instead}")
                    .as_str(),
            )
        }
        // The table says this works here and this code refuses it. Say
        // that, rather than invent a reason for a disagreement.
        other => DeviceControlError::non_zero_exit(
            action,
            -1,
            format!(
                "{action} was refused on a simulator, but the platform table says {other:?}. \
                 The table and this code disagree; fix one."
            )
            .as_str(),
        ),
    }
}
