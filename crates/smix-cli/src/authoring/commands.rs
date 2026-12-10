use super::*;
use crate::outcome::changes;
use crate::runner_target::acted_on;

// -------------------- CLI dispatch surface ------------------------------

/// The device a command reached through the runner on `port`: the one the
/// command line named, else the one this machine's ledger records on that
/// port, else none.
fn acted_through(port: u16) -> Option<crate::outcome::Device> {
    acted_on().or_else(|| crate::cmd::host_read_back::device_on(port))
}

/// Dispatch `smix authoring <action>`.
pub async fn cmd_suggest(port: u16, partial: String) -> Result<ExitCode, CliError> {
    let tree_json = act::fetch_tree_json(port)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    let tree: A11yNode = serde_json::from_value(tree_json)
        .map_err(|e| CliError::Other(format!("parse tree: {e}")))?;
    let candidates = suggest_selectors(&tree, &partial);
    if crate::outcome::json() {
        let suggestions: Vec<serde_json::Value> = candidates
            .iter()
            .take(50)
            .map(|c| {
                serde_json::json!({
                    "selector": c.spec,
                    "role": c.role,
                    "bounds": {
                        "x": c.bounds.0, "y": c.bounds.1,
                        "width": c.bounds.2, "height": c.bounds.3,
                    },
                })
            })
            .collect();
        crate::outcome::print_read(
            true,
            &crate::outcome::fields!({ "suggestions": suggestions }),
        );
    }
    // a search that found nothing has answered: the list is empty
    if candidates.is_empty() {
        eprintln!("no candidates found for `{partial}`");
        return Ok(ExitCode::SUCCESS);
    }
    for c in candidates.iter().take(50) {
        println!(
            "  - {}  (role={}, bounds=({:.0},{:.0},{:.0}x{:.0}))",
            c.spec, c.role, c.bounds.0, c.bounds.1, c.bounds.2, c.bounds.3
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub async fn cmd_diff_tree(port: u16, baseline: PathBuf) -> Result<ExitCode, CliError> {
    let base_bytes =
        std::fs::read(&baseline).map_err(|e| CliError::Other(format!("read baseline: {e}")))?;
    let base: A11yNode = serde_json::from_slice(&base_bytes)
        .map_err(|e| CliError::Other(format!("parse baseline: {e}")))?;
    let curr_json = act::fetch_tree_json(port)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    let curr: A11yNode = serde_json::from_value(curr_json)
        .map_err(|e| CliError::Other(format!("parse current tree: {e}")))?;
    let diff = diff_a11y_trees(&base, &curr);
    if crate::outcome::json() {
        let differences: Vec<serde_json::Value> = diff
            .missing
            .iter()
            .map(|m| serde_json::json!({ "kind": "missing", "key": m }))
            .chain(
                diff.extra
                    .iter()
                    .map(|e| serde_json::json!({ "kind": "extra", "key": e })),
            )
            .chain(diff.drifted.iter().map(|d| {
                serde_json::json!({
                    "kind": "drift", "key": d.key,
                    "baseline": d.baseline, "current": d.current,
                })
            }))
            .collect();
        let differences = crate::outcome::fields!({ "differences": differences });
        if diff.is_clean() {
            crate::outcome::print_read(true, &differences);
        } else {
            // the screen was checked against the baseline given and does
            // not match it: the app's, as an assertion that does not hold
            // and a screenshot that does not match its baseline are
            let code = smix_error::FailureCode::AssertionFailed;
            let said = format!(
                "the tree differs from the baseline {}: {} missing, {} extra, {} drifted",
                baseline.display(),
                diff.missing.len(),
                diff.extra.len(),
                diff.drifted.len()
            );
            crate::outcome::Failure::said(smix_error::Cause::App, code, said)
                .with(differences)
                .print();
        }
    }
    if diff.is_clean() {
        println!("tree: clean (no missing / extra / drifted)");
        Ok(ExitCode::SUCCESS)
    } else {
        for m in &diff.missing {
            println!("  MISSING: {m}");
        }
        for e in &diff.extra {
            println!("  EXTRA: {e}");
        }
        for d in &diff.drifted {
            println!("  DRIFT: {} \"{}\" → \"{}\"", d.key, d.baseline, d.current);
        }
        Ok(ExitCode::from(1))
    }
}

/// Session recording: capture periodic tree
/// snapshots + emit a yaml scaffold that captures a11y drift over
/// time. Minimal impl: sample at `interval_ms`, write per-sample
/// tree JSONs, emit a yaml with `- assertVisible` steps per stable
/// visible element. Full XCUITest tap-event recording would need
/// runner-side event capture; this session captures enough for
/// authoring iteration.
pub async fn cmd_sample_tree(
    port: u16,
    duration: std::time::Duration,
    interval_ms: u64,
    output: PathBuf,
    app_id: Option<String>,
) -> Result<ExitCode, CliError> {
    let end = std::time::Instant::now() + duration;
    let mut samples: Vec<A11yNode> = Vec::new();
    while std::time::Instant::now() < end {
        let tree_json = act::fetch_tree_json(port)
            .await
            .map_err(|e| CliError::Other(e.to_string()))?;
        let tree: A11yNode = serde_json::from_value(tree_json)
            .map_err(|e| CliError::Other(format!("parse: {e}")))?;
        samples.push(tree);
        tokio::time::sleep(std::time::Duration::from_millis(interval_ms)).await;
    }
    // Generate yaml scaffold from stable IDs across samples.
    let mut stable_ids: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let n_samples = samples.len();
    for s in &samples {
        let mut seen = std::collections::BTreeSet::new();
        // Children only: the root of the tree is the application element,
        // and `assertVisible` on it is not a test of anything the app
        // does. It also does not pass — the resolver judges visibility by
        // geometry, and the application element reports none — so every
        // recording carried one step that could not run.
        for child in &s.children {
            walk_tree(child, &mut |node| {
                if let Some(id) = &node.identifier
                    && seen.insert(id.clone())
                {
                    *stable_ids.entry(id.clone()).or_insert(0) += 1;
                }
            });
        }
    }
    let mut yaml = String::new();
    yaml.push_str("# auto-generated session recording\n");
    // Without an app id the scaffold names a placeholder, and a flow that
    // names an app that does not exist fails at its first step — so what
    // came out of a recording could not be run back without an edit.
    match &app_id {
        Some(id) => yaml.push_str(&format!("appId: {id}\n")),
        None => yaml.push_str("appId: com.example    # update to your app\n"),
    }
    yaml.push_str("---\n");
    for (id, count) in &stable_ids {
        if *count >= n_samples * 3 / 4 {
            yaml.push_str(&format!("- assertVisible:\n    id: {id}\n"));
        }
    }
    std::fs::write(&output, yaml)
        .map_err(|e| CliError::Other(format!("write {}: {e}", output.display())))?;
    eprintln!(
        "took {n_samples} samples over {} ms; wrote yaml scaffold to {}",
        duration.as_millis(),
        output.display()
    );
    changes::AUTHORING_SAMPLE_TREE
        .done(acted_through(port))
        .print();
    Ok(ExitCode::SUCCESS)
}

pub async fn cmd_capture_tree(port: u16, out: PathBuf) -> Result<ExitCode, CliError> {
    let tree_json = act::fetch_tree_json(port)
        .await
        .map_err(|e| CliError::Other(e.to_string()))?;
    let bytes = serde_json::to_vec_pretty(&tree_json)
        .map_err(|e| CliError::Other(format!("serialize: {e}")))?;
    std::fs::write(&out, &bytes)
        .map_err(|e| CliError::Other(format!("write {}: {e}", out.display())))?;
    eprintln!("captured a11y tree: {}", out.display());
    changes::AUTHORING_CAPTURE_TREE
        .done(acted_through(port))
        .print();
    Ok(ExitCode::SUCCESS)
}

// ---- record -> generate glue (v2.10-C4) ------------------------------
//
// The single host-side path from recorded IRAction to a flow file. Every
// capture leg (iOS RecordingApp, Android /record, web mapDomEvents) produces
// the same IRAction JSON; this feeds it to the one platform-neutral generator
// stone (`smix-recorder`), so a recording from any platform becomes a flow.

/// Output format for `smix authoring generate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum GenFormat {
    Maestro,
    Rust,
}

/// Deserialize recorded `Vec<IRAction>` JSON and generate a flow. Pure — the
/// single source of generation is the `smix-recorder` stone.
pub fn generate_actions_json(
    input: &[u8],
    format: GenFormat,
    app_id: &str,
    test_fn_name: &str,
) -> Result<String, CliError> {
    let actions: Vec<smix_recorder::IRAction> = serde_json::from_slice(input)
        .map_err(|e| CliError::Other(format!("parse IRAction JSON: {e}")))?;
    match format {
        GenFormat::Maestro => smix_recorder::generate_maestro_yaml(&actions, app_id)
            .map_err(|e| CliError::Other(format!("generate maestro: {e}"))),
        GenFormat::Rust => smix_recorder::generate_rust(&actions, test_fn_name, app_id)
            .map_err(|e| CliError::Other(format!("generate rust: {e}"))),
    }
}

/// `smix authoring generate` — read recorded IRAction JSON and write a flow.
pub async fn cmd_generate(
    input: PathBuf,
    format: GenFormat,
    output: PathBuf,
    app_id: String,
    test_fn_name: String,
) -> Result<ExitCode, CliError> {
    let bytes = std::fs::read(&input)
        .map_err(|e| CliError::Other(format!("read {}: {e}", input.display())))?;
    let out = generate_actions_json(&bytes, format, &app_id, &test_fn_name)?;
    std::fs::write(&output, &out)
        .map_err(|e| CliError::Other(format!("write {}: {e}", output.display())))?;
    println!("wrote {}", output.display());
    changes::AUTHORING_GENERATE.done(None).print();
    Ok(ExitCode::SUCCESS)
}

/// `smix authoring propose` — device-free wire over `propose_and_amend`: read
/// a failed flow + its on-disk bundle, ask the local `claude` to propose
/// edits, write the amended flow yaml. Producing the bundle (running the flow
/// on a device) is the caller's step, not this one.
pub async fn cmd_propose(
    flow: PathBuf,
    bundle: PathBuf,
    output: PathBuf,
) -> Result<ExitCode, CliError> {
    let cfg = smix_authoring_propose::AiTierConfig::default();
    let yaml = smix_authoring_propose::propose_and_amend(&flow, &bundle, &cfg)
        .await
        .map_err(|e| CliError::Other(format!("propose: {e:?}")))?;
    std::fs::write(&output, &yaml)
        .map_err(|e| CliError::Other(format!("write {}: {e}", output.display())))?;
    println!("wrote {}", output.display());
    changes::AUTHORING_PROPOSE.done(None).print();
    Ok(ExitCode::SUCCESS)
}

/// `smix authoring capture-taps` — capture a live session on a runner and generate
/// a flow. Starts the capture, waits `duration` while the operator drives
/// the app, stops and drains the IRAction the capture leg emitted, and feeds it
/// to the same generate glue. Android today (the Android runner emits IRAction);
/// iOS live-user-capture -> generate is a v2.11+ follow-on (its /record emits
/// RecordedEvent, which carries no action intent).
pub async fn cmd_capture_taps(
    port: u16,
    duration: std::time::Duration,
    format: GenFormat,
    output: PathBuf,
    app_id: String,
    test_fn_name: String,
) -> Result<ExitCode, CliError> {
    let client = crate::runner_target::runner_client(port);
    client
        .start_record()
        .await
        .map_err(|e| CliError::runner(&e, format!("record start: {e}")))?;
    println!(
        "capturing for {} ms on port {port} — drive the app now…",
        duration.as_millis()
    );
    tokio::time::sleep(duration).await;
    let events = client
        .stop_record_actions()
        .await
        .map_err(|e| CliError::runner(&e, format!("record stop: {e}")))?;
    let json = serde_json::to_vec(&events)
        .map_err(|e| CliError::Other(format!("serialize events: {e}")))?;
    let out = generate_actions_json(&json, format, &app_id, &test_fn_name)?;
    std::fs::write(&output, &out)
        .map_err(|e| CliError::Other(format!("write {}: {e}", output.display())))?;
    println!(
        "recorded {} action(s); wrote {}",
        events.len(),
        output.display()
    );
    changes::AUTHORING_CAPTURE_TAPS
        .done(acted_through(port))
        .print();
    Ok(ExitCode::SUCCESS)
}
