//! `smix sim create --ios`: make a new simulator with simctl.
//!
//! Like the Android side, creating is all it does: the simulator is not
//! booted. It is recorded as one smix made, which is what lets `smix sim
//! delete` remove it later.

use smix_error::Cause;
use smix_simctl::{SimctlClient, SimctlDeviceType, SimctlRuntime};

use crate::CliError;

/// The newest iOS runtime simctl can boot.
pub(crate) fn pick_runtime(runtimes: &[SimctlRuntime]) -> Result<&SimctlRuntime, String> {
    runtimes
        .iter()
        .filter(|r| r.is_available && r.name.starts_with("iOS"))
        .max_by_key(|r| {
            r.version
                .split('.')
                .map(|p| p.parse::<u32>().unwrap_or(0))
                .collect::<Vec<_>>()
        })
        .ok_or_else(|| {
            "simctl lists no iOS runtime that is available; install one in Xcode, or \
             pass --runtime"
                .into()
        })
}

/// A dotted version as numbers, without the zeros it ends in: `27.1` is
/// `27.1.0`. `None` when a part is no number.
fn version(of: &str) -> Option<Vec<u32>> {
    let mut parts = of
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<Vec<u32>>>()?;
    while parts.last() == Some(&0) {
        parts.pop();
    }
    Some(parts)
}

/// Why simctl did not make a `model` on `runtime`, when the model needs a
/// newer iOS than that runtime is, and whose failure it is: this Mac's
/// where no runtime it has will do, else the caller's, who named this one.
fn needs_a_newer_ios(
    model: &str,
    runtime: &str,
    models: &[SimctlDeviceType],
    runtimes: &[SimctlRuntime],
) -> Option<(Cause, String)> {
    let made = models
        .iter()
        .find(|m| m.identifier == model || m.name == model)?;
    let on = runtimes
        .iter()
        .find(|r| r.identifier == runtime || r.name == runtime)
        .filter(|r| r.name.starts_with("iOS"))?;
    let least = made.min_runtime.as_deref()?;
    let least_read = version(least)?;
    if version(&on.version)? >= least_read {
        return None;
    }
    let here: Vec<&SimctlRuntime> = runtimes
        .iter()
        .filter(|r| r.is_available && r.name.starts_with("iOS"))
        .collect();
    let does = here
        .iter()
        .find(|r| version(&r.version).is_some_and(|v| v >= least_read));
    let names: Vec<&str> = here.iter().map(|r| r.name.as_str()).collect();
    let listed = if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    };
    let (cause, next) = match does {
        Some(r) => (Cause::Flow, format!("pass --runtime {}", r.identifier)),
        None => (
            Cause::Host,
            format!("install iOS {least} or newer in Xcode, or choose an older model"),
        ),
    };
    Some((
        cause,
        format!(
            "{} needs iOS {least} or newer, and {} is older. iOS runtimes available \
             here: {listed}; {next}",
            made.name, on.name
        ),
    ))
}

/// The error of a create simctl refused: the model's need of a newer iOS
/// where its lists show one, else simctl's own words.
async fn refused(
    simctl: &SimctlClient,
    model: &str,
    runtime: &str,
    e: smix_simctl::DeviceControlError,
) -> CliError {
    if !matches!(e, smix_simctl::DeviceControlError::NonZeroExit { .. }) {
        return e.into();
    }
    let (Ok(models), Ok(runtimes)) = (
        simctl.list_device_types().await,
        simctl.list_runtimes().await,
    ) else {
        return e.into();
    };
    match needs_a_newer_ios(model, runtime, &models, &runtimes) {
        Some((cause, said)) => CliError::said(cause, format!("{said}\n{e}")),
        None => e.into(),
    }
}

pub(crate) async fn run(
    simctl: &SimctlClient,
    device_type: &str,
    runtime: Option<&str>,
    name: &str,
) -> Result<(), CliError> {
    if name.trim().is_empty() {
        return Err(CliError::said(
            Cause::Flow,
            "--name is empty; give the new simulator a name",
        ));
    }
    let machine = smix_lease::store::machine_root()
        .ok_or_else(|| CliError::host("no machine directory: set HOME or SMIX_MACHINE_DIR"))?;
    let runtime = match runtime {
        Some(r) => r.to_string(),
        None => {
            let all = simctl.list_runtimes().await?;
            // this Mac has no iOS runtime installed that is available
            pick_runtime(&all)
                .map_err(CliError::host)?
                .identifier
                .clone()
        }
    };
    let udid = match simctl.create_device(name, device_type, &runtime).await {
        Ok(udid) => udid,
        Err(e) => return Err(refused(simctl, device_type, &runtime, e).await),
    };
    smix_lease::owners::created::record_created(&machine, &udid, "ios").map_err(|e| {
        let said = format!(
            "created {udid}, but could not record that smix made it ({e}), so \
             smix sim delete will refuse it; remove it with xcrun simctl delete {udid}"
        );
        CliError::record_said(&e, said)
    })?;
    let verified = crate::sim_read_back::simulator_exists(simctl, &udid, true).await;
    // before the text, whose last line is the UDID a script reads
    crate::outcome::changes::SIM_CREATE
        .done(
            Some(crate::outcome::Device {
                id: udid.clone(),
                kind: smix_simctl::registry::DeviceKind::Simulator,
            }),
            verified,
        )
        .print();
    println!("created: simulator {name} ({udid}, {device_type}, {runtime})\n{udid}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"[
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-18-6", "name": "iOS 18.6", "version": "18.6", "isAvailable": true},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-27-0", "name": "iOS 27.0", "version": "27.0", "isAvailable": false},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-26-5", "name": "iOS 26.5", "version": "26.5", "isAvailable": true},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.iOS-26-10", "name": "iOS 26.10", "version": "26.10", "isAvailable": true},
        {"identifier": "com.apple.CoreSimulator.SimRuntime.watchOS-27-0", "name": "watchOS 27.0", "version": "27.0", "isAvailable": true}
    ]"#;

    #[test]
    fn the_newest_available_ios_runtime_is_picked() {
        let all: Vec<SimctlRuntime> = serde_json::from_str(LISTED).unwrap();
        assert_eq!(
            pick_runtime(&all).map(|r| r.identifier.as_str()),
            Ok("com.apple.CoreSimulator.SimRuntime.iOS-26-10")
        );
    }

    #[test]
    fn no_available_ios_runtime_is_said() {
        let all: Vec<SimctlRuntime> = serde_json::from_str(LISTED).unwrap();
        let none: Vec<SimctlRuntime> = all
            .into_iter()
            .filter(|r| !r.name.starts_with("iOS"))
            .collect();
        let why = pick_runtime(&none).unwrap_err();
        assert!(why.contains("no iOS runtime"), "{why}");
    }

    fn read(model: &str, runtime: &str) -> Option<(Cause, String)> {
        let models: Vec<SimctlDeviceType> = serde_json::from_str(
            r#"[
            {"identifier": "t.duo", "name": "iPhone Duo", "minRuntimeVersionString": "27.1.0"},
            {"identifier": "t.17", "name": "iPhone 17", "minRuntimeVersionString": "26.10.0"},
            {"identifier": "t.odd", "name": "iPhone Odd"}
        ]"#,
        )
        .unwrap();
        let runtimes: Vec<SimctlRuntime> = serde_json::from_str(LISTED).unwrap();
        needs_a_newer_ios(
            model,
            &format!("com.apple.CoreSimulator.SimRuntime.{runtime}"),
            &models,
            &runtimes,
        )
    }

    #[test]
    fn a_model_no_runtime_here_is_new_enough_for_says_what_it_needs() {
        let said = "iPhone Duo needs iOS 27.1.0 or newer, and iOS 26.10 is older. iOS runtimes \
                    available here: iOS 18.6, iOS 26.5, iOS 26.10; install iOS 27.1.0 or newer in \
                    Xcode, or choose an older model";
        assert_eq!(
            read("iPhone Duo", "iOS-26-10"),
            Some((Cause::Host, said.to_owned()))
        );
        assert_eq!(read("t.duo", "iOS-26-10"), read("iPhone Duo", "iOS-26-10"));
    }

    #[test]
    fn an_older_runtime_named_while_a_newer_is_here_is_the_callers() {
        let (cause, said) = read("iPhone 17", "iOS-26-5").unwrap();
        assert_eq!(cause, Cause::Flow);
        assert!(
            said.ends_with("pass --runtime com.apple.CoreSimulator.SimRuntime.iOS-26-10"),
            "{said}"
        );
    }

    /// A runtime new enough, a model that states no minimum or is not
    /// listed, and a runtime that is no iOS: simctl's words stand.
    #[test]
    fn nothing_is_said_where_the_lists_do_not_show_it() {
        for (model, runtime) in [
            ("iPhone 17", "iOS-26-10"),
            ("iPhone Odd", "iOS-18-6"),
            ("iPhone Unknown", "iOS-18-6"),
            ("iPhone Duo", "watchOS-27-0"),
        ] {
            assert_eq!(read(model, runtime), None, "{model} on {runtime}");
        }
    }
}
