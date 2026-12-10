//! `smix migrate`: Maestro flows rewritten as smix flows.

use std::path::PathBuf;
use std::process::ExitCode;

use crate::CliError;

/// Thin wrapper around `smix_migrate::Migrator`. Three input modes
/// (stdin / file→stdout / in-place batch); unified stderr WARN for
/// unknown verbs; per-file exit-code aggregation.
pub async fn cmd_migrate(paths: Vec<PathBuf>, in_place: bool) -> Result<ExitCode, CliError> {
    use crate::outcome::failure::say;
    use smix_error::Cause;
    use std::io::{Read, Write};
    let migrator = smix_migrate::Migrator::default();

    // stdin mode
    if paths.is_empty() {
        if in_place {
            say(
                Cause::Flow,
                "smix migrate: --in-place requires at least one path",
            );
            return Ok(ExitCode::from(2));
        }
        let mut buf = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
            say(
                Cause::Host,
                &format!("smix migrate: failed to read stdin: {e}"),
            );
            return Ok(ExitCode::from(1));
        }
        match migrator.migrate(&buf) {
            Ok((out, report)) => {
                let said = warnings(&report, &out, "<stdin>");
                warn(&said);
                print!("{out}");
                std::io::stdout().flush().ok();
                answer(true, Some(&out), &said);
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                say(Cause::Flow, &format!("smix migrate: <stdin>: {e}"));
                Ok(ExitCode::from(1))
            }
        }
    } else {
        let mut worst: u8 = 0;
        let mut totals = Totals::default();
        let (mut migrated, mut said) = (String::new(), Vec::new());
        for path in &paths {
            let input = match std::fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("smix migrate: read {}: {e}", path.display());
                    worst = 1;
                    continue;
                }
            };
            match migrator.migrate(&input) {
                Ok((out, report)) => {
                    let lines = warnings(&report, &out, &path.display().to_string());
                    warn(&lines);
                    said.extend(lines);
                    if in_place {
                        // Atomic-ish rewrite. Write to sibling
                        // `.smix-migrate.tmp` then rename, so a process
                        // kill mid-write doesn't corrupt the original
                        // file.
                        let tmp = path.with_extension("smix-migrate.tmp");
                        if let Err(e) = std::fs::write(&tmp, &out) {
                            eprintln!("smix migrate: write tmp {}: {e}", tmp.display());
                            worst = 1;
                            continue;
                        }
                        if let Err(e) = std::fs::rename(&tmp, path) {
                            eprintln!("smix migrate: rename {}: {e}", tmp.display());
                            worst = 1;
                            continue;
                        }
                        eprintln!(
                            "smix migrate: rewrote {} — {}",
                            path.display(),
                            describe_changes(&report)
                        );
                        totals.files += 1;
                        totals.renames += report.renamed.len();
                        totals.unknown += report.unknown_verbs.len();
                        totals.subflows += report.subflow_refs;
                    } else {
                        print!("{out}");
                        std::io::stdout().flush().ok();
                        migrated.push_str(&out);
                    }
                }
                Err(e) => {
                    eprintln!("smix migrate: {}: {e}", path.display());
                    worst = 1;
                }
            }
        }
        if in_place {
            totals.report(paths.len());
        }
        answer(worst == 0, (!in_place).then_some(&migrated), &said);
        Ok(ExitCode::from(worst))
    }
}

/// What `--json` prints beside `ok`: the warnings, and the migrated flows
/// as text when they were not written back to their files.
fn fields(
    migrated: Option<&str>,
    warnings: &[String],
) -> serde_json::Map<String, serde_json::Value> {
    let mut out = crate::outcome::fields!({ "warnings": warnings });
    if let Some(text) = migrated {
        out.insert("migrated".into(), text.into());
    }
    out
}

fn answer(ok: bool, migrated: Option<&str>, warnings: &[String]) {
    let own = fields(migrated, warnings);
    if ok {
        crate::outcome::changes::MIGRATE
            .done(None)
            .with(&own)
            .print();
    } else if crate::outcome::json() {
        crate::outcome::print_read(false, &own);
    }
}

/// What a migrate run did, across every file it touched.
#[derive(Default)]
struct Totals {
    files: usize,
    renames: usize,
    unknown: usize,
    subflows: usize,
}

impl Totals {
    fn report(&self, asked_for: usize) {
        if asked_for > 1 {
            eprintln!(
                "smix migrate: {} of {} file(s) rewritten, {} rename(s)",
                self.files, asked_for, self.renames
            );
        }
        // The two things a caller has to act on. Neither is a failure, and
        // both are invisible once the command exits, so they are said out
        // loud rather than left in the diff.
        if self.unknown > 0 {
            eprintln!(
                "smix migrate: {} verb(s) had no smix equivalent and were left as they were \
                 — the flow will not parse until you replace them",
                self.unknown
            );
        }
        if self.subflows > 0 {
            eprintln!(
                "smix migrate: {} runFlow reference(s) point at files this run did not open \
                 — migrate those too",
                self.subflows
            );
        }
    }
}

/// One file's changes, for the line printed as it is rewritten.
fn describe_changes(report: &smix_migrate::MigrateReport) -> String {
    if report.renamed.is_empty() {
        return format!("no changes, {} step(s)", report.step_count);
    }
    let mut counts: Vec<(&str, &str, usize)> = Vec::new();
    for rename in &report.renamed {
        match counts.iter_mut().find(|c| c.0 == rename.from) {
            Some(c) => c.2 += 1,
            None => counts.push((rename.from, rename.to, 1)),
        }
    }
    let detail: Vec<String> = counts
        .iter()
        .map(|(from, to, n)| {
            if *n == 1 {
                format!("{from} → {to}")
            } else {
                format!("{from} → {to} ×{n}")
            }
        })
        .collect();
    format!(
        "{} rename(s) in {} step(s): {}",
        report.renamed.len(),
        report.step_count,
        detail.join(", ")
    )
}

fn warn(lines: &[String]) {
    for line in lines {
        eprintln!("{line}");
    }
}

/// What the user has to act on before `out` runs: the verbs left as they
/// were, each key the parser refuses with the parser's own sentence, the
/// keys it does not know, and the parser's first complaint about `out`
/// when it does not parse.
fn warnings(report: &smix_migrate::MigrateReport, out: &str, src: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if !report.unknown_verbs.is_empty() {
        lines.push(format!(
            "smix migrate: WARN {src}: unknown verb(s) preserved verbatim: {}",
            report.unknown_verbs.join(", ")
        ));
    }
    for refused in &report.refused_keys {
        lines.push(format!("smix migrate: WARN {src}: {refused}"));
    }
    let unknown: Vec<&str> = report
        .unknown_selector_keys
        .iter()
        .map(String::as_str)
        .filter(|key| !report.refused_keys.iter().any(|r| r.key == *key))
        .collect();
    if !unknown.is_empty() {
        lines.push(format!(
            "smix migrate: WARN {src}: key(s) the parser does not read where they are written: \
             {} — the flow fails to parse until they are removed or respelled",
            unknown.join(", ")
        ));
    }
    // the AI tier is refused at parse time unless it is on, before any key
    // is read; that is a setting of the run, not something wrong with the flow
    smix_adapter_maestro::set_ai_assertions_override(Some(true));
    let parsed = smix_adapter_maestro::parse_flow_yaml(out);
    smix_adapter_maestro::set_ai_assertions_override(None);
    if let Err(e) = parsed {
        lines.push(format!(
            "smix migrate: WARN {src}: the migrated flow does not parse yet: {e}"
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{fields, warnings};

    #[test]
    fn the_object_carries_the_migrated_text_unless_it_went_to_the_files() {
        let (out, report) = smix_migrate::Migrator::default()
            .migrate("appId: com.t\n---\n- tapOn:\n    id: a\n    zzNotAKey: 1\n")
            .expect("codemod ran");
        let said = warnings(&report, &out, "f.yaml");
        assert_eq!(said.len(), 2, "{said:?}");
        let to_stdout = serde_json::Value::Object(fields(Some(&out), &said));
        assert_eq!(
            to_stdout,
            serde_json::json!({ "migrated": out, "warnings": said })
        );
        let in_place = fields(None, &[]);
        assert!(in_place.get("migrated").is_none(), "{in_place:?}");
        assert_eq!(in_place["warnings"], serde_json::json!([]));
    }

    fn said(flow: &str) -> Vec<String> {
        let (out, report) = smix_migrate::Migrator::default()
            .migrate(flow)
            .expect("codemod ran");
        warnings(&report, &out, "f.yaml")
    }

    #[test]
    fn a_flow_that_migrates_cleanly_says_nothing() {
        let lines = said("appId: com.t\n---\n- tapOn: OK\n- back\n");
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn a_refused_key_is_said_with_the_parsers_sentence() {
        let flow = "appId: com.t\nname: smoke\n---\n- hideKeyboard:\n    optional: true\n";
        let (out, report) = smix_migrate::Migrator::default()
            .migrate(flow)
            .expect("codemod ran");
        let lines = warnings(&report, &out, "f.yaml");
        let places: Vec<&str> = report
            .refused_keys
            .iter()
            .map(|r| r.place.as_str())
            .collect();
        assert_eq!(places, ["header", "hideKeyboard"]);
        for (line, refused) in lines.iter().zip(&report.refused_keys) {
            assert!(refused.why.len() > 20, "{refused:?}");
            assert!(
                line.contains(&format!("`{}`", refused.key)) && line.contains(refused.why),
                "{line}"
            );
        }
        // the two refusals and the parser's own complaint about the output
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].contains("does not parse yet"), "{lines:?}");
    }

    #[test]
    fn a_key_nobody_reads_is_listed_once_and_the_output_is_parsed() {
        let lines = said("appId: com.t\n---\n- tapOn:\n    id: a\n    zzNotAKey: 1\n");
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].contains("does not read where they are written: zzNotAKey"),
            "{lines:?}"
        );
        assert!(
            lines[1].contains("does not parse yet") && lines[1].contains("zzNotAKey"),
            "{lines:?}"
        );
    }

    #[test]
    fn a_form_the_scan_does_not_see_is_caught_by_parsing_the_output() {
        let lines = said("appId: com.t\n---\n- hideKeyboard: 3\n");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("does not parse yet") && lines[0].contains("hideKeyboard"),
            "{lines:?}"
        );
    }
}
