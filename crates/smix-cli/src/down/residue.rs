use super::*;
use smix_lease::holder::{HolderUnreadable, foreign_holder};
use smix_lease::{ProcIdentity, store::LeaseDir};

pub(super) fn residue_report(
    reg: &Option<SimRegistry>,
    books: &Books,
    leases: &LeaseDir,
    problems: &mut Vec<String>,
    skip: &Skip,
) -> Result<(), crate::CliError> {
    println!("=== 6. residue report ===");
    let lines = processes(reg)?;
    let mut residue = Vec::new();
    for line in &lines {
        match classify(
            line,
            books,
            |id| skip.why(id).or_else(|| scope_refusal(id)),
            |id| foreign_holder(leases, id),
        ) {
            Residue::Ours => residue.push(line.as_str()),
            Residue::Held { device, pid } => {
                println!("  not this sweep's: {device} is held by live pid {pid} — {line}");
            }
            Residue::Scoped { device, why } => println!("  left alone: {device} — {why}"),
            Residue::Elsewhere(device) => {
                println!("  not this sweep's: {device} is in none of its books — {line}");
            }
            Residue::Unreadable(why) => report_problem(problems, why),
        }
    }
    if !residue.is_empty() {
        problems.push(format!(
            "STILL RUNNING (inspect manually):\n{}",
            residue.join("\n")
        ));
    }
    if !problems.is_empty() {
        return Err(crate::CliError::host(format!(
            "smix down left {} thing(s) alone or unfinished:\n  {}",
            problems.len(),
            problems.join("\n  ")
        )));
    }
    println!("clean — no smix residual processes.");
    Ok(())
}

fn processes(reg: &Option<SimRegistry>) -> Result<Vec<String>, crate::CliError> {
    let mut patterns = vec!["xcodebuild.*Smix|smix-server|smix/web.*vite".to_string()];
    if let Some(reg) = reg {
        for sim in reg.sims().values() {
            patterns.push(format!("simctl io.*{}.*recordVideo", sim.udid));
        }
    }
    let mut lines = Vec::new();
    for pattern in &patterns {
        let out =
            smix_lease::query::query(std::process::Command::new("pgrep").args(["-fl", pattern]))
                .map_err(|e| crate::CliError::host(format!("pgrep: {e}")))?;
        lines.extend(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string),
        );
    }
    Ok(lines)
}

#[derive(Debug, PartialEq, Eq)]
enum Residue<'a> {
    Ours,
    Held { device: &'a str, pid: u32 },
    Scoped { device: &'a str, why: String },
    Elsewhere(&'a str),
    Unreadable(String),
}

fn classify<'a>(
    line: &'a str,
    books: &'a Books,
    refusal: impl FnOnce(&str) -> Option<String>,
    holder: impl FnOnce(&str) -> Result<Option<ProcIdentity>, HolderUnreadable>,
) -> Residue<'a> {
    let Some(named) = device_named_by(line) else {
        return Residue::Ours;
    };
    let known = books.keys().find(|id| id.eq_ignore_ascii_case(named));
    let device = known.map_or(named, String::as_str);
    if let Some(why) = refusal(device) {
        return Residue::Scoped { device, why };
    }
    match holder(device) {
        Ok(Some(proc)) => Residue::Held {
            device,
            pid: proc.pid,
        },
        Ok(None) if known.is_none() => Residue::Elsewhere(device),
        Ok(None) => Residue::Ours,
        Err(why) => Residue::Unreadable(why.refusal("`smix down`")),
    }
}

/// The device a matched process line is about, if it says.
fn device_named_by(line: &str) -> Option<&str> {
    let rest = if let Some(at) = line.find("id=") {
        &line[at + 3..]
    } else {
        let at = line.find("simctl io ")?;
        &line[at + "simctl io ".len()..]
    };
    leading_device_id(rest)
}

/// The UDID / serial at the start of `rest`, up to the first character
/// no device id contains.
fn leading_device_id(rest: &str) -> Option<&str> {
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::store::LeaseError;

    const HELD: &str = "FFC57DAE-4B26-4B0C-9FAD-4F5735C0C2B1";
    const FREE: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";

    #[test]
    fn residue_is_classified_per_device_using_the_current_holder() {
        let books = [HELD, FREE]
            .into_iter()
            .map(|id| {
                (
                    id.into(),
                    Err(LeaseError::Unverifiable {
                        pid: 9,
                        why: "old probe".into(),
                    }),
                )
            })
            .collect();
        let holder = |id: &str| match id {
            HELD => Ok(Some(ProcIdentity {
                pid: 812,
                started_at: "now".into(),
                cmd: "new holder".into(),
            })),
            FREE => Ok(None),
            "BROKEN" => Err(HolderUnreadable {
                device: id.into(),
                why: "cannot read holder".into(),
                ledger: None,
                pid: None,
            }),
            other => panic!("unexpected ledger read: {other}"),
        };
        let refusal = |id: &str| (id == "SCOPED").then(|| "scope held elsewhere".into());
        let held = format!("321 xcrun simctl io {HELD} recordVideo /tmp/a.mov");
        let free = format!("322 xcodebuild -destination id={FREE}");
        assert_eq!(
            classify(&held, &books, refusal, holder),
            Residue::Held {
                device: HELD,
                pid: 812
            }
        );
        assert_eq!(classify(&free, &books, refusal, holder), Residue::Ours);
        assert_eq!(
            classify(
                "323 xcodebuild -destination id=SCOPED",
                &books,
                refusal,
                holder
            ),
            Residue::Scoped {
                device: "SCOPED",
                why: "scope held elsewhere".into()
            },
        );
        assert!(matches!(
            classify("324 xcodebuild -destination id=BROKEN", &books, refusal, holder),
            Residue::Unreadable(why) if why.contains("cannot read holder"),
        ));
        assert_eq!(
            classify(
                "325 /x/smix-demo-target/debug/smix-server",
                &books,
                refusal,
                holder
            ),
            Residue::Ours,
        );
        assert_eq!(
            classify(
                "326 xcodebuild -destination id=OTHER",
                &books,
                refusal,
                |_| Ok(None)
            ),
            Residue::Elsewhere("OTHER"),
        );
    }
}
