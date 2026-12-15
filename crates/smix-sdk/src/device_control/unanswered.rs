use super::*;

// what a backend that does not override a method answers: a refusal, since
// a success here would be one nobody carried out

pub(super) fn animations() -> DeviceControlError {
    DeviceControlError::non_zero_exit(
        "set_animations_quiet",
        -1,
        "this device backend has not said whether it can quiet animations. \
         Answering yes without doing anything would make the run that \
         follows look deterministic when it is not.",
    )
}

pub(super) fn user_defaults() -> DeviceControlError {
    DeviceControlError::non_zero_exit(
        "user-defaults-delete",
        1,
        "clearUserDefaults is not supported on this platform (iOS simulator only — \
         Android SharedPreferences has no host-side per-key deletion; use clearAppData \
         for a full store wipe)",
    )
}

pub(super) fn lay_for_orientation() -> DeviceControlError {
    DeviceControlError::non_zero_exit(
        "lay_for_orientation",
        -1,
        "this device has no motion sensor smix can set",
    )
}
