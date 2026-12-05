//! Which device and port a `smix run` drives, decided before it starts.

/// The device a `run` should drive, given what the caller named and
/// what the project defaults to. Explicit `--device` always wins and the
/// pointer is not read; with none, the project's recorded pointer stands
/// in; with neither, `None` keeps the old behaviour (the iOS default).
/// It never reaches for a device the project did not name — the pointer
/// is a deliberate `smix init` / `smix sim register`, not "whatever is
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

#[cfg(test)]
mod tests {
    use super::*;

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
