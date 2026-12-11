//! Which device and port a `smix run` drives, decided before it starts.

use crate::CliError;
use smix_error::Cause;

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
    pointer: impl FnOnce() -> Result<Option<String>, CliError>,
) -> Result<Option<String>, CliError> {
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
    resolve: impl Fn(&str) -> Result<String, CliError>,
) -> Result<Option<String>, CliError> {
    device.map(resolve).transpose()
}

/// The project's device pointer, read from the registry at `registry`.
pub(crate) fn project_pointer(
    registry: Result<std::path::PathBuf, CliError>,
    project: &str,
) -> Result<Option<String>, CliError> {
    // whose failure it is stays what the registry's own error says
    let path = registry.map_err(|e| {
        CliError::said(
            e.whose(),
            format!("the device registry could not be found: {e}"),
        )
    })?;
    smix_simctl::registry::SimRegistry::project_alias(&path, project).map_err(|e| {
        let said = format!(
            "the device {project} is pointed at could not be read from {}: {e}",
            path.display()
        );
        CliError::said(CliError::Registry(e).whose(), said)
    })
}

/// The project's default device, refused when it is a physical one: a
/// default is a device driven without being named, and a phone is driven
/// only by the command that names it. An older smix could record one.
pub(crate) fn default_device(
    pointer: Option<String>,
    kind_of: impl Fn(&str) -> Option<smix_simctl::registry::DeviceKind>,
) -> Result<Option<String>, CliError> {
    match pointer {
        // the caller ran without naming the phone: naming it is theirs to write
        Some(alias) if kind_of(&alias).is_some_and(|kind| kind.is_physical()) => {
            Err(CliError::said(
                Cause::Flow,
                format!(
                    "this project's default device is {alias}, a physical device, and a \
                     physical device is driven only by a command that names it; nothing was \
                     run. Name it: --device {alias}"
                ),
            ))
        }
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
            let refused = got.expect_err("a phone is not a default");
            let said = refused.to_string();
            assert!(
                said.contains("--device phone") && said.contains("nothing was run"),
                "{phone:?}: {said}"
            );
            assert_eq!(refused.whose(), Cause::Flow, "{phone:?}");
        }
        for virtual_one in [DeviceKind::Simulator, DeviceKind::Emulator] {
            let stands = default_device(Some("dev".into()), |_| Some(virtual_one));
            assert_eq!(stands.expect("a virtual default"), Some("dev".to_string()));
        }
        let gone = default_device(Some("gone".into()), |_| None);
        assert_eq!(gone.expect("an unknown default"), Some("gone".to_string()));
        let none = default_device(None, |_| unreachable!());
        assert_eq!(none.expect("no default"), None);
    }

    #[test]
    fn run_device_ref_prefers_explicit_then_pointer_then_none() {
        let never = || -> Result<Option<String>, CliError> { panic!("the pointer was read") };
        assert_eq!(
            run_device_ref(Some("emulator-6560"), never).expect("explicit"),
            Some("emulator-6560".to_string()),
            "explicit --device wins over the project pointer"
        );
        assert_eq!(
            run_device_ref(None, || Ok(Some("proj-alias".into()))).expect("pointer"),
            Some("proj-alias".to_string()),
            "no --device falls back to the project pointer"
        );
        assert_eq!(
            run_device_ref(None, || Ok(None)).expect("neither"),
            None,
            "neither → None, the old iOS-default behaviour"
        );
    }

    #[test]
    fn a_pointer_that_could_not_be_read_stops_the_run_and_keeps_whose_failure_it_is() {
        let got = run_device_ref(None, || Err(CliError::host("sims.json: permission denied")));
        let stopped = got.expect_err("an unreadable pointer");
        assert!(
            stopped.to_string().contains("permission denied"),
            "{stopped}"
        );
        assert_eq!(stopped.whose(), Cause::Host);
    }

    #[test]
    fn an_alias_that_does_not_resolve_is_not_passed_on_as_an_id() {
        let got = run_udid(Some("no-such-alias"), |d| {
            Err(CliError::said(
                Cause::Flow,
                format!("{d} is not registered"),
            ))
        });
        let refused = got.expect_err("an alias that does not resolve");
        assert!(refused.to_string().contains("no-such-alias"), "{refused}");
        // the resolver's judgement is the one that reaches the exit
        assert_eq!(refused.whose(), Cause::Flow);
        assert_eq!(run_udid(None, |_| unreachable!()).expect("no device"), None);
        assert_eq!(
            run_udid(Some("a"), |_| Ok("UDID".into())).expect("an id"),
            Some("UDID".into())
        );
    }

    #[test]
    fn a_registry_nobody_can_find_is_the_host_s() {
        let got = project_pointer(
            Err(CliError::host("neither HOME nor XDG_DATA_HOME is set")),
            "/tmp/p",
        );
        let stopped = got.expect_err("no registry");
        assert_eq!(
            stopped.to_string(),
            "the device registry could not be found: neither HOME nor XDG_DATA_HOME is set"
        );
        assert_eq!(stopped.whose(), Cause::Host);
    }
}
