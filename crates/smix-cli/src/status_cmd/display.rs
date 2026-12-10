//! What `smix status` shows: which rows are listed, and how they read.

use chrono::{DateTime, Utc};

use super::{DeviceRow, Report};

/// How long a row whose device is off and whose holder has exited stays
/// listed after its ledger's `heartbeatAt`.
pub(crate) const HIDDEN_AFTER_DAYS: i64 = 5;

/// Whether the default view leaves `row` out: its device is off, the
/// process holding it has exited, and its ledger's `heartbeatAt` (set when
/// a holder takes the ledger, adds to it or renews it; removing a row
/// does not move it) is more than [`HIDDEN_AFTER_DAYS`] old. A holder that could not be
/// checked, or a time that cannot be read, keeps the row listed: unknown
/// is not gone.
fn left_long_ago(row: &DeviceRow, now: DateTime<Utc>) -> bool {
    let holder_gone = row.holder.as_ref().is_some_and(|h| h.alive == Some(false));
    let old = row
        .heartbeat
        .as_deref()
        .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
        .is_some_and(|at| {
            now.signed_duration_since(at) > chrono::Duration::days(HIDDEN_AFTER_DAYS)
        });
    !row.running && holder_gone && old
}

/// The rows to list and the ids of those left out. Nothing is moved or
/// deleted: the ledgers stay as they are, and `all` lists every row.
pub(super) fn shown(
    rows: Vec<DeviceRow>,
    all: bool,
    now: DateTime<Utc>,
) -> (Vec<DeviceRow>, Vec<String>) {
    let (listed, hidden): (Vec<DeviceRow>, Vec<DeviceRow>) = rows
        .into_iter()
        .partition(|row| all || !left_long_ago(row, now));
    (listed, hidden.into_iter().map(|row| row.id).collect())
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / f64::from(1u32 << 30))
}

pub(super) fn render_rows(rows: &[DeviceRow]) -> String {
    let mut out = String::new();
    let mut total = 0u64;
    for r in rows {
        total += r.memory_bytes.unwrap_or(0);
        let name = r.name.as_deref().unwrap_or("—");
        let state = if r.running { "running" } else { "off" };
        let owners = if r.owners.is_empty() && r.booted_by_smix && r.running {
            // say how to name one: "—" alone reads as smix not knowing
            "owner — (booted without --owner or SMIX_OWNER)".to_string()
        } else if r.owners.is_empty() {
            "owner —".to_string()
        } else {
            let mut names: Vec<&str> = r.owners.values().map(String::as_str).collect();
            names.dedup();
            format!("owner {}", names.join(", "))
        };
        let booted = if r.booted_by_smix {
            "booted by smix"
        } else {
            "not booted by smix"
        };
        out.push_str(&format!("{} ({name}): {state}, {owners}, {booted}", r.id));
        if let Some(since) = &r.since {
            out.push_str(&format!(", ledger since {since}"));
        }
        if !r.changed.is_empty() {
            let by = r
                .owners
                .get("environment")
                .map_or("no owner", String::as_str);
            let was: Vec<String> = r
                .changed
                .iter()
                .map(|c| format!("{} (was {:?})", c.setting, c.before))
                .collect();
            out.push_str(&format!(
                ", environment changed by {by}: {}",
                was.join(", ")
            ));
        }
        if !r.runner_ports.is_empty() {
            let ports: Vec<String> = r.runner_ports.iter().map(u16::to_string).collect();
            out.push_str(&format!(", runner on {}", ports.join(", ")));
        }
        if let Some(m) = r.memory_bytes {
            out.push_str(&format!(", {}", gib(m)));
        }
        out.push('\n');
        if let Some(why) = &r.unreadable {
            out.push_str(&format!("    unreadable: {why}\n"));
        }
        if let Some(h) = &r.holder {
            let alive = match (h.alive, &h.unverifiable) {
                (Some(true), _) => "alive".to_string(),
                (Some(false), _) => "gone".to_string(),
                (None, why) => format!("unverifiable: {}", why.as_deref().unwrap_or("")),
            };
            out.push_str(&format!("    held by pid {} ({alive}): {}\n", h.pid, h.cmd));
        }
    }
    let running = rows.iter().filter(|r| r.running).count();
    out.push_str(&format!("{running} running, {} in all\n", gib(total)));
    out
}

/// What only the one-device view says: who answers for the device, and
/// what its runner has open.
fn one_device(r: &DeviceRow) -> String {
    let mut out = match r.owner {
        Some("smix") => "    answered for by smix: a ledger row says smix booted it\n".to_string(),
        Some("scope") => format!(
            "    answered for by a scope somebody else holds: {}\n",
            r.owner_why.as_deref().unwrap_or("")
        ),
        Some(_) => format!(
            "    answered for by a claim made at {}: nothing here booted it, so it is this \
             machine's to drive and not to shut down\n",
            r.claimed_at.as_deref().unwrap_or("—")
        ),
        None => {
            "    nobody answers for it: no ledger row says smix booted or claimed it\n".to_string()
        }
    };
    if let Some(sessions) = &r.sessions {
        out.push_str(&format!("    {} open session(s)\n", sessions.len()));
        for s in sessions {
            out.push_str(&format!(
                "      {} {} on :{}, opened at {} ms, last activated at {} ms\n",
                s["sessionId"].as_str().unwrap_or("—"),
                s["bundleId"].as_str().unwrap_or("—"),
                s["runnerPort"],
                s["openedAtMs"],
                s["lastActivatedAtMs"]
            ));
        }
    }
    if let Some(why) = &r.sessions_unread {
        out.push_str(&format!("    {why}\n"));
    }
    out
}

pub(super) fn render(report: &Report, one: bool) -> String {
    let mut out = if report.devices.is_empty() {
        "no device is running, and smix has no ledger for any\n".to_string()
    } else {
        render_rows(&report.devices)
    };
    if one {
        out.extend(report.devices.iter().map(one_device));
    }
    if !report.runners.is_empty() {
        out.push_str("runners:\n");
        for r in &report.runners {
            out.push_str(&format!("  {}\n", super::runners::line(r)));
        }
    }
    if report.hidden > 0 {
        let rows = if report.hidden == 1 { "row" } else { "rows" };
        out.push_str(&format!(
            "{} {rows} hidden (device off, holder exited, the ledger's heartbeatAt more \
             than {HIDDEN_AFTER_DAYS} days old): `smix status --all` lists every row\n",
            report.hidden
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::Holder;
    use super::*;
    use std::collections::BTreeMap;

    fn report(devices: Vec<DeviceRow>, hidden: usize) -> Report {
        Report {
            devices,
            runners: Vec::new(),
            hidden,
            unreadable: Vec::new(),
        }
    }

    #[test]
    fn a_row_says_whose_it_is_who_holds_it_and_what_it_takes() {
        let mut owners = BTreeMap::new();
        owners.insert("booted".to_string(), "task-a".to_string());
        owners.insert("runner".to_string(), "task-a".to_string());
        let rows = [DeviceRow {
            id: "SIM-1".into(),
            name: Some("sim-smix-02".into()),
            running: true,
            owners,
            booted_by_smix: true,
            since: Some("2026-11-03T06:00:00Z".into()),
            holder: Some(Holder {
                pid: 42,
                alive: Some(false),
                cmd: "smix run a.yaml".into(),
                unverifiable: None,
            }),
            runner_ports: vec![22191],
            memory_bytes: Some(9 << 30),
            ..DeviceRow::default()
        }];
        let out = render_rows(&rows);
        assert!(
            out.contains("SIM-1 (sim-smix-02): running, owner task-a, booted by smix"),
            "{out}"
        );
        assert!(out.contains("runner on 22191, 9.0 GiB"), "{out}");
        assert!(
            out.contains("held by pid 42 (gone): smix run a.yaml"),
            "{out}"
        );
        assert!(out.contains("1 running, 9.0 GiB in all"), "{out}");
    }

    #[test]
    fn no_owner_is_said_as_none_not_guessed() {
        let rows = [DeviceRow {
            id: "emulator-5554".into(),
            running: true,
            ..Default::default()
        }];
        assert!(render_rows(&rows).contains("owner —,"));
        assert!(render(&report(Vec::new(), 0), false).contains("no device is running"));
        // a boot of smix's own that named nobody says how to name one
        let ours = [DeviceRow {
            id: "emulator-5554".into(),
            running: true,
            booted_by_smix: true,
            ..Default::default()
        }];
        assert!(
            render_rows(&ours).contains("owner — (booted without --owner or SMIX_OWNER)"),
            "{}",
            render_rows(&ours)
        );
    }

    #[test]
    fn a_changed_environment_says_by_whom_and_what_it_was() {
        let mut owners = BTreeMap::new();
        owners.insert("environment".to_string(), "round-7".to_string());
        let rows = [DeviceRow {
            id: "emulator-5554".into(),
            running: true,
            owners,
            changed: vec![smix_lease::environment::EnvChange {
                setting: "appearance".into(),
                before: "no".into(),
                app: None,
            }],
            ..DeviceRow::default()
        }];
        let out = render_rows(&rows);
        assert!(
            out.contains("environment changed by round-7: appearance (was \"no\")"),
            "{out}"
        );
    }

    fn left(running: bool, alive: Option<bool>, heartbeat: &str) -> DeviceRow {
        DeviceRow {
            id: "UDID-A".into(),
            running,
            holder: Some(Holder {
                pid: 7,
                alive,
                cmd: "smix run".into(),
                unverifiable: None,
            }),
            heartbeat: Some(heartbeat.into()),
            ..DeviceRow::default()
        }
    }

    #[test]
    fn only_a_row_that_is_off_left_and_old_is_hidden() {
        let now = DateTime::parse_from_rfc3339("2026-12-09T00:00:00Z")
            .expect("a time")
            .with_timezone(&Utc);
        let period = chrono::Duration::days(HIDDEN_AFTER_DAYS);
        let kept = (now - period).to_rfc3339();
        let old = (now - period - chrono::Duration::seconds(1)).to_rfc3339();
        let (kept, old) = (kept.as_str(), old.as_str());
        assert!(left_long_ago(&left(false, Some(false), old), now));
        // exactly the keep period is still inside it
        assert!(!left_long_ago(&left(false, Some(false), kept), now));
        assert!(!left_long_ago(&left(true, Some(false), old), now));
        assert!(!left_long_ago(&left(false, Some(true), old), now));
        assert!(!left_long_ago(&left(false, None, old), now));
        assert!(!left_long_ago(&left(false, Some(false), "not a time"), now));
        // a device with no ledger has no holder that left
        assert!(!left_long_ago(&DeviceRow::default(), now));

        let rows = || vec![left(false, Some(false), old), left(false, Some(true), old)];
        let (listed, hidden) = shown(rows(), false, now);
        assert_eq!((listed.len(), hidden), (1, vec!["UDID-A".to_string()]));
        let (listed, hidden) = shown(rows(), true, now);
        assert_eq!((listed.len(), hidden.len()), (2, 0));
        let said = render(&report(listed, 2), false);
        assert!(said.contains("2 rows hidden"), "{said}");
        assert!(said.contains("`smix status --all`"), "{said}");
    }

    #[test]
    fn the_help_names_the_period_the_rule_reads() {
        use clap::CommandFactory;
        let cli = crate::Cli::command();
        let status = cli.find_subcommand("status").expect("a status command");
        let help = status.get_long_about().expect("a long help").to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            help.contains(&format!("more than {HIDDEN_AFTER_DAYS} days old")),
            "`status --help` does not name {HIDDEN_AFTER_DAYS} days: {help}"
        );
    }

    #[test]
    fn the_one_device_view_says_who_answers_for_it() {
        let nobody = render(&report(vec![DeviceRow::default()], 0), true);
        assert!(nobody.contains("nobody answers for it"), "{nobody}");
        let ours = DeviceRow {
            owner: Some("smix"),
            sessions_unread: Some("the runner on :1 gave no sessions: refused".into()),
            ..DeviceRow::default()
        };
        let said = render(&report(vec![ours], 0), true);
        assert!(said.contains("answered for by smix"), "{said}");
        assert!(said.contains("the runner on :1 gave no sessions"), "{said}");
        let claimed = DeviceRow {
            owner: Some("claim"),
            claimed_at: Some("2026-12-01T00:00:00+00:00".into()),
            sessions: Some(vec![serde_json::json!({
                "sessionId": "s-1", "bundleId": "jp.example.app", "runnerPort": 22191,
                "openedAtMs": 1700000000000u64, "lastActivatedAtMs": 1700000000500u64
            })]),
            ..DeviceRow::default()
        };
        let said = render(&report(vec![claimed], 0), true);
        assert!(
            said.contains("answered for by a claim made at 2026-12-01T00:00:00+00:00"),
            "{said}"
        );
        assert!(
            said.contains(
                "s-1 jp.example.app on :22191, opened at 1700000000000 ms, \
                 last activated at 1700000000500 ms"
            ),
            "{said}"
        );
    }
}
