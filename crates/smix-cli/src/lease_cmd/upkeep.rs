use super::*;

/// `smix lease migrate`: the ledgers and the registry are two books, and
/// what stops one says nothing about the other. Both halves run and each
/// reports; the command fails when either did, with that half's reason.
pub(super) fn migrate_both(
    leases: &LeaseDir,
    from: &[PathBuf],
    dry_run: bool,
) -> Result<(), crate::CliError> {
    let (mut moved, mut recorded) = (Vec::new(), Vec::new());
    let ledgers = migrate(leases, from, dry_run).map(|ids| moved = ids);
    let registry =
        crate::registry_migrate::migrate(from, dry_run).map(|aliases| recorded = aliases);
    one_failure_of(ledgers, registry)?;
    read_back::migrated(leases, dry_run, &moved, &recorded);
    Ok(())
}

/// The failure of whichever halves failed, each under its own name.
fn one_failure_of(
    ledgers: Result<(), crate::CliError>,
    registry: Result<(), crate::CliError>,
) -> Result<(), crate::CliError> {
    let failed: Vec<crate::error::FailedStep> = [
        ("ledgers", "the ledgers", ledgers),
        ("registry", "the registry", registry),
    ]
    .into_iter()
    .filter_map(|(step, half, result)| {
        result.err().map(|e| crate::error::FailedStep {
            step,
            cause: e.whose(),
            message: format!("{half}: {e}"),
        })
    })
    .collect();
    // two halves that failed for different parties are said under the
    // first one's, the half the sentence names first; each keeps its own
    // cause in the steps list
    match failed.first() {
        None => Ok(()),
        Some(first) => Err(crate::CliError::unjudged_unless(
            "a typed reason in the first failed half's error, which gave words only",
            crate::error::party(first.cause),
            failed
                .iter()
                .map(|s| s.message.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .with_steps(&failed)),
    }
}

/// Fold per-checkout ledgers into this machine's; the devices whose
/// ledger moved.
fn migrate(
    leases: &LeaseDir,
    from: &[PathBuf],
    dry_run: bool,
) -> Result<Vec<String>, crate::CliError> {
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
        return Ok(Vec::new());
    }
    let mut moved = Vec::new();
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
                    moved.push(id);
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
    let count = moved.len();
    if dry_run {
        println!("{count} ledger(s) would move into {leases}; nothing was written");
    } else {
        println!("{count} ledger(s) now in {leases}");
    }
    if refused > 0 {
        return Err(crate::CliError::host(format!(
            "{refused} device(s) had a ledger in two places and were left alone"
        )));
    }
    if !dry_run {
        // The sources stay. Somebody unsure whether this worked has to
        // be able to run it again, and a migration that deletes what it
        // just copied cannot be run twice.
        println!("the source ledgers are untouched");
    }
    Ok(moved)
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
) -> Result<read_back::Pruned, crate::CliError> {
    let mut pruned = read_back::Pruned::default();
    let ids: Vec<String> = match only {
        Some(device) => {
            let id = crate::resolve_device(device)?;
            pruned.only = Some(id.clone());
            if !leases.device_ids().map_err(to_cli_error)?.contains(&id) {
                println!("{id}: no ledger — nothing to prune");
                return Ok(pruned);
            }
            vec![id]
        }
        None => leases.device_ids().map_err(to_cli_error)?,
    };
    if ids.is_empty() {
        println!("no device ledgers under {leases}");
        return Ok(pruned);
    }
    // The same question `lease history` is kept by, asked the same way:
    // one judgement of whether a device is here. The old one asked
    // simctl and nothing else, so an emulator — which simctl has never
    // heard of — was "cannot tell whether it is still on" for ever,
    // although adb could say.
    // a simulator list that failed was said when the ledgers were compared,
    // before this verb began
    let (live, _) = crate::departures::ask_what_is_here(&ids).await;
    let mut gone = 0usize;
    let mut rows_gone = 0usize;
    for id in ids {
        let facts = store::collect_facts(leases, &id).map_err(to_cli_error)?;
        let Some(held) = &facts.existing else {
            println!("  {id}: empty ledger — removing");
            if !dry_run {
                smix_capsule::runner::forget_device(leases, &id).map_err(to_cli_error)?;
                pruned.ledgers.push(id);
            }
            gone += 1;
            continue;
        };
        // One place decides, and it is pure. Judging and doing I/O in
        // the same breath is what made the old rule untestable and let
        // `--help` describe a check the code never performed.
        let judged = runner_rows(held, smix_lease::holder::probe_checked);
        for row in &judged {
            println!("  {id}: {}", row.said(held.lease.holder.pid));
        }
        let ended = ended_of(&judged);
        let on = is_on(&smix_lease::vanish::presence(&held.lease, &live));
        if let smix_lease::PruneVerdict::Keep(why) = smix_lease::prune_verdict(held, on) {
            println!("  {id}: {why} — kept");
            rows_gone += if dry_run || ended.is_empty() {
                ended.len()
            } else {
                pruned.rows_from.push(id.clone());
                drop_ended(leases, &id, &ended)?
            };
            continue;
        }
        println!(
            "  {id}: holder pid {} is gone and nothing it opened is still running — removing",
            held.lease.holder.pid
        );
        if !dry_run {
            smix_capsule::runner::forget_device(leases, &id).map_err(to_cli_error)?;
            pruned.ledgers.push(id);
        }
        gone += 1;
        rows_gone += ended.len();
    }
    if dry_run {
        println!("{gone} ledger(s) would be removed");
        println!("{rows_gone} runner row(s) would be removed");
    } else {
        println!("{gone} ledger(s) removed");
        println!("{rows_gone} runner row(s) removed");
    }
    Ok(pruned)
}

#[cfg(test)]
mod tests {
    use super::one_failure_of;
    use smix_error::Cause;

    #[test]
    fn a_migration_that_failed_keeps_whose_failure_it_was() {
        let unread = || crate::CliError::host("devices.json: not JSON");
        let typo = || crate::CliError::said(Cause::Flow, "no such book");
        let one = one_failure_of(Ok(()), Err(unread())).expect_err("one half failed");
        assert_eq!(one.whose(), Cause::Host);
        assert_eq!(one.to_string(), "the registry: devices.json: not JSON");
        let both = one_failure_of(Err(typo()), Err(unread())).expect_err("both failed");
        // the half the sentence names first
        assert_eq!(both.whose(), Cause::Flow);
        assert_eq!(
            both.to_string(),
            "the ledgers: no such book\nthe registry: devices.json: not JSON"
        );
        assert!(one_failure_of(Ok(()), Ok(())).is_ok());
        // a first half that named no party is said through the constructor
        // that names what it lacks; a later named half does not lend it one
        let words = || crate::CliError::unjudged("a tool's reason", "exited 1");
        let first = one_failure_of(Err(words()), Err(unread())).expect_err("both failed");
        assert_eq!(first.whose(), Cause::Unknown, "{first:?}");
        assert_eq!(
            first.to_string(),
            "the ledgers: exited 1\nthe registry: devices.json: not JSON"
        );
        let later = one_failure_of(Err(typo()), Err(words())).expect_err("both failed");
        assert_eq!(later.whose(), Cause::Flow);
    }
}
