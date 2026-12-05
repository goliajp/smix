use super::*;

/// Bring the Kotlin runner up on `serial` and block until `/health`
/// answers or `timeout_secs` elapses. A published entry point, kept at its
/// original arity; the options live on [`up_with_options`].
pub fn up(root: &Path, serial: &str, port: u16, timeout_secs: u64) -> Result<(), String> {
    up_with_options(
        root,
        serial,
        port,
        &UpOptions {
            timeout_secs,
            ..UpOptions::default()
        },
    )
}

/// What `runner up` is asked to do beyond bringing the runner up.
#[derive(Debug, Clone, Default)]
pub struct UpOptions {
    /// How long to wait for the runner to answer.
    pub timeout_secs: u64,
    /// Cycle a runner of ours whose view of the device has gone stale,
    /// instead of refusing and naming the fix.
    pub force: bool,
    /// Also replace a runner a live process other than this one holds.
    /// An Android device has one runner, so bringing ours up ends theirs;
    /// this is where somebody says that is what they meant. It covers a
    /// holder that was read: one that could not be read is still refused.
    pub take_over: bool,
    /// The app to leave in front (`--bundle`). `None` leaves whatever is
    /// in front where it is — nothing nobody named is ever brought
    /// forward.
    pub app: Option<String>,
    /// Restart `app` on a fresh bring-up, as iOS does; `false` is
    /// `--no-launch`, which only brings it forward.
    pub relaunch: bool,
}

/// Bring the runner up with `opts`. See [`UpOptions`].
pub fn up_with_options(
    root: &Path,
    serial: &str,
    port: u16,
    opts: &UpOptions,
) -> Result<(), String> {
    // An adb that cannot start would hold every step below until its own
    // time limit; say so once, before anything is installed or forwarded.
    smix_adb::adb_usable()?;
    let UpOptions {
        timeout_secs,
        force,
        take_over,
        ..
    } = *opts;
    if !device_present(serial) {
        return Err(format!(
            "adb has no ready device {serial:?}. Start the emulator with `smix \
             sim boot <alias>`, or pass the serial of a running one."
        ));
    }
    // an emulator smix neither booted nor was told to take on is refused;
    // a physical serial is registered on its own route
    if serial.starts_with("emulator-") {
        crate::device_fence::check(serial)?;
    }

    // Before anything is installed: is this device somebody else's right
    // now? `--force` cycles a runner of ours whose session stopped
    // working; it is not consent to take theirs.
    let leases = crate::runner::machine_leases()?;
    crate::holder_gate::android_gate(&leases, serial, take_over, "up")
        .map_err(|e| e.to_string())?;

    // Which APK we would serve has to be settled before "is something
    // already answering" can be read as "we are up".
    //
    // The device port is fixed, so every host port forwards onto the
    // same in-device server. An instrumentation left over from an
    // older APK answers /health perfectly, and taking that as "already
    // up" served it — on any port, indefinitely, including right after
    // a rebuild. The symptom was a runner reporting `not_implemented`
    // for a route whose Kotlin had already shipped and built.
    let (apk, rebuilt) = match crate::test_apk::find_test_apk(root)? {
        Some(found) => found,
        None => ensure_installed_apk()?,
    };

    // Already up on this port? Say so rather than stacking a second
    // instrumentation onto the same forwarded port — unless the APK
    // just changed, in which case whatever is answering is the old one
    // and has to go.
    //
    // What is answering may be a runner somebody else installed. One
    // package, one device-side port: `up` from this checkout would then
    // "succeed" and drive theirs. Measured 2026-08-29 -- ours is 10.0.0,
    // what answered was 9.0.0, and v10's `/probe` came back
    // `not_implemented`, which a gate read as "the probe is missing from
    // the fixture's build". The probe was in the fixture. The runner was
    // not ours.
    //
    // `find_test_apk` asks whether the APK in this tree needs rebuilding
    // (its mtime against the Kotlin beside it). That is a different
    // question from whether the thing RUNNING is that APK, and only the
    // second one is what "already up" claims. The answer was in the
    // health body the whole time.
    //
    // A runner too old to report a version says `None`; that is "cannot
    // tell", not "mismatch", and it keeps the old behaviour rather than
    // reinstalling on a runner this cannot judge.
    let ours = env!("CARGO_PKG_VERSION");
    let running = crate::runner::health_runner_version(port);
    let version_drifted = runner_is_not_ours(running.as_deref(), ours);
    if version_drifted {
        println!(
            "[runner] {serial} is running runner {} and this smix is {ours} — replacing it",
            running.as_deref().unwrap_or("?"),
        );
    }
    // health-decider: whether this port is already serving, and whether
    // what serves it is ours — deferred: whether the session behind it
    // still works is asked below, in the wait loop, by
    // `automation_sees_an_app`. Moving that up here changes what happens
    // to a live Android runner, and that is a claim about a device this
    // was not run against (§9 #1 ③).
    //
    // What /health could never tell on its own is whose runner answered.
    // It answers just as well for one another install put on the device,
    // and that is how `up` reported success while driving a 9.0.0 runner
    // from a 10.0.0 checkout. `runnerVersion` was in the body all along.
    if health_ok(port) {
        if !rebuilt && !version_drifted {
            // /health says the HTTP server answers. It cannot say the
            // instrumentation still sees this device: an accessibility
            // connection that went stale keeps serving the windows it
            // saw before, and that reads as healthy from here. So the
            // question asked before reporting up is the one a caller
            // actually cares about, and the answer comes from the
            // platform rather than from the runner.
            // Put the screen right before judging the runner by it. A
            // shade pulled over the screen leaves only system windows,
            // and the verdict below used to read that as the runner's
            // accessibility connection having fallen behind — and to
            // recommend cycling a runner that was fine, leaving the
            // shade exactly where it was.
            let (settled, verdict) = judge_running_runner(serial, port, opts, force)?;
            match verdict {
                Ok(()) if settled => {
                    println!("runner up: already healthy on http://localhost:{port}");
                    return Ok(());
                }
                Ok(()) => {}
                Err(why) if force => {
                    println!("[runner] {why}");
                    println!("[runner] --force: replacing it");
                }
                Err(why) => {
                    return Err(format!(
                        "port {port} answers /health, but {why}.\n\n\
                         Bring it back in place:\n  \
                         smix runner up {serial} --platform android --force"
                    ));
                }
            }
        }
        // Two ways to get here and they are not the same sentence: our
        // APK was just rebuilt, or what is answering was built by
        // something else. Saying "the previous APK" about the second
        // sends the reader looking in their own build.
        if version_drifted {
            println!("[runner] the runner answering on {port} is not this smix's — replacing it");
        } else {
            println!("[runner] a runner from the previous APK is answering — replacing it");
        }
        forwards::force_stop(serial)
            .map_err(|why| format!("the runner being replaced was not stopped: {why}"))?;
    }

    install_and_forward(serial, &apk, port)?;

    let (mut child, log) = spawn_instrumentation(root, serial, port, opts)?;
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(timeout_secs));
    loop {
        let look = deadline.look();
        // `am instrument -w` returns when the instrumentation does, so an
        // exit before /health ever answered is the runner having ended —
        // waiting out the rest of the timeout cannot change that.
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the runner's instrumentation ended ({status}) before it answered /health \
                 on {port}.{}\nLog tail:\n{}",
                instrumentation_ended_because(&std::fs::read_to_string(&log).unwrap_or_default())
                    .map(|why| format!(" {why}"))
                    .unwrap_or_default(),
                log_tail(&log)
            ));
        }
        // health-decider: whether the bring-up is finished, which has to
        // mean the automation can see something.
        if health_ok(port) {
            // `/health` says the HTTP server is alive. It does not say
            // the automation behind it can see anything, and those come
            // apart: an instrumentation that crashed on
            // `getUiAutomationWithRetry` and was restarted answers
            // /health perfectly while `getWindows()` returns the
            // SystemUI windows and nothing else. Every tree then looks
            // like an app with no accessibility nodes — which is how a
            // consumer spent several rounds driving by pixel, and how
            // this repository's own Android gate went red on Settings
            // right after a crashed runner.
            //
            // An application window is the thing to check for, because
            // there is always one: the launcher owns one on the home
            // screen. Only-SystemUI is not a state to report success on.
            // The screen first, for the same reason as on the path above:
            // only after a shade has been ruled out does "only system UI"
            // mean what the refusal below says it means.
            return confirm_android_ready(serial, port, opts);
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }

    Err(format!(
        "runner did not become healthy within {timeout_secs}s.{}\nLog tail:\n{}",
        instrumentation_ended_because(&std::fs::read_to_string(&log).unwrap_or_default())
            .map(|why| format!(" {why}"))
            .unwrap_or_default(),
        log_tail(&log)
    ))
}

fn judge_running_runner(
    serial: &str,
    port: u16,
    opts: &UpOptions,
    force: bool,
) -> Result<(bool, Result<(), String>), String> {
    let settled = match crate::android_bring_back::settle(serial, port, opts.app.as_deref(), false)
    {
        Ok(()) => true,
        Err(crate::android_bring_back::Unsettled::App(why)) => return Err(why),
        // Not the runner's doing, so neither its replacement nor
        // `--force` is offered: the window in front stays there.
        Err(crate::android_bring_back::Unsettled::Covered(why)) => {
            return Err(format!("port {port} answers /health, but {why}."));
        }
        Err(crate::android_bring_back::Unsettled::Screen(why)) if !force => {
            let locked = crate::android_screen_state::read(serial).keyguard_showing;
            return Err(crate::android_screen_state::unsettled_refusal(
                port, serial, &why, locked,
            ));
        }
        Err(crate::android_bring_back::Unsettled::Screen(why)) => {
            println!("[runner] {why}");
            println!("[runner] --force: replacing it");
            false
        }
    };
    let foreground = resumed_package(serial);
    // Retried rather than asked once, and the retry lives here
    // rather than inside the predicate: a window list that has
    // not caught up with an `am start` from a moment ago is not
    // a broken runner, it is a runner mid-update. What separates
    // the two is whether time fixes it. Three seconds of asking
    // is enough for a foreground switch to land and far short of
    // anything a dead accessibility connection recovers in —
    // without this the release gate's own `am start; runner up`
    // sequence was refused, which is the false positive this
    // predicate has to not have.
    // Only asked of a screen that settled: an unsettled one under
    // `--force` is already being replaced, and asking would say so
    // a second time.
    let mut verdict = if settled {
        runner_view_is_current(port, foreground.as_deref().unwrap_or(""))
    } else {
        Ok(())
    };
    let asking = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(3));
    loop {
        if verdict.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        let look = asking.look();
        verdict = runner_view_is_current(port, foreground.as_deref().unwrap_or(""));
        if asking.passed_by(look) {
            break;
        }
    }
    Ok((settled, verdict))
}

fn install_and_forward(serial: &str, apk: &Path, port: u16) -> Result<(), String> {
    println!("[runner] android device: {serial}");
    let install = adb(serial)
        .args(["install", "-r", "-t"])
        .arg(apk)
        .output()
        .map_err(|e| format!("adb install: {e}"))?;
    if !install.status.success() {
        return Err(format!(
            "adb install failed: {}",
            String::from_utf8_lossy(&install.stderr).trim()
        ));
    }

    // Host:device port forward. Re-running is harmless; adb replaces.
    //
    // The two sides are not the same number. Inside the device the
    // runner listens on a compiled-in 28080 (RunnerTest.PORT); `port`
    // is the host side the caller asked for. Forwarding tcp:port to
    // tcp:port was an identity map that only ever worked because every
    // Android caller in this repo passed 28080 — `--runner-port 22093`
    // forwarded to a device port nothing was listening on, and the wait
    // for /health then timed out with the runner running perfectly.
    let forward_argv = forward_argv(port);
    let fwd = adb(serial)
        .args(&forward_argv)
        .output()
        .map_err(|e| format!("adb forward: {e}"))?;
    if !fwd.status.success() {
        return Err(format!(
            "adb {} failed: {}",
            forward_argv.join(" "),
            String::from_utf8_lossy(&fwd.stderr).trim()
        ));
    }
    Ok(())
}

fn spawn_instrumentation(
    root: &Path,
    serial: &str,
    port: u16,
    opts: &UpOptions,
) -> Result<(std::process::Child, PathBuf), String> {
    let log_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&log_dir).map_err(|e| format!("create {log_dir:?}: {e}"))?;
    let log = log_dir.join(format!("runner-{serial}.log"));
    let log_file = std::fs::File::create(&log).map_err(|e| format!("create {log:?}: {e}"))?;

    // `am instrument -w` blocks for the life of the server, so it is
    // spawned rather than awaited. Its stdout is the JUnit stream; the
    // useful signal is /health, not this log.
    let mut child = adb(serial)
        .args([
            "shell",
            "am",
            "instrument",
            "-w",
            "-e",
            "class",
            SERVER_ENTRY,
            &format!("{TEST_PACKAGE}/{TEST_RUNNER}"),
        ])
        .stdout(Stdio::from(
            log_file.try_clone().map_err(|e| e.to_string())?,
        ))
        .stderr(Stdio::from(log_file))
        .spawn()
        .map_err(|e| format!("adb shell am instrument: {e}"))?;
    let pid = child.id();
    record_or_abandon(serial, port, &mut child, opts.app.clone())?;

    println!(
        "runner starting: device={serial} port={port} pid={pid} — log: {}",
        log.display()
    );
    Ok((child, log))
}

fn confirm_android_ready(serial: &str, port: u16, opts: &UpOptions) -> Result<(), String> {
    match crate::android_bring_back::settle(serial, port, opts.app.as_deref(), opts.relaunch) {
        // Judged below, with the device's own account of the screen.
        Ok(())
        | Err(
            crate::android_bring_back::Unsettled::Screen(_)
            | crate::android_bring_back::Unsettled::Covered(_),
        ) => {}
        Err(crate::android_bring_back::Unsettled::App(why)) => return Err(why),
    }
    if let Err(NoApp { why, in_front }) = automation_sees_an_app(port) {
        let screen = crate::android_screen_state::ScreenState {
            in_front,
            ..crate::android_screen_state::read(serial)
        };
        return Err(crate::android_screen_state::no_app_refusal(
            port, serial, &why, screen,
        ));
    }
    println!("runner up: http://localhost:{port}/health = 200");
    Ok(())
}
