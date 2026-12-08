//! Which device and port a `smix run` drives, decided before it starts.

/// The device a `run` should drive, given what the caller named and
/// what the project defaults to. Explicit `--device` always wins and the
/// pointer is not read; with none, the project's recorded pointer stands
/// in; with neither, `None` keeps the old behaviour (the iOS default).
/// It never reaches for a device the project did not name — the pointer
/// is a deliberate `smix sim register`, not "whatever is
/// attached".
///
/// A pointer that could not be read is an error: running on the iOS
/// default instead drives a device nobody chose.
pub(crate) fn run_device_ref(
    explicit: Option<&str>,
    pointer: impl FnOnce() -> Result<Option<String>, String>,
) -> Result<Option<String>, String> {
    match explicit {
        Some(d) => Ok(Some(d.to_string())),
        None => pointer(),
    }
}

/// The id the registry gives `device`. A name it cannot resolve is an
/// error: passing the name on as if it were an id drives whatever
/// happens to answer to it.
pub(crate) fn run_udid(
    device: Option<&str>,
    resolve: impl Fn(&str) -> Result<String, String>,
) -> Result<Option<String>, String> {
    device.map(resolve).transpose()
}

/// The project's device pointer, read from the registry at `registry`.
pub(crate) fn project_pointer(
    registry: Result<std::path::PathBuf, String>,
    project: &str,
) -> Result<Option<String>, String> {
    let path = registry.map_err(|e| format!("the device registry could not be found: {e}"))?;
    smix_simctl::registry::SimRegistry::project_alias(&path, project).map_err(|e| {
        format!(
            "the device {project} is pointed at could not be read from {}: {e}",
            path.display()
        )
    })
}

/// The project's default device, refused when it is a physical one: a
/// default is a device driven without being named, and a phone is driven
/// only by the command that names it. An older smix could record one.
pub(crate) fn default_device(
    pointer: Option<String>,
    kind_of: impl Fn(&str) -> Option<smix_simctl::registry::DeviceKind>,
) -> Result<Option<String>, String> {
    match pointer {
        Some(alias) if kind_of(&alias).is_some_and(|kind| kind.is_physical()) => Err(format!(
            "this project's default device is {alias}, a physical device, and a physical \
             device is driven only by a command that names it; nothing was run. \
             Name it: --device {alias}"
        )),
        named_or_none => Ok(named_or_none),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    #[test]
    fn a_default_that_is_a_physical_device_is_refused_and_the_rest_stand() {
        for phone in [DeviceKind::PhysicalIos, DeviceKind::PhysicalAndroid] {
            let got = default_device(Some("phone".into()), |_| Some(phone));
            assert!(
                got.as_ref()
                    .is_err_and(|e| e.contains("--device phone") && e.contains("nothing was run")),
                "{phone:?}: {got:?}"
            );
        }
        for virtual_one in [DeviceKind::Simulator, DeviceKind::Emulator] {
            assert_eq!(
                default_device(Some("dev".into()), |_| Some(virtual_one)),
                Ok(Some("dev".to_string()))
            );
        }
        // a name the registry no longer holds is refused where it is resolved
        assert_eq!(
            default_device(Some("gone".into()), |_| None),
            Ok(Some("gone".to_string()))
        );
        assert_eq!(default_device(None, |_| unreachable!()), Ok(None));
    }

    #[test]
    fn run_device_ref_prefers_explicit_then_pointer_then_none() {
        let never = || -> Result<Option<String>, String> { panic!("the pointer was read") };
        assert_eq!(
            run_device_ref(Some("emulator-5560"), never),
            Ok(Some("emulator-5560".to_string())),
            "explicit --device wins over the project pointer"
        );
        assert_eq!(
            run_device_ref(None, || Ok(Some("proj-alias".into()))),
            Ok(Some("proj-alias".to_string())),
            "no --device falls back to the project pointer"
        );
        assert_eq!(
            run_device_ref(None, || Ok(None)),
            Ok(None),
            "neither → None, the old iOS-default behaviour"
        );
    }

    #[test]
    fn a_pointer_that_could_not_be_read_stops_the_run() {
        let got = run_device_ref(None, || Err("sims.json: permission denied".into()));
        assert!(
            got.as_ref().is_err_and(|e| e.contains("permission denied")),
            "expected Err for an unreadable pointer, got {got:?}"
        );
    }

    #[test]
    fn an_alias_that_does_not_resolve_is_not_passed_on_as_an_id() {
        let got = run_udid(Some("no-such-alias"), |d| {
            Err(format!("{d} is not registered"))
        });
        assert!(
            got.as_ref().is_err_and(|e| e.contains("no-such-alias")),
            "expected Err for an alias that does not resolve, got {got:?}"
        );
        assert_eq!(run_udid(None, |_| unreachable!()), Ok(None));
        assert_eq!(
            run_udid(Some("a"), |_| Ok("UDID".into())),
            Ok(Some("UDID".into()))
        );
    }

    #[test]
    fn a_registry_nobody_can_find_is_said() {
        let got = project_pointer(
            Err("neither HOME nor XDG_DATA_HOME is set".into()),
            "/tmp/p",
        );
        assert!(got.as_ref().is_err_and(|e| e.contains("HOME")), "{got:?}");
    }
}
