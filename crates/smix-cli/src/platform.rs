//! Which platform a command drives, read from the device it names.

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunPlatform {
    Ios,
    Android,
}

/// The platform a run targets, read from the device it names rather
/// than from an argument that defaults to one.
///
/// `explicit` is `--platform` when the caller passed it — the override
/// for a device the registry cannot classify. Otherwise the device's
/// kind decides. When neither is available the answer is an error, not
/// a guess: guessing iOS is what sent an Android flow's launchApp to
/// simctl.
pub(crate) fn resolve_run_platform(
    explicit: Option<RunPlatform>,
    device_kind: Option<smix_simctl::registry::DeviceKind>,
) -> Result<RunPlatform, String> {
    use smix_simctl::registry::DeviceKind;
    if let Some(p) = explicit {
        return Ok(p);
    }
    match device_kind {
        Some(DeviceKind::Emulator) | Some(DeviceKind::PhysicalAndroid) => Ok(RunPlatform::Android),
        Some(DeviceKind::Simulator) | Some(DeviceKind::PhysicalIos) => Ok(RunPlatform::Ios),
        None => Err(
            "cannot tell which platform this device is — it is not in the registry, \
             so its kind is unknown. Register it (`smix sim register <alias> --udid \
             <id> --kind emulator|simulator`) so the platform is read from the \
             device, or pass --platform to say it once."
                .to_string(),
        ),
    }
}

/// The runner `runner up` brings up: `--platform` when given, else the
/// registered device's kind, else iOS — a raw simulator UDID has always
/// been accepted here without registering it.
pub(crate) fn runner_up_platform(
    explicit: Option<RunPlatform>,
    device_kind: Option<smix_simctl::registry::DeviceKind>,
) -> RunPlatform {
    match (explicit, device_kind) {
        (Some(p), _) => p,
        (None, Some(_)) => {
            resolve_run_platform(None, device_kind).expect("a known kind always maps")
        }
        (None, None) => RunPlatform::Ios,
    }
}

impl RunPlatform {
    pub(crate) fn to_flow(self) -> smix_adapter_maestro::FlowPlatform {
        match self {
            Self::Ios => smix_adapter_maestro::FlowPlatform::Ios,
            Self::Android => smix_adapter_maestro::FlowPlatform::Android,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    #[test]
    fn runner_up_takes_a_registered_device_s_own_kind() {
        assert_eq!(
            runner_up_platform(None, Some(DeviceKind::Emulator)),
            RunPlatform::Android
        );
        assert_eq!(
            runner_up_platform(None, Some(DeviceKind::Simulator)),
            RunPlatform::Ios
        );
        assert_eq!(runner_up_platform(None, None), RunPlatform::Ios);
        assert_eq!(
            runner_up_platform(Some(RunPlatform::Ios), Some(DeviceKind::Emulator)),
            RunPlatform::Ios
        );
    }
}
