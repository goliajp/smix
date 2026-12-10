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

    let request = smix_capsule::bring_up::RunnerRequest::Apple {
        target: smix_capsule::runner::RunnerTarget::Simulator,
        bundle: opts.bundle,
        project: None,
        options: smix_capsule::runner::UpOptions {
            record_enabled: true,
            attach_without_relaunch: opts.no_launch,
            ..Default::default()
        },
    };
    let mut rollback_token = None;
    let runner = smix_capsule::bring_up::bring_up(
        crate::host::host(),
        opts.root,
        opts.udid,
        opts.runner_port,
        request,
        |_| std::future::ready(start_capture(&opts, mode).map(|token| rollback_token = token)),
    )
    .await;
    if let Err(error) = runner.map_err(|e| e.to_string()) {
        if let Some(token) = rollback_token {
            let url = format!("{}/api/capture/rollback", opts.capture_endpoint);
            let body = serde_json::json!({ "udid": opts.udid, "token": token });
            if let Err(cleanup) = post_json(&url, &body.to_string()) {
                return Err(format!(
                    "{error}\ncapture rollback for {}: {cleanup}",
                    opts.udid
                ));
            }
        }
        return Err(error);
    }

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
    write_state(opts.root, opts.udid, &state).map_err(|error| error.to_string())?;
    Ok(())
}

fn start_capture(opts: &UpOptions<'_>, mode: CapsuleMode) -> Result<Option<String>, String> {
    // 3. Capture start. Skipped when --no-capture (releases the
    // simctl io recordVideo lock for in-scenario recording segments).
    let mut rollback_token = None;
    if !opts.no_capture {
        let capture_start_url = format!("{}/api/capture/start", opts.capture_endpoint);
        let body = format!("{{\"udid\":\"{}\"}}", opts.udid);
        let response = post_json(&capture_start_url, &body).map_err(|e| {
            format!(
                "capsule up: capture start failed: {e}\n\
                 tried {} — {CAPTURE_HINT}",
                opts.capture_endpoint
            )
        })?;
        // Older capture servers have no conditional rollback.
        match serde_json::from_str::<serde_json::Value>(&response) {
            Ok(reply) => rollback_token = reply["rollbackToken"].as_str().map(str::to_owned),
            Err(error) => eprintln!(
                "capsule up: capture accepted but its rollback token could not be read: {error}"
            ),
        }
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

    Ok(rollback_token)
}
