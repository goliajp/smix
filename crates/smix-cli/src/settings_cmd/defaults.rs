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

fn path() -> Result<PathBuf, String> {
    smix_lease::store::machine_root()
        .map(|r| r.join("device-defaults.json"))
        .ok_or_else(|| {
            "no HOME or XDG_DATA_HOME, so there is nowhere to keep this machine's defaults".into()
        })
}

fn load() -> Result<BTreeMap<String, String>, String> {
    let p = path()?;
    match std::fs::read_to_string(&p) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// `smix sim settings --default [name=value …]`: change, or read, them.
pub(crate) fn run(words: &[String], json: bool) -> Result<(), String> {
    let mut d = load()?;
    let before = d.clone();
    for w in words {
        let (name, value) = w
            .split_once('=')
            .ok_or_else(|| format!("{w:?}: expected name=value"))?;
        let k = Key::named(name).ok_or_else(|| format!("no setting named {name:?}"))?;
        if let Some(why) = super::hardware_keyboard::not_a_default(k) {
            return Err(format!("{name} is not kept as a default: {why}"));
        }
        if value.is_empty() {
            d.remove(name);
            continue;
        }
        // a default is kept for both platforms: it has to make sense on one
        if k.parse(value, Platform::Ios).is_err() && k.parse(value, Platform::Android).is_err() {
            return Err(k.parse(value, Platform::Android).unwrap_err());
        }
        d.insert(name.to_owned(), value.to_owned());
    }
    if !words.is_empty() {
        let p = path()?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(&d).map_err(|e| e.to_string())?;
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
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
        super::result::defaults_changed(&before, &d, load()).print();
    }
    Ok(())
}

/// What a boot of `device` applies here: the machine's defaults that fit
/// `platform`, `SMIX_DEFAULT_LOCALE` over them, a registered locale over
/// both.
fn for_boot(device: &str, platform: Platform) -> Result<Vec<(Key, Value)>, String> {
    let mut d = load()?;
    if let Ok(tag) = std::env::var("SMIX_DEFAULT_LOCALE")
        && !tag.trim().is_empty()
    {
        let lang = key::language(&tag)
            .ok_or_else(|| format!("SMIX_DEFAULT_LOCALE={tag:?} is not a language tag"))?;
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
/// device came up with when there are none.
pub(crate) async fn apply_at_boot(
    simctl: &SimctlClient,
    device: &str,
    id: &str,
) -> Result<(), crate::CliError> {
    let err = crate::CliError::Other;
    let platform = super::platform_of(device)?;
    let asked = for_boot(device, platform).map_err(err)?;
    if asked.is_empty() {
        let (read, _) = super::read(simctl, platform, id).await.map_err(err)?;
        let show = |k: Key| read.get(&k).map_or_else(|| "unknown".into(), Value::words);
        println!(
            "settings: {id} came up in language {}, region {} (no defaults on this machine: \
             `smix sim settings --default language=en region=US` sets them)",
            show(Key::Language),
            show(Key::Region)
        );
        return Ok(());
    }
    let missed = super::apply(simctl, platform, id, &asked)
        .await
        .map_err(err)?
        .missed;
    let applied: Vec<String> = asked
        .iter()
        .map(|(k, v)| format!("{}={}", k.name(), v.words()))
        .collect();
    println!(
        "settings: {id} took this machine's defaults: {}",
        applied.join(" ")
    );
    if missed.is_empty() {
        Ok(())
    } else {
        Err(err(format!("{id}: {}", missed.join("; "))))
    }
}
