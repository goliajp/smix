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

/// The devices whose ledger a second sweep would still settle: step 1's
/// question, asked after the sweep. One whose holder is another live
/// process was left alone on purpose and is not counted.
pub(crate) fn left_open() -> Result<Vec<String>, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    let mine = std::process::id();
    Ok(read_books(&leases, Vec::new())?
        .into_iter()
        .filter(|(_, facts)| match facts {
            Err(_) => true,
            Ok(facts) => facts.existing.as_ref().is_some_and(|held| {
                let alive = held.holder.pid_exists && held.holder.identity_matches;
                !(alive && held.lease.holder.pid != mine)
            }),
        })
        .map(|(id, _)| id)
        .collect())
}

/// The action for one registered device before any platform shutdown or ledger write.
#[derive(Debug, PartialEq, Eq)]
enum Shutdown {
    AlreadyOff,
    Stop,
    Leave(String),
    CannotInspect(String),
}

fn shutdown_for(
    alias: &str,
    id: &str,
    running: Result<bool, &str>,
    verdict: &Teardown,
) -> Shutdown {
    match running {
        Ok(false) => Shutdown::AlreadyOff,
        Err(why) => Shutdown::CannotInspect(format!(
            "{alias} ({id}) left alone: adb could not say whether it is running: {why}"
        )),
        Ok(true) => match verdict {
            Teardown::Proceed => Shutdown::Stop,
            Teardown::NotOurs => {
                Shutdown::Leave(format!("  {alias} ({id}) is up but not ours — left alone"))
            }
            Teardown::OursButHeld { pid } => Shutdown::Leave(format!(
                "  {alias} ({id}) is ours by boot row but pid {pid} is alive on it — left alone"
            )),
            Teardown::Unreadable(why) => {
                Shutdown::Leave(format!("  {alias} ({id}) left alone: {why}"))
            }
        },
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
                running_emulators
                    .as_ref()
                    .map(|up| up.contains(&sim.udid))
                    .map_err(String::as_str)
            } else {
                Ok(devices
                    .iter()
                    .any(|d| d.udid.eq_ignore_ascii_case(&sim.udid) && d.state == "Booted"))
            };
            match shutdown_for(alias, &sim.udid, booted, &verdicts[sim.udid.as_str()]) {
                Shutdown::Stop => {}
                Shutdown::AlreadyOff => continue,
                Shutdown::Leave(line) => {
                    println!("{line}");
                    continue;
                }
                Shutdown::CannotInspect(why) => {
                    problems.push(why);
                    continue;
                }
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

#[cfg(test)]
mod c9_shutdown {
    use super::*;

    #[test]
    fn only_a_running_device_we_booted_and_nobody_holds_is_stopped() {
        let decide = |up, verdict| shutdown_for("alias", "serial", up, &verdict);
        assert_eq!(decide(Ok(true), Teardown::Proceed), Shutdown::Stop);
        assert_eq!(decide(Ok(false), Teardown::Proceed), Shutdown::AlreadyOff);
        for (verdict, detail) in [
            (Teardown::NotOurs, "not ours"),
            (Teardown::OursButHeld { pid: 42 }, "pid 42"),
            (
                Teardown::Unreadable("broken ledger".into()),
                "broken ledger",
            ),
        ] {
            assert!(
                matches!(decide(Ok(true), verdict), Shutdown::Leave(s) if s.contains(detail) && s.contains("alias (serial)"))
            );
        }
        assert!(
            matches!(decide(Err("offline"), Teardown::Proceed), Shutdown::CannotInspect(s) if s.contains("offline"))
        );
    }
}
