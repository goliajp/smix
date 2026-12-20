//! This machine's device defaults: settings every `smix sim boot` here
//! applies, so a fresh device starts the way tests expect, not the way the
//! Mac it runs on is set up (a simulator takes its first language from the
//! Mac's).
//!
//! Kept in the machine directory by setting name; `SMIX_DEFAULT_LOCALE`
//! (`en-US`) overrides language and region for one command, and a device
//! registered with its own locale keeps that.

use std::collections::BTreeMap;
use std::path::PathBuf;

use smix_simctl::SimctlClient;

use super::key::{self, Key, Platform, Value};
use super::miss::Miss;
use crate::CliError;
use smix_error::Cause;

fn path() -> Result<PathBuf, CliError> {
    smix_lease::store::machine_root()
        .map(|r| r.join("device-defaults.json"))
        .ok_or_else(|| {
            CliError::host(
                "no HOME or XDG_DATA_HOME, so there is nowhere to keep this machine's defaults",
            )
        })
}

/// The file of defaults: one of this machine's that cannot be read, or
/// is not what smix wrote, is the machine's.
fn load() -> Result<BTreeMap<String, String>, CliError> {
    let p = path()?;
    match std::fs::read_to_string(&p) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| CliError::host(format!("{}: {e}", p.display())))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(CliError::host(format!("{}: {e}", p.display()))),
    }
}

/// `smix sim settings --default [name=value …]`: change, or read, them.
pub(crate) fn run(words: &[String], json: bool) -> Result<(), CliError> {
    // each word is the caller's
    let flow = |why: String| CliError::said(Cause::Flow, why);
    let mut d = load()?;
    let before = d.clone();
    for w in words {
        let (name, value) = w
            .split_once('=')
            .ok_or_else(|| flow(format!("{w:?}: expected name=value")))?;
        let k = Key::named(name).ok_or_else(|| flow(format!("no setting named {name:?}")))?;
        if let Some(why) = super::hardware_keyboard::not_a_default(k) {
            return Err(flow(format!("{name} is not kept as a default: {why}")));
        }
        if value.is_empty() {
            d.remove(name);
            continue;
        }
        // a default is kept for both platforms: it has to make sense on one
        if k.parse(value, Platform::Ios).is_err() && k.parse(value, Platform::Android).is_err() {
            return Err(flow(k.parse(value, Platform::Android).unwrap_err()));
        }
        d.insert(name.to_owned(), value.to_owned());
    }
    if !words.is_empty() {
        let p = path()?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| CliError::host(format!("{}: {e}", dir.display())))?;
        }
        // smix's own map of names to values
        let text = serde_json::to_string_pretty(&d)
            .map_err(|e| CliError::said(Cause::Smix, e.to_string()))?;
        std::fs::write(&p, text).map_err(|e| CliError::host(format!("{}: {e}", p.display())))?;
    }
    let changed = !words.is_empty();
    // after a change the text is the same listing; with --json the result
    // stands in for it
    if json && !changed {
        crate::outcome::print_read_compact(true, &crate::outcome::fields!({ "defaults": d }));
    } else if d.is_empty() {
        println!("defaults: none — a booted device keeps what it starts with");
    } else {
        println!("defaults (applied by every `smix sim boot` on this machine):");
        for (k, v) in &d {
            println!("  {k}={v}");
        }
    }
    if changed {
        super::result::defaults_changed(&before, &d, load().map_err(|e| e.to_string())).print();
    }
    Ok(())
}

/// What a boot of `device` applies here: the machine's defaults that fit
/// `platform`, `SMIX_DEFAULT_LOCALE` over them, a registered locale over
/// both.
fn for_boot(device: &str, platform: Platform) -> Result<Vec<(Key, Value)>, CliError> {
    let mut d = load()?;
    if let Ok(tag) = std::env::var("SMIX_DEFAULT_LOCALE")
        && !tag.trim().is_empty()
    {
        let lang = key::language(&tag)
            // an environment variable the caller set
            .ok_or_else(|| {
                CliError::said(
                    Cause::Flow,
                    format!("SMIX_DEFAULT_LOCALE={tag:?} is not a language tag"),
                )
            })?;
        d.insert("language".into(), lang.words());
        if let Some(r) = key::region(&tag) {
            d.insert("region".into(), r);
        }
    }
    if crate::lookup_registered(device).is_some_and(|s| s.locale.is_some()) {
        d.remove("language");
        d.remove("region");
    }
    Ok(d.iter()
        .filter_map(|(name, value)| {
            let k = Key::named(name)?;
            k.missing_on(platform).is_none().then_some(())?;
            k.parse(value, platform).ok().map(|v| (k, v))
        })
        .collect())
}

/// After a boot: apply this machine's defaults and say so, or say what the
/// device came up with when there are none. Gives back the defaults that
/// were not read back, for the boot's result; one that reads otherwise
/// fails the boot.
pub(crate) async fn apply_at_boot(
    simctl: &SimctlClient,
    device: &str,
    id: &str,
) -> Result<Vec<Miss>, crate::CliError> {
    let platform = super::platform_of(device)?;
    let asked = for_boot(device, platform)?;
    if asked.is_empty() {
        let (read, _) = super::read(simctl, platform, id).await?;
        let show = |k: Key| read.get(&k).map_or_else(|| "unknown".into(), Value::words);
        println!(
            "settings: {id} came up in language {}, region {} (no defaults on this machine: \
             `smix sim settings --default language=en region=US` sets them)",
            show(Key::Language),
            show(Key::Region)
        );
        return Ok(Vec::new());
    }
    let missed = super::apply(simctl, platform, id, &asked).await?.missed;
    let applied: Vec<String> = asked
        .iter()
        .map(|(k, v)| format!("{}={}", k.name(), v.words()))
        .collect();
    println!(
        "settings: {id} took this machine's defaults: {}",
        applied.join(" ")
    );
    taken(id, missed, &mut std::io::stderr())
}

/// What the defaults a boot applied came to, by the rule `sim settings`
/// follows: a row that reads otherwise fails the boot with every row; rows
/// not read back are said on one line to `said_to` and handed to the
/// result.
fn taken(
    id: &str,
    missed: Vec<Miss>,
    said_to: &mut impl std::io::Write,
) -> Result<Vec<Miss>, CliError> {
    let said = || format!("{id}: {}", super::miss::words(&missed));
    match super::result::read_as_asked(&(), &missed).whose() {
        Some(whose) => Err(CliError::missed(whose, said(), &missed)),
        None => {
            if !missed.is_empty() {
                writeln!(said_to, "{}", not_read_back(&said()))
                    .expect("the line goes to stderr, as eprintln! would");
            }
            Ok(missed)
        }
    }
}

fn not_read_back(said: &str) -> String {
    format!("settings: {said} (not read back)")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use smix_driver::looked::Unverified;
    use smix_runner_wire::ReadValue;

    pub(crate) fn unread() -> Miss {
        Miss::of(
            Key::Language,
            &Value::Text("ja".into()),
            Unverified::unread("language could not be read"),
        )
    }

    fn differs() -> Miss {
        Miss::of(
            Key::Appearance,
            &Value::Text("dark".into()),
            Unverified::differs(
                Cause::Device,
                ReadValue::word("light"),
                "appearance reads light",
            ),
        )
    }

    /// A default not read back does not fail the boot: it is handed on and
    /// said on one line.
    #[test]
    fn defaults_not_read_back_at_a_boot_are_handed_on() {
        let mut said = Vec::new();
        let rows = taken("U", vec![unread()], &mut said).expect("the boot goes on");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            String::from_utf8(said).expect("text"),
            "settings: U: language could not be read (not read back)\n"
        );
        let mut said = Vec::new();
        let rows = taken("U", Vec::new(), &mut said).expect("nothing missed");
        assert!(rows.is_empty() && said.is_empty());
    }

    /// One default that reads otherwise fails the boot with its cause and
    /// every row, whether or not another was not read back.
    #[test]
    fn a_default_that_reads_otherwise_fails_the_boot_with_every_row() {
        for (rows, n) in [(vec![differs()], 1), (vec![unread(), differs()], 2)] {
            let mut said = Vec::new();
            let error = taken("U", rows, &mut said).expect_err("the boot fails");
            assert!(said.is_empty(), "a failed boot says it in its error");
            assert_eq!(error.whose(), Cause::Device);
            assert_eq!(error.misses().len(), n);
            assert!(error.to_string().starts_with("U: "), "{error}");
        }
    }
}
