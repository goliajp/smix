use super::*;

/// End-to-end `capsule up`: guard + boot + capture start + stream URL +
/// runner up (record mode) + state.json write. Each step fails fast to
/// stderr and skips the rest; state.json is written only on full success
/// (atomic write+rename) so a partial failure leaves no residue.
///
/// This is an async fn because embedding a `Builder::new_current_thread()
/// .block_on(...)` inside the `#[tokio::main]` runtime is a nested-runtime
/// error under tokio 1.x. The surface is async and `main` awaits it
/// directly rather than spinning up a new runtime in the cement layer.
pub async fn up(opts: UpOptions<'_>) -> Result<(), String> {
    let simctl = smix_simctl::SimctlClient::new();
    let devices = simctl.list_devices().await.unwrap_or_default();
    let name = devices
        .iter()
        .find(|d| d.udid.eq_ignore_ascii_case(opts.udid))
        .map_or("", |d| d.name.as_str());
    let name_is_unique = !name.is_empty() && devices.iter().filter(|d| d.name == name).count() == 1;
    let hub = crate::device_hub::probe(opts.udid, name, name_is_unique);
    let reason = on_screen_reason(simulator_app_running(), &hub);
    let on_screen = reason.is_some();
    let (mode, warning) =
        decide_mode(reason.as_deref(), opts.soft, opts.require_hard).map_err(|e| e.hint)?;
    if let Some(w) = warning {
        eprintln!("capsule up: {w}");
    }

    // 2. Boot sim. `boot_and_wait` returns once the sim is fully ready,
    // and answers the same whether it was already running — which is why
    // who turned it on is read before it.
    smix_capsule::bring_up::SimulatorBoot::admit(crate::host::host(), opts.udid)?
        .boot(&simctl)
        .await
        .map_err(|e| format!("simctl boot {}: {e}", opts.udid))?;

    // 3. Capture start. Skipped when --no-capture (releases the
    // simctl io recordVideo lock for in-scenario recording segments).
    if !opts.no_capture {
        let capture_start_url = format!("{}/api/capture/start", opts.capture_endpoint);
        let body = format!("{{\"udid\":\"{}\"}}", opts.udid);
        post_json(&capture_start_url, &body).map_err(|e| {
            format!(
                "capsule up: capture start failed: {e}\n\
                 tried {} — {CAPTURE_HINT}",
                opts.capture_endpoint
            )
        })?;
    }

    // 4. Print where the live stream is (or the skip-capture banner).
    // smix-server serves the HLS playlist under /streams; `/live` is a page
    // of the dashboard, not a path this server has.
    if opts.no_capture {
        println!(
            "capsule up: mode={mode:?} device={} no-capture (simctl io recordVideo lock free for in-scenario use)",
            opts.udid
        );
    } else {
        println!(
            "capsule up: mode={mode:?} device={} stream={}/streams/{}/index.m3u8",
            opts.udid, opts.capture_endpoint, opts.udid
        );
    }

    // 5. runner up with record=true. Uses runner-project cascade
    // (install-shipped ~/.local/share/smix/runner-sources/ios/<sources>/ or
    // repo-side swift-bridge/, whichever exists first). capsule callers don't override.
    smix_capsule::runner::up(
        opts.root,
        opts.udid,
        opts.runner_port,
        opts.bundle,
        None,
        smix_capsule::runner::UpOptions {
            record_enabled: true,
            attach_without_relaunch: opts.no_launch,
            ..Default::default()
        },
    )?;

    // 6. Record the capsule.
    let state = CapsuleState {
        mode,
        udid: opts.udid.to_string(),
        started_at: chrono::Utc::now().to_rfc3339(),
        runner_port: opts.runner_port,
        capture_endpoint: opts.capture_endpoint.to_string(),
        window_was_on_screen: on_screen,
        no_capture: opts.no_capture,
    };
    write_state(opts.root, opts.udid, &state)?;
    Ok(())
}
