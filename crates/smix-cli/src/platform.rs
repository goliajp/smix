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
             so its kind is unknown. Register it (`smix sim register <alias> --device \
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

/// The platform a runner verb acts on: the one said, else the kind
/// `device` is registered as, else `otherwise`.
pub(crate) fn said_or_registered(
    explicit: Option<RunPlatform>,
    device: Option<&str>,
    otherwise: RunPlatform,
) -> Result<RunPlatform, smix_target::NoPlatform> {
    if let Some(said) = explicit {
        return Ok(said);
    }
    let kind = device
        .map(crate::runner_target::known_device_kind)
        .transpose()?
        .flatten();
    Ok(match kind.map(smix_target::Platform::of) {
        Some(smix_target::Platform::Android) => RunPlatform::Android,
        Some(smix_target::Platform::Ios) => RunPlatform::Ios,
        None => otherwise,
    })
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

    // The platform used to be an argument that defaulted to iOS,
    // unrelated to the device you named — so `smix run --device
    // emulator-5560` sent its launchApp to simctl and got
    // `Invalid device: emulator-5560`. The device already says which
    // platform it is; the run should read it there, and only fall back
    // to an explicit --platform, never to a guess.

    #[test]
    fn an_explicit_platform_wins() {
        assert_eq!(
            resolve_run_platform(Some(RunPlatform::Android), Some(DeviceKind::Simulator)).unwrap(),
            RunPlatform::Android,
            "--platform is the override for a device the registry cannot classify"
        );
    }

    #[test]
    fn an_emulator_is_android_without_being_told() {
        for k in [DeviceKind::Emulator, DeviceKind::PhysicalAndroid] {
            assert_eq!(
                resolve_run_platform(None, Some(k)).unwrap(),
                RunPlatform::Android,
                "{k:?}"
            );
        }
    }

    #[test]
    fn a_simulator_is_ios_without_being_told() {
        for k in [DeviceKind::Simulator, DeviceKind::PhysicalIos] {
            assert_eq!(
                resolve_run_platform(None, Some(k)).unwrap(),
                RunPlatform::Ios,
                "{k:?}"
            );
        }
    }

    /// The bug was defaulting to iOS when nothing said otherwise. An
    /// unregistered bare name has no kind, and guessing is how an
    /// Android flow reached simctl. Refuse and name the two ways out.
    #[test]
    fn an_unclassifiable_device_refuses_rather_than_guessing() {
        let err = resolve_run_platform(None, None).unwrap_err();
        assert!(
            err.contains("--platform"),
            "the error must name the override: {err}"
        );
        assert!(
            err.to_lowercase().contains("register"),
            "and the durable fix: {err}"
        );
    }
}
