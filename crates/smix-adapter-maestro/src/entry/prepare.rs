use super::*;
use smix_simctl::registry::DeviceKind;

/// What a flow with no app says, in the words of the command line it was run from.
pub(super) fn no_app_to_open(flow: &Path, front: FrontEnd) -> String {
    format!(
        "error: {} declares no appId (or app:) and no {} was given — there is no app \
         to open the session for",
        flow.display(),
        front.app_flag()
    )
}

pub(super) fn read_flow(
    args: &FlowArgs,
    front: FrontEnd,
) -> Result<(crate::Flow, Option<AppsConfig>, String), Stopped> {
    // 1. parse yaml — BEFORE any wire traffic, because the flow's own
    // `appId:` is the default app to open the session for. The session
    // used to open first, on the CLI-supplied bundle alone, which made
    // the yaml header's appId decorative.
    // v2 break #3: inject the two parse-time switches the CLI resolved
    // from `.smix/config.yaml` onto the parser's thread-local override
    // seam. This MUST happen with NO `.await` between the two `set_*`
    // calls and `parse_flow_file` below: `run_flow` runs on a
    // multi-thread tokio runtime, so an await could migrate this task to
    // another worker thread and orphan the thread-local. `None` restores
    // the parser's own `SMIX_*` env read (non-CLI callers).
    crate::set_auto_ocr_fallback_override(args.auto_ocr_fallback);
    crate::set_ai_assertions_override(args.ai_assertions);
    let mut flow = match parse_flow_file(&args.flow) {
        Ok(f) => f,
        Err(e) => {
            let said = format!("error: parse {}: {e}", args.flow.display());
            return Err(Stopped::parse(&e, said));
        }
    };

    // Prepend the gate-signal step at the START of the flow.
    // Insertion at index 0 so it runs BEFORE any yaml step, matching
    // the "hold the entire flow until this regex appears" contract.
    // Timeout defaults to 60s at the FlowArgs layer; here we pass it
    // through verbatim.
    if let Some(regex) = &args.gate_signal {
        flow.steps.insert(
            0,
            crate::Step::ExpectSignal(crate::ExpectSignalArgs {
                regex: regex.clone(),
                level: None,
                timeout_ms: args.gate_signal_timeout_ms,
                window: crate::SignalWindow::SinceRun,
            }),
        );
    }

    // Append implicit signal-await / log-clean steps when CLI opted
    // in. These run AFTER the yaml's own steps, acting as post-flow
    // gates.
    if let Some(regex) = &args.await_signal {
        flow.steps
            .push(crate::Step::ExpectSignal(crate::ExpectSignalArgs {
                regex: regex.clone(),
                level: None,
                timeout_ms: 8000,
                window: crate::SignalWindow::SinceRun,
            }));
    }
    if args.expect_log_clean {
        flow.steps.push(crate::Step::ExpectLogClean);
    }

    // Resolve the cross-platform `app:` logical key via smix-apps.yaml
    // when both are provided.
    let mut apps = None;
    if let Some(config_path) = &args.apps_config {
        let cfg = match AppsConfig::from_path(config_path) {
            Ok(c) => c,
            Err(e) => {
                let said = format!("error: apps-config {}: {e}", config_path.display());
                return Err(Stopped::new(Cause::Flow, 2, said));
            }
        };
        if let Err(e) = crate::resolve_app_into_flow(&mut flow, &cfg, args.platform.to_driver()) {
            return Err(Stopped::new(
                Cause::Flow,
                2,
                format!("error: resolve app: {e}"),
            ));
        }
        apps = Some(cfg);
    }

    // The app under test: an explicit app flag wins; otherwise the
    // flow's own appId (which apps-config resolution above may have
    // filled from the logical `app:` key).
    let Some(bundle_id) = app_under_test(args.bundle_id.as_deref(), &mut flow) else {
        return Err(Stopped::new(
            Cause::Flow,
            2,
            no_app_to_open(&args.flow, front),
        ));
    };
    Ok((flow, apps, bundle_id))
}

/// The flag's app, else the flow's. A flow with no `appId` takes the flag's as its own, so its
/// steps that name no app (`stopApp`, `clearUserDefaults`) act on the app the run opened.
fn app_under_test(flag: Option<&str>, flow: &mut crate::Flow) -> Option<String> {
    let flag = flag.filter(|b| !b.is_empty());
    if flow.app_id.is_empty() {
        flow.app_id = flag?.to_string();
    }
    Some(flag.map_or_else(|| flow.app_id.clone(), str::to_string))
}

/// The exit code of a run stopped before it had a runner to drive through:
/// 6 when no runner answered on the port or the runner hung up on the
/// request, 1 for a port that reaches another device and for a runner that
/// answered and opened no session.
fn exit_with_no_session(e: &smix_sdk::ExpectationFailure) -> u8 {
    if e.no_runner_answered || e.runner_hung_up {
        6
    } else {
        1
    }
}

/// What the runner on `port` says its version is, beside this CLI's.
async fn runner_version_said(port: u16) -> String {
    let ours = env!("CARGO_PKG_VERSION");
    match smix_driver::HttpRunnerClient::new(port)
        .health_detail()
        .await
    {
        Ok(health) if !health.runner_version.is_empty() => format!(
            " the runner on that port says it is {} and this CLI is {ours}.",
            health.runner_version
        ),
        Ok(_) => format!(
            " the runner on that port answers /health without a version, as runners \
             older than the field do; this CLI is {ours}."
        ),
        Err(e) => format!(" the runner's version could not be read ({e}); this CLI is {ours}."),
    }
}

pub(super) async fn connect_runner(
    args: &FlowArgs,
    bundle_id: String,
) -> Result<(App, Option<(DeviceKind, bool)>, String), Stopped> {
    // 2. connect runner — iOS swift smix-runner OR Android Kotlin runner.
    //
    // A phone's sense and act go through the runner exactly like a
    // simulator's; its *device tooling* does not — `simctl` answers
    // "Invalid device" for a physical UDID, which is how the first full flow
    // ever run against one died on step 1's launchApp. Which world the
    // device lives in is a registry fact, and this crate already depends on
    // the registry — so it asks, rather than making every caller thread the
    // answer through. The same row says whether the phone was opted in to
    // having its own state changed (clipboard, location, photos,
    // animations); without that, those steps are refused on it.
    let registered = args.udid.as_deref().and_then(registered_device);
    let guarded = |inner: Box<dyn smix_sdk::DeviceControl>, opted_in: bool| {
        Box::new(smix_sdk::user_state::UserStateGuard::new(
            inner,
            args.udid.as_deref().unwrap_or_default(),
            opted_in,
        ))
    };
    let app = match args.platform {
        FlowPlatform::Ios => App::connect_to_runner(args.runner_port, args.udid.as_deref())
            .await
            .map(|app| match registered {
                Some((smix_simctl::registry::DeviceKind::PhysicalIos, opted_in)) => {
                    let udid = args.udid.as_deref().unwrap_or_default();
                    app.with_device_control(guarded(
                        Box::new(smix_sdk::devicectl_device::DevicectlClient::new(udid)),
                        opted_in,
                    ))
                }
                _ => app,
            }),
        FlowPlatform::Android => {
            App::connect_to_runner_android(args.runner_port, args.udid.as_deref())
                .await
                .map(|app| match registered {
                    Some((smix_simctl::registry::DeviceKind::PhysicalAndroid, opted_in)) => app
                        .with_device_control(guarded(
                            Box::new(smix_sdk::android_device::AndroidDeviceControl::new()),
                            opted_in,
                        )),
                    _ => app,
                })
        }
    };
    let app = match app {
        Ok(a) => a,
        Err(e) => {
            let said = format!(
                "error: connect_to_runner({}, platform={:?}) failed: {e}",
                args.runner_port, args.platform
            );
            return Err(Stopped::new(e.cause, exit_with_no_session(&e), said));
        }
    };
    let configure = |app: smix_sdk::App| -> smix_sdk::App {
        let app = if let Some(u) = args.udid.as_deref() {
            app.with_udid(u)
        } else {
            app
        };
        // Thread bundle_id + auto_activate through the driver so every
        // runner request carries `App-Bundle-Id` / `App-Activate` /
        // `Session-Id` headers.
        let app = app.with_bundle_id(&bundle_id);
        let app = if args.auto_activate {
            app.with_auto_activate(true)
        } else {
            app
        };
        let app = if args.force_key_events {
            app.with_force_key_events(true)
        } else {
            app
        };
        let app = match args.settle {
            Some(settle) => app.with_settle(settle),
            None => app,
        };
        let app = app.with_give_up_when_still(args.give_up_when_still);
        // v2 break #3: inject the two run-time switches the CLI resolved
        // from `.smix/config.yaml`. `None` = no injection → the sdk method
        // keeps its own `SMIX_*` env fallback (non-CLI callers).
        app.with_assert_screenshot_strict(args.assert_screenshot_no_autorecord)
            .with_launch_fresh_force_reinstall(args.launch_fresh_force_reinstall)
    };
    let app = configure(app);
    Ok((app, registered, bundle_id))
}

// Session lifecycle. On iOS `smix run` opens a runner-side session at
// start-up and closes it on exit. Every request in between carries
// `Session-Id`, so the runner short-circuits per-request `.activate()`
// — eliminating the activation storm at the root without any yaml-side
// change.
//
// A missing session on iOS is fatal: a runner that cannot open one is
// out of date, and that is said with the fix.
//
// Android is not on this path at all: its runner serves no `/session/*`
// route, so sessionless is its only way to drive, not an implicit one.
pub(super) enum AppHolder {
    Session(smix_sdk::Session),
    // Android-only. iOS reaches a session or exits.
    Loose(smix_sdk::App),
}
impl AppHolder {
    pub(super) fn app(&self) -> &smix_sdk::App {
        match self {
            AppHolder::Session(s) => s.app(),
            AppHolder::Loose(a) => a,
        }
    }
}

#[expect(
    clippy::needless_borrow,
    reason = "body kept as it was in run_flow_inner"
)]
pub(super) async fn open_session(
    args: &FlowArgs,
    app: App,
    bundle_id: &str,
) -> Result<AppHolder, Stopped> {
    let holder = match args.platform {
        FlowPlatform::Ios => match app.open_session(&bundle_id, args.auto_activate).await {
            Ok(s) => AppHolder::Session(s),
            Err(e) => {
                let never_answered = e.no_runner_answered;
                let version = if never_answered {
                    String::new()
                } else {
                    runner_version_said(args.runner_port).await
                };
                let said = format!(
                    "error: /session/open failed ({e}).{version} smix drives iOS through a \
                     runner session; a runner too old to open one cannot be driven. \
                     Fix: `smix runner install --force` to re-extract the runner this \
                     CLI ships with, then retry."
                );
                // a runner that answered and opens no session is one this machine
                // installed: neither the device nor the app was asked anything
                let cause = if never_answered { e.cause } else { Cause::Host };
                return Err(Stopped::new(cause, exit_with_no_session(&e), said));
            }
        },
        FlowPlatform::Android => AppHolder::Loose(app),
    };
    Ok(holder)
}

/// The error carries the exit code and whether animations were quietened,
/// so the caller can put them back and close the session on the way out.
#[expect(
    clippy::needless_borrow,
    reason = "body kept as it was in run_flow_inner"
)]
pub(super) async fn prepare_device(
    args: &FlowArgs,
    holder: &AppHolder,
    registered: &Option<(DeviceKind, bool)>,
    bundle_id: &str,
) -> Result<bool, (Stopped, bool)> {
    // 3. Quieten the device's animations, unless asked not to, before the
    // app comes up. What was quietened is put back at the end, on every
    // path out of here from this point on.
    let holds_animations = crate::animations::quieten(
        holder.app(),
        args.platform,
        args.udid.as_deref(),
        args.animations,
        matches!(
            registered,
            Some((
                smix_simctl::registry::DeviceKind::PhysicalIos
                    | smix_simctl::registry::DeviceKind::PhysicalAndroid,
                _
            ))
        ),
    )
    .await
    // the device tool's own words: they do not say whether the device or
    // the machine's tool is at fault
    .map_err(|said| (Stopped::new(Cause::Unknown, 3, said), false))?;

    // 4. foreground unless --no-launch (iOS only; Android brings app
    // to foreground via launchApp step).
    if !args.no_launch
        && args.platform == FlowPlatform::Ios
        && let Err(e) = holder.app().foreground(&bundle_id).await
    {
        let said = format!("error: foreground({}) failed: {e}", bundle_id);
        return Err((Stopped::new(e.cause, 3, said), holds_animations));
    }
    Ok(holds_animations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(app_id: &str) -> crate::Flow {
        crate::parse_flow_yaml(&format!("appId: '{app_id}'\n---\n- stopApp\n")).unwrap()
    }

    #[test]
    fn a_flow_with_no_app_takes_the_flags_as_its_own() {
        let mut bare = flow("");
        assert_eq!(
            app_under_test(Some("com.flag"), &mut bare).as_deref(),
            Some("com.flag")
        );
        assert_eq!(bare.app_id, "com.flag");

        let mut named = flow("com.flow");
        assert_eq!(
            app_under_test(Some("com.flag"), &mut named).as_deref(),
            Some("com.flag")
        );
        assert_eq!(named.app_id, "com.flow");
        assert_eq!(
            app_under_test(None, &mut named).as_deref(),
            Some("com.flow")
        );

        let mut none = flow("");
        assert_eq!(app_under_test(Some(""), &mut none), None);
        assert_eq!(none.app_id, "");
    }

    /// One refusal per command line, each naming that one's flag and not the other's.
    #[test]
    fn a_flow_with_no_app_is_told_the_flag_of_the_command_that_ran_it() {
        let flags = [
            (FrontEnd::SmixRun, "--app"),
            (FrontEnd::SmixMaestro, "--bundle-id"),
        ];
        for (front, flag) in flags {
            let said = no_app_to_open(Path::new("flows/login.yaml"), front);
            assert!(
                said.contains(&format!("no {flag} was given")),
                "{front:?}: {said}"
            );
            assert!(said.contains("flows/login.yaml"), "{front:?}: {said}");
            for (_, other) in flags.iter().filter(|(f, _)| *f != front) {
                assert!(
                    !said.contains(&format!("{other} ")),
                    "{front:?} names {other}: {said}"
                );
            }
        }
    }
}
