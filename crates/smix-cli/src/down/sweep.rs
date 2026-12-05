use super::*;

pub(super) fn sweep_recorders(reg: &Option<SimRegistry>, verdicts: &HashMap<&str, Teardown>) {
    println!("=== 4. orphan recorders / motion loops (registered UDIDs only) ===");
    // Other projects run recordVideo / app-cycling loops on their own sims
    // too — a bare pattern would kill theirs. Scope by registered UDID.
    if let Some(reg) = &reg {
        let sweep = sweep_targets(reg.sims().iter().map(|(alias, sim)| {
            (
                alias.as_str(),
                sim.udid.as_str(),
                &verdicts[sim.udid.as_str()],
            )
        }));
        for line in &sweep.left_alone {
            println!("  {line}");
        }
        // already on the failure list from step 1, with how to check it
        for line in &sweep.unreadable {
            eprintln!("  {line}");
        }
        for sim in reg
            .sims()
            .values()
            .filter(|s| sweep.targets.contains(&s.udid))
        {
            pkill(
                "-INT",
                &format!("simctl io.*{}.*recordVideo", sim.udid),
                &format!("recordVideo ({})", sim.device_name),
            );
            pkill(
                "-TERM",
                &format!("simctl launch.*{}.*com.apple.Preferences", sim.udid),
                &format!("motion loop ({})", sim.device_name),
            );
        }
    }
}

#[expect(clippy::needless_borrow, reason = "body kept as it was in run")]
pub(super) async fn shutdown_registered(
    reg: &Option<SimRegistry>,
    verdicts: &HashMap<&str, Teardown>,
    leases: &smix_lease::store::LeaseDir,
    problems: &mut Vec<String>,
    smix_dir: &Path,
) -> Result<(), String> {
    println!("=== 5. shutdown registered sims (per-UDID) ===");
    if let Some(reg) = &reg {
        let simctl = SimctlClient::new();
        let devices = simctl.list_devices().await.map_err(|e| e.to_string())?;
        // emulators are not in simctl's list: the ownership rule is the same
        // for both, only "is it running" and the verb that stops it differ
        let adb = smix_adb::AdbClient::new();
        let running_emulators =
            crate::teardown_gate::running_emulators(adb.devices().await.map_err(|e| e.to_string()));
        for (alias, sim) in reg.sims() {
            let is_emulator = sim.kind == smix_simctl::registry::DeviceKind::Emulator;
            let booted = if is_emulator {
                match &running_emulators {
                    Ok(up) => up.contains(&sim.udid),
                    Err(why) => {
                        problems.push(format!("{alias} ({}) left alone: adb could not say whether it is running: {why}", sim.udid));
                        continue;
                    }
                }
            } else {
                devices
                    .iter()
                    .any(|d| d.udid.eq_ignore_ascii_case(&sim.udid) && d.state == "Booted")
            };
            if !booted {
                continue;
            }
            // Only devices this workspace booted, and nobody is on now.
            //
            // Being in the registry means "smix knows how to address
            // it", not "smix may turn it off": a developer running `expo
            // start` against a registered simulator lost it to a
            // teardown of somebody else's work.
            match &verdicts[sim.udid.as_str()] {
                Teardown::NotOurs => {
                    println!("  {alias} ({}) is up but not ours — left alone", sim.udid);
                    continue;
                }
                Teardown::OursButHeld { pid } => {
                    println!(
                        "  {alias} ({}) is ours by boot row but pid {pid} is alive on it — left alone",
                        sim.udid
                    );
                    continue;
                }
                Teardown::Unreadable(why) => {
                    println!("  {alias} ({}) left alone: {why}", sim.udid);
                    continue;
                }
                Teardown::Proceed => {}
            }
            if is_emulator {
                adb.stop_emulator(&sim.udid)
                    .await
                    .map_err(|e| format!("shutdown {alias} ({}): {e}", sim.udid))?;
            } else {
                simctl
                    .shutdown(&sim.udid)
                    .await
                    .map_err(|e| format!("shutdown {alias} ({}): {e}", sim.udid))?;
            }
            // Once it is off, nobody owes it a shutdown. Leaving the
            // boot row behind would have the next teardown shut down
            // a device this workspace never turned on — and would
            // keep a ledger file alive with nothing left in it worth
            // acting on.
            if let Err(e) = smix_lease::store::drop_resource_kind(
                &leases,
                &sim.udid,
                &smix_lease::Resource::Booted { by_us: true },
            ) {
                eprintln!("  {}: boot row not cleared: {e}", sim.udid);
            }
            crate::sim_shutdown::end_the_keeper(&sim.udid);
            println!("  shutdown {alias} ({})", sim.udid);
        }
    } else {
        println!(
            "  no registry at {} — skipping sim shutdown",
            smix_dir.display()
        );
    }
    Ok(())
}

#[expect(clippy::needless_borrow, reason = "body kept as it was in run")]
pub(super) fn residue_report(
    reg: &Option<SimRegistry>,
    books: &Books,
    problems: &mut Vec<String>,
) -> Result<(), String> {
    println!("=== 6. residue report ===");
    let mut patterns = vec!["xcodebuild.*Smix|smix-server|smix/web.*vite".to_string()];
    if let Some(reg) = &reg {
        for sim in reg.sims().values() {
            patterns.push(format!("simctl io.*{}.*recordVideo", sim.udid));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for p in &patterns {
        let out = smix_lease::query::query(std::process::Command::new("pgrep").args(["-fl", p]))
            .map_err(|e| format!("pgrep: {e}"))?;
        lines.extend(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string),
        );
    }
    let mut residue = String::new();
    let known: std::collections::HashSet<String> = books.keys().cloned().collect();
    match held_by_others(&books) {
        Ok(held) => {
            for r in classify_residue(&lines, &held, &known) {
                match r {
                    Residue::Ours(line) => {
                        residue.push_str(&line);
                        residue.push('\n');
                    }
                    Residue::Held { line, device, pid } => {
                        println!("  not this sweep's: {device} is held by live pid {pid} — {line}");
                    }
                    Residue::Elsewhere { line, device } => {
                        println!("  not this sweep's: {device} is in none of its books — {line}");
                    }
                }
            }
        }
        // whose these are cannot be told while some holder is unreadable;
        // the unreadable ledgers are already on the failure list
        Err(_) => {
            for line in &lines {
                println!("  not classified: {line}");
            }
        }
    }
    if !residue.is_empty() {
        problems.push(format!("STILL RUNNING (inspect manually):\n{residue}"));
    }
    if !problems.is_empty() {
        return Err(format!(
            "smix down left {} thing(s) alone or unfinished:\n  {}",
            problems.len(),
            problems.join("\n  ")
        ));
    }
    println!("clean — no smix residual processes.");
    Ok(())
}
