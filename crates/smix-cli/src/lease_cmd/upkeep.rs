use super::*;

/// `smix lease migrate`: the ledgers and the registry are two books, and
/// what stops one says nothing about the other. Both halves run and each
/// reports; the command fails when either did, with that half's reason.
pub(super) fn migrate_both(
    leases: &LeaseDir,
    from: &[PathBuf],
    dry_run: bool,
) -> Result<(), crate::CliError> {
    let ledgers = migrate(leases, from, dry_run);
    let registry = crate::registry_migrate::migrate(from, dry_run);
    one_failure_of(ledgers, registry)
}

/// The failure of whichever halves failed, each under its own name.
fn one_failure_of(
    ledgers: Result<(), crate::CliError>,
    registry: Result<(), crate::CliError>,
) -> Result<(), crate::CliError> {
    let failed: Vec<String> = [("the ledgers", ledgers), ("the registry", registry)]
        .into_iter()
        .filter_map(|(half, result)| result.err().map(|e| format!("{half}: {e}")))
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(crate::CliError::Other(failed.join("\n")))
    }
}

/// Fold per-checkout ledgers into this machine's.
fn migrate(leases: &LeaseDir, from: &[PathBuf], dry_run: bool) -> Result<(), crate::CliError> {
    let sources: Vec<PathBuf> = if from.is_empty() {
        std::env::current_dir()
            .ok()
            .and_then(|cwd| checkout_lease_dir(&cwd))
            .into_iter()
            .collect()
    } else {
        from.iter()
            .map(|p| crate::registry_migrate::checkout_smix(p).join("leases"))
            .collect()
    };
    if sources.is_empty() {
        println!("nothing to migrate — no checkout ledgers found. Name them with --from <dir>.");
        return Ok(());
    }
    let mut moved = 0usize;
    let mut refused = 0usize;
    for src in &sources {
        let src_dir = CheckoutLedgers::at(src.clone());
        let ids = src_dir.device_ids().map_err(to_cli_error)?;
        if ids.is_empty() {
            println!("  {} held no ledgers", src.display());
            continue;
        }
        for id in ids {
            let Ok(Some(incoming)) = src_dir.read(&id) else {
                eprintln!("  {}/{id}: unreadable, left where it is", src.display());
                continue;
            };
            match store::read(leases, &id) {
                Ok(None) => {
                    // The only branch that differs between a rehearsal
                    // and the real thing. Everything above — which
                    // sources, which ids, which of the three verdicts —
                    // is one path, so what the rehearsal reports is what
                    // the run would do rather than a second opinion
                    // about it.
                    if !dry_run {
                        store::write(leases, &incoming).map_err(to_cli_error)?;
                    }
                    println!("  + {id} from {}", src.display());
                    moved += 1;
                }
                Ok(Some(existing)) if existing.holder.pid == incoming.holder.pid => {
                    println!("  = {id} already here");
                }
                // Two books, two holders, one device. Nothing here can
                // tell which session is the real one, and picking would
                // hand somebody's device to somebody else. Named, and
                // left for a person.
                Ok(Some(existing)) => {
                    eprintln!(
                        "  ! {id}: this machine already has a ledger held by pid {}, \
                         and {} has one held by pid {}. Settle one of them \
                         (`smix lease status --device {id}`) and run this again.",
                        existing.holder.pid,
                        src.display(),
                        incoming.holder.pid
                    );
                    refused += 1;
                }
                Err(e) => return Err(to_cli_error(e)),
            }
        }
    }
    if dry_run {
        println!("{moved} ledger(s) would move into {leases}; nothing was written");
    } else {
        println!("{moved} ledger(s) now in {leases}");
    }
    if refused > 0 {
        return Err(crate::CliError::Other(format!(
            "{refused} device(s) had a ledger in two places and were left alone"
        )));
    }
    if !dry_run {
        // The sources stay. Somebody unsure whether this worked has to
        // be able to run it again, and a migration that deletes what it
        // just copied cannot be run twice.
        println!("the source ledgers are untouched");
    }
    Ok(())
}

/// The checkout's own ledger directory, if it has one.
pub(super) fn checkout_lease_dir(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        let candidate = d.join(".smix").join("leases");
        if candidate.is_dir() {
            return Some(candidate);
        }
        dir = d.parent();
    }
    None
}

/// Delete ledgers that no longer describe anything.
pub(super) async fn prune(
    leases: &LeaseDir,
    dry_run: bool,
    only: Option<&str>,
) -> Result<(), crate::CliError> {
    let ids: Vec<String> = match only {
        Some(device) => {
            let id = crate::resolve_device(device)?;
            if !leases.device_ids().map_err(to_cli_error)?.contains(&id) {
                println!("{id}: no ledger — nothing to prune");
                return Ok(());
            }
            vec![id]
        }
        None => leases.device_ids().map_err(to_cli_error)?,
    };
    if ids.is_empty() {
        println!("no device ledgers under {leases}");
        return Ok(());
    }
    // The same question `lease history` is kept by, asked the same way:
    // one judgement of whether a device is here. The old one asked
    // simctl and nothing else, so an emulator — which simctl has never
    // heard of — was "cannot tell whether it is still on" for ever,
    // although adb could say.
    let live = crate::departures::ask_what_is_here(&ids).await;
    let mut gone = 0usize;
    let mut rows_gone = 0usize;
    for id in ids {
        let facts = store::collect_facts(leases, &id).map_err(to_cli_error)?;
        let Some(held) = &facts.existing else {
            println!("  {id}: empty ledger — removing");
            if !dry_run {
                store::remove(leases, &id).map_err(to_cli_error)?;
            }
            gone += 1;
            continue;
        };
        // One place decides, and it is pure. Judging and doing I/O in
        // the same breath is what made the old rule untestable and let
        // `--help` describe a check the code never performed.
        let ended = ended_runner_rows(&id, held);
        let on = is_on(&smix_lease::vanish::presence(&held.lease, &live));
        if let smix_lease::PruneVerdict::Keep(why) = smix_lease::prune_verdict(held, on) {
            println!("  {id}: {why} — kept");
            if ended > 0 && !dry_run {
                store::drop_resource_kind(leases, &id, &android_runner_sample(&id))
                    .map_err(to_cli_error)?;
            }
            rows_gone += ended;
            continue;
        }
        println!(
            "  {id}: holder pid {} is gone and nothing it opened is still running — removing",
            held.lease.holder.pid
        );
        if !dry_run {
            store::remove(leases, &id).map_err(to_cli_error)?;
        }
        gone += 1;
        rows_gone += ended;
    }
    if dry_run {
        println!("{gone} ledger(s) would be removed");
        println!("{rows_gone} runner row(s) would be removed");
    } else {
        println!("{gone} ledger(s) removed");
        println!("{rows_gone} runner row(s) removed");
    }
    Ok(())
}

/// Any Android runner row: `drop_resource_kind` matches by kind.
fn android_runner_sample(id: &str) -> smix_lease::Resource {
    smix_lease::Resource::AndroidRunner {
        port: 0,
        serial: id.to_string(),
        proc: store::identify_self(),
        bundle: None,
    }
}

/// How many of this ledger's Android runner rows record a process that has
/// ended, each said as it is counted. An Android runner has no listener to
/// find, so the recorded pid and start time are the evidence; one the
/// process table could not answer for is kept. A ledger whose holder is
/// alive is its holder's to write, and its rows are kept and said.
fn ended_runner_rows(id: &str, held: &smix_lease::Held) -> usize {
    let holder_alive = held.holder.pid_exists && held.holder.identity_matches;
    let mut ended = 0usize;
    for r in held.lease.known_resources() {
        let smix_lease::Resource::AndroidRunner { port, proc, .. } = r else {
            continue;
        };
        let row = format!(
            "  {id}: runner row on :{port} — recorded process pid {}",
            proc.pid
        );
        match smix_lease::holder::probe_checked(proc) {
            Ok(p) if p.pid_exists && p.identity_matches => {}
            Ok(_) if holder_alive => println!(
                "{row} has ended, and the ledger's holder pid {} is alive — kept",
                held.lease.holder.pid
            ),
            Ok(_) => {
                println!("{row} has ended — removing");
                ended += 1;
            }
            Err(e) => println!("{row} could not be checked ({}) — kept", e.0),
        }
    }
    ended
}
