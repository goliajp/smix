//! `smix runner up`: which runner a device gets, and how it is built.

use super::signed_as::{Refused, Typed, bundle_prefix_for};
use super::{built_as, read_back, whose_android};
use crate::CliError;
use crate::lookup_registered;
use crate::not_for_this_kind::Typed as Kind;
use crate::platform::RunPlatform;
use crate::resolve_android_serial;
use crate::resolve_device;
use smix_capsule::bring_up::{RunnerRequest, bring_up};
use smix_capsule::signing::SigningError;
use smix_error::Cause;
use std::path::PathBuf;
use std::process::ExitCode;

/// How long an Android runner is given to answer.
pub(super) fn android_timeout_secs() -> Result<u64, CliError> {
    smix_capsule::runner::up_timeout_secs(smix_capsule::runner::ANDROID_UP_TIMEOUT_SECS)
        // a variable the caller set to what is no number of seconds
        .map_err(|not_a_number| CliError::said(Cause::Flow, not_a_number))
}

/// Refuse `runner up` flags that only the iOS path implements.
///
/// The Android branch reads `--runner-port` and nothing else. It used to
/// accept the other three silently: the app flag went nowhere (the Android
/// runner is `am instrument`-hosted and learns its target from the
/// `App-Bundle-Id` header on each request, not at startup), so its help
/// text — "Required: `runner up` refuses to start without one" — was
/// false on this platform; `--runner-project` points at an .xcodeproj;
/// and `--supervise` promises a sidecar that an Android runner is not given
/// (`runner supervise` watches one, in the foreground), which is the worst of
/// the three, because a user who asked for supervision and got none is told
/// nothing.
///
/// Same species as the four defects fixed the same week — a parameter
/// accepted and dropped — but one branch deep, where a scan for "clap
/// fields nobody reads" cannot see it: every one of these IS read, on
/// the other platform.
pub(crate) fn reject_ios_only_up_flags(
    runner_project: bool,
    supervise: bool,
) -> Result<(), String> {
    let offenders: Vec<&str> = [
        (runner_project, "--runner-project"),
        (supervise, "--supervise"),
    ]
    .into_iter()
    .filter_map(|(given, name)| given.then_some(name))
    .collect();

    if offenders.is_empty() {
        return Ok(());
    }

    Err(format!(
        "runner up --platform android does not implement {}: {} iOS-only. \
         Drop the flag — the Android runner builds no Xcode project and has no \
         supervise sidecar. What applies on this platform: --runner-port, \
         --app (the app to leave in front), --no-launch, --force, --take-over.",
        offenders.join(" / "),
        if offenders.len() == 1 {
            "it is"
        } else {
            "they are"
        },
    ))
}

/// A team or a prefix the caller gave that the runner there was not built
/// with, or that nothing recorded can be compared with; `say` adds what the
/// command leaves running when it fails after the runner came up.
fn given_and_not_in_effect(
    e: built_as::NotInEffect,
    say: impl FnOnce(String) -> String,
) -> CliError {
    let said = say(e.to_string());
    match e {
        // the values are valid; this machine keeps no record of the build
        // they would be compared with
        built_as::NotInEffect::NoRecord { .. } => CliError::host(said),
        // the caller asked for a build other than the one that is there
        built_as::NotInEffect::Differs { .. } => CliError::said(Cause::Flow, said),
    }
}

/// No team signs the runner.
fn unsigned(e: SigningError) -> CliError {
    let cause = match &e {
        // this machine's keychain holds no development identity
        SigningError::NoIdentity => Cause::Host,
        // it holds several and the caller named none
        SigningError::Ambiguous { .. } => Cause::Flow,
    };
    CliError::said(cause, e.to_string())
}

#[allow(
    clippy::too_many_arguments,
    reason = "one parameter per flag of the command"
)]
pub(crate) async fn up(
    root: PathBuf,
    device: String,
    platform: Option<RunPlatform>,
    bundle: Option<String>,
    runner_project: Option<PathBuf>,
    port_flag: Option<u16>,
    supervise: bool,
    team: Option<String>,
    prefix_flag: Option<String>,
    no_launch: bool,
    force: bool,
    take_over: bool,
) -> Result<ExitCode, CliError> {
    super::by_kind::platform_agrees(platform, Some(&device))?;
    let platform = crate::platform::runner_up_platform(platform, super::by_kind::known(&device));
    let row = lookup_registered(&device);
    // kept by the id of a registered device; an unregistered one has none
    let kept = row.as_ref().map_or(Ok(None), |row| {
        crate::stored_prefix::stored(row.kind, &row.udid)
    });
    let registered = match (kept, &prefix_flag) {
        (Ok(kept), _) => kept,
        // the flag is what this build uses: what is kept is not needed to go on
        (Err(unread), Some(said)) => {
            eprintln!(
                "runner up: {unread}\nrunner up: going on with --runner-bundle-prefix {said}"
            );
            None
        }
        // the file on this machine does not read as a prefix
        (Err(unread), None) => return Err(CliError::host(unread)),
    };
    let typed = Typed {
        team: team.as_deref(),
        prefix: prefix_flag.as_deref(),
    };
    let prefix = match bundle_prefix_for(
        &device,
        typed,
        row.as_ref(),
        registered.as_deref(),
        platform == RunPlatform::Android,
    ) {
        Ok(prefix) => prefix,
        Err(Refused::Typed(why)) => {
            return Err(CliError::not_for_this_kind(Kind::RunnerUpSigning, why));
        }
        // the caller asks for an unsigned runner on a device registered with one
        Err(Refused::Registered(why)) => return Err(CliError::said(Cause::Flow, why)),
    };
    if platform == RunPlatform::Android {
        let project = super::by_kind::typed_project(runner_project.as_deref());
        reject_ios_only_up_flags(project.is_some(), supervise)
            .map_err(|why| CliError::not_for_this_kind(Kind::RunnerUpIosFlag, why))?;
        let port = port_flag
            .or_else(|| lookup_registered(&device).and_then(|s| s.runner_port))
            .unwrap_or(smix_capsule::runner_android::DEFAULT_ANDROID_PORT);
        // The adb serial is the device id, but it still
        // has to be a device smix was invited to touch:
        // this installs an APK.
        let serial = resolve_android_serial(&device)?;
        let opts = smix_capsule::runner_android::UpOptions {
            timeout_secs: android_timeout_secs()?,
            force,
            take_over,
            app: bundle,
            relaunch: !no_launch,
        };
        // a bring-up that fails takes back what it started; the row it
        // could not take back is how the result names what still runs
        let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
        let was = read_back::runner::recorded_runner(&leases, &serial);
        let brought = bring_up(
            crate::host::host(),
            &root,
            &serial,
            port,
            RunnerRequest::Android(opts),
            |_| async { Ok(()) },
        )
        .await;
        if let Err(e) = brought {
            let err = whose_android::not_brought_up(e, row.is_some());
            let left =
                read_back::left::left(&was, read_back::runner::recorded_runner(&leases, &serial));
            eprintln!("error: {err}");
            if let read_back::left::Left::Unread(e) = &left {
                eprintln!(
                    "runner up: the ledger could not be read after the failure, so whether \
                     a runner is still recorded for {serial} is not known: {e}"
                );
            }
            read_back::left::runner_up_failed(&serial, err.to_string(), err.whose(), &left).print();
            return Ok(ExitCode::from(1));
        }
        read_back::runner::runner_up(&serial, port).print();
        return Ok(std::process::ExitCode::SUCCESS);
    }
    // port: --runner-port / SMIX_RUNNER_PORT, the registered port, 22087
    let sims_port = lookup_registered(&device).and_then(|s| s.runner_port);
    let port = port_flag
        .or(sims_port)
        .unwrap_or(smix_runner_wire::DEFAULT_IOS_RUNNER_PORT);
    let udid = resolve_device(&device)?;
    // a physical device needs a signing team and another
    // destination; the registry says which, never the id's shape
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let physical = row.as_ref().is_some_and(|sim| sim.kind.is_physical());
    // a runner that is there is kept, or with --force cycled as it was
    // recorded: what this command was given is compared before either
    if physical
        && let Some(recorded) =
            // the ledger, the process table or the build's record did not read
            built_as::of_the_runner_there(&leases, &udid).map_err(CliError::host)?
    {
        built_as::serving(
            &device,
            physical,
            recorded.as_ref(),
            team.as_deref(),
            prefix.as_ref(),
        )
        .map_err(|e| given_and_not_in_effect(e, |said| said))?;
    }
    let build = if physical {
        let prefix = prefix.as_ref().map(|p| p.value.as_str());
        smix_capsule::runner::build_signed(&udid, team.as_deref(), prefix).map_err(unsigned)?
    } else {
        smix_capsule::runner::RunnerBuild::Simulator
    };
    // Bare `smix runner up` defaults to record_enabled=false;
    // the capsule path (`capsule::up`) overrides to true
    // via TEST_RUNNER_SMIX_RECORD_ENABLED=1.
    if let Some(prefix) = &prefix {
        println!("runner up: {}", prefix.says());
    }
    let request = RunnerRequest::Apple {
        target: build.target(),
        bundle: bundle.as_deref(),
        project: runner_project.as_deref(),
        options: smix_capsule::runner::UpOptions {
            supervise,
            attach_without_relaunch: no_launch,
            force_recover: force,
            ..Default::default()
        },
    };
    let not_read_back = super::up_ios::up(&root, &udid, port, request).await?;
    // past here the runner is up and recorded: a failure says so
    let left = |why: String| {
        let left = smix_capsule::left::Left::RunnerUpAndRecorded {
            udid: udid.clone(),
            port,
        };
        format!("{why}{left}")
    };
    let recorded = if physical {
        smix_capsule::runner::signed_as(&leases, &udid).map_err(|why| CliError::host(left(why)))?
    } else {
        None
    };
    let said = built_as::serving(
        &device,
        physical,
        recorded.as_ref(),
        team.as_deref(),
        prefix.as_ref(),
    )
    .map_err(|e| given_and_not_in_effect(e, left))?;
    if let Some(note) = &said.note {
        println!("runner up: {note}");
    }
    up_said(
        read_back::runner::runner_up(&udid, port),
        said.prefix,
        &not_read_back,
    )
    .print();
    Ok(ExitCode::SUCCESS)
}

/// An iOS runner up said with its bundle prefix and the defaults not read
/// back beside it.
fn up_said(
    result: crate::outcome::Outcome,
    prefix: Option<String>,
    not_read_back: &[crate::settings_cmd::miss::Miss],
) -> crate::outcome::Outcome {
    result
        .with(&crate::outcome::fields!({ "runnerBundlePrefix": prefix }))
        .misses(not_read_back)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Defaults none of which reads otherwise leave an iOS runner up as its
    /// own read back says, and are carried beside it.
    #[test]
    fn an_ios_runner_up_carries_the_defaults_it_did_not_read_back() {
        let rows = [crate::settings_cmd::defaults::tests::unread()];
        let (_, verified) =
            crate::cmd::host_read_back::runner::serving(22087, Ok(Some(22087)), |_| true);
        let result = crate::outcome::changes::RUNNER_UP.done(None, verified);
        let json = serde_json::to_value(up_said(result, Some("jp.a".into()), &rows))
            .expect("a result serializes");
        assert_eq!(json["ok"], true, "{json}");
        assert_eq!(json["readOutcome"], "matched", "{json}");
        assert_eq!(json["runnerBundlePrefix"], "jp.a", "{json}");
        let misses = json["misses"].as_array().expect("misses");
        assert_eq!(misses.len(), 1, "{json}");
        assert_eq!(misses[0]["readOutcome"], "unread", "{json}");
    }

    #[test]
    fn android_runner_up_refuses_what_it_cannot_do() {
        assert!(reject_ios_only_up_flags(false, false).is_ok());

        for (project, supervise, expected) in [
            (true, false, "--runner-project"),
            (false, true, "--supervise"),
        ] {
            let err = reject_ios_only_up_flags(project, supervise)
                .expect_err("an iOS-only flag must be refused, not dropped");
            assert!(err.contains(expected), "{expected} unnamed in: {err}");
            assert!(
                err.contains("--app"),
                "the refusal must say what does work: {err}"
            );
        }
    }

    #[test]
    fn every_dropped_flag_is_named_at_once() {
        // One flag per run would make a user re-run twice to discover two
        // problems.
        let err = reject_ios_only_up_flags(true, true).expect_err("both are iOS-only");
        for flag in ["--runner-project", "--supervise"] {
            assert!(err.contains(flag), "{flag} unnamed in: {err}");
        }
        assert!(err.contains("they are"), "plural form expected in: {err}");
    }
}
