//! `smix sim budget`: how much room this machine has for devices, and
//! whether there is enough for the ones about to be booted.
//!
//! A release's device tests boot a device beside the two the release
//! keeps running. On a machine where somebody else had a phone and a
//! tablet up, the boot inside a test was refused part way through the
//! run. Asked first, the answer comes before anything has run, and says
//! how much is missing.

use crate::CliError;
use crate::budget::{Class, Running, Verdict, decide, limits, machine, weighed};
use smix_capsule::budget::AvdHomeOnly;

/// What `smix sim budget` was given.
#[derive(clap::Args, Debug)]
pub(crate) struct BudgetArgs {
    /// A device about to be booted, by kind (repeatable): phone, tablet,
    /// tv, vision, watch, android-phone, android-tablet. Exits 1, saying
    /// what is short, when there is not room for all of them.
    #[arg(long = "need", value_parser = parse_class)]
    pub(crate) need: Vec<Class>,
    /// Wait for room for this device, by UDID, serial or alias, as `sim
    /// boot` does before it boots; none is needed when it is already up.
    /// Exits 0 once there is room, 1 when `--wait-ms` runs out first.
    #[arg(long, conflicts_with = "need")]
    pub(crate) device: Option<String>,
    /// How long `--device` waits for room, in milliseconds.
    #[arg(long = "wait-ms", default_value_t = 0, requires = "device")]
    pub(crate) wait_ms: u64,
}

fn parse_class(s: &str) -> Result<Class, String> {
    Ok(match s {
        "phone" => Class::Phone,
        "tablet" => Class::Tablet,
        "tv" => Class::Tv,
        "vision" => Class::Vision,
        "watch" => Class::Watch,
        "android-phone" => Class::AndroidPhone,
        "android-tablet" => Class::AndroidTablet,
        _ => {
            return Err(format!(
                "{s:?} is not a kind of device: phone, tablet, tv, vision, watch, \
                 android-phone, android-tablet"
            ));
        }
    })
}

/// What `smix sim budget --json` prints beside `ok`: the memory smix gives
/// to devices and how much of it running ones hold, what was asked for
/// that does not fit (empty when it all does), and whether
/// `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` counted by one AVD home and which
/// running emulators it left out.
fn fields(
    budget_gib: u64,
    used_gib: u64,
    short: &[&str],
    only: Option<&AvdHomeOnly>,
) -> serde_json::Map<String, serde_json::Value> {
    let not_counted: Vec<serde_json::Value> = only
        .map(|o| o.not_counted.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|e| serde_json::json!({ "serial": e.serial, "avd": e.avd }))
        .collect();
    crate::outcome::fields!({
        "room": {
            "budgetGib": budget_gib,
            "usedGib": used_gib,
            "freeGib": budget_gib.saturating_sub(used_gib),
        },
        "short": short,
        "avdHomeOnly": only.is_some(),
        "avdHome": only.map(|o| o.home.display().to_string()),
        "notCounted": not_counted,
    })
}

/// The line that says the budget counted one AVD home's emulators, and
/// names the running ones it left out.
fn avd_home_only_line(only: &AvdHomeOnly) -> String {
    let left: Vec<String> = only
        .not_counted
        .iter()
        .map(|e| match &e.serial {
            Some(serial) => format!("{serial} ({})", e.avd),
            None => format!("an emulator of {} with no port", e.avd),
        })
        .collect();
    let left = if left.is_empty() {
        "none".to_string()
    } else {
        left.join(", ")
    };
    format!(
        "SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1: counted only the emulators of AVD home {}; \
         running and not counted: {left}",
        only.home.display()
    )
}

/// Print the object: no room is this machine's doing, whatever holds it.
fn answer<E>(fits: &Result<(), E>, said: &serde_json::Map<String, serde_json::Value>) {
    match fits {
        Ok(()) => crate::outcome::print_read(true, said),
        Err(_) => crate::outcome::print_failed_read(smix_error::Cause::Host, said),
    }
}

/// Print the room, and check it against `args.need`.
pub(crate) async fn budget(args: BudgetArgs) -> Result<(), CliError> {
    let m = machine();
    let l = limits(m.total_gib).map_err(CliError::room_uncounted)?;
    if let Some(device) = &args.device {
        let fits =
            crate::budget::check_boot(device, std::time::Duration::from_millis(args.wait_ms)).await;
        let w = weighed().await?;
        let only = w.avd_home_only.as_ref();
        if crate::outcome::json() {
            let used: u64 = w.running.iter().map(|r| r.class.weight()).sum();
            let short: &[&str] = if fits.is_ok() { &[] } else { &[device] };
            answer(&fits, &fields(l.budget_gib, used, short, only));
        } else if let Some(only) = only {
            println!("{}", avd_home_only_line(only));
        }
        fits?;
        println!("room for: {device}");
        return Ok(());
    }
    let w = weighed().await?;
    let (up, only) = (w.running, w.avd_home_only);
    let used: u64 = up.iter().map(|r| r.class.weight()).sum();
    println!(
        "budget: {} GiB for devices, {used} held by {} running, {} free",
        l.budget_gib,
        up.len(),
        l.budget_gib.saturating_sub(used)
    );
    for r in &up {
        println!(
            "  {} ({}, about {} GiB){}",
            r.id,
            r.class.name(),
            r.class.weight(),
            match r.owner.as_deref() {
                _ if !r.serial_known => format!(" — {}", smix_capsule::budget::NO_SERIAL),
                Some(o) => format!(" — {o}"),
                None => " — no owner: booted without --owner or SMIX_OWNER".to_string(),
            }
        );
    }
    if let Some(only) = &only {
        println!("{}", avd_home_only_line(only));
    }
    let fits = room_for(&args.need, up, l.budget_gib, |c, r| decide(c, r, m, l));
    if crate::outcome::json() {
        let asked: Vec<&str> = args.need.iter().map(|c| c.name()).collect();
        let short: &[&str] = if fits.is_ok() { &[] } else { &asked };
        answer(&fits, &fields(l.budget_gib, used, short, only.as_ref()));
    }
    match fits {
        Ok(()) if args.need.is_empty() => Ok(()),
        Ok(()) => {
            println!("room for: {}", names(&args.need));
            Ok(())
        }
        // no room is this machine's doing, whatever holds it
        Err(why) => Err(CliError::host(format!(
            "no room for {}: {why}\n  shut one down (`smix status` lists them), or set \
             SMIX_DEVICE_BUDGET_GIB if this machine has more to give",
            names(&args.need)
        ))),
    }
}

/// Boot each of `need` in turn on paper: the first one refused says why.
/// A shortfall of memory is said in GiB.
fn room_for(
    need: &[Class],
    mut up: Vec<Running>,
    budget_gib: u64,
    decide: impl Fn(Class, &[Running]) -> Verdict,
) -> Result<(), String> {
    for (i, c) in need.iter().enumerate() {
        if let Verdict::Refuse(why) = decide(*c, &up) {
            let rest: u64 = need[i..].iter().map(|c| c.weight()).sum();
            let held: u64 = up.iter().map(|r| r.class.weight()).sum();
            let short = (held + rest).saturating_sub(budget_gib);
            let short = if short > 0 {
                format!("; short by {short} GiB")
            } else {
                String::new()
            };
            return Err(format!(
                "{why} (still to boot: {}, about {rest} GiB{short})",
                need.len() - i
            ));
        }
        up.push(Running {
            id: format!("the {} to be booted", c.name()),
            serial_known: true,
            avd: None,
            class: *c,
            owner: None,
            since: None,
        });
    }
    Ok(())
}

fn names(need: &[Class]) -> String {
    need.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{Limits, Machine};

    fn on(class: Class) -> Running {
        Running {
            id: "other".into(),
            serial_known: true,
            avd: None,
            class,
            owner: Some("someone".into()),
            since: None,
        }
    }

    fn check(need: &[Class], up: Vec<Running>, budget_gib: u64) -> Result<(), String> {
        let m = Machine {
            total_gib: Some(64),
            pressure_level: Some(1),
            free_percent: Some(50),
        };
        let l = Limits {
            budget_gib,
            heavy_alone: true,
        };
        room_for(need, up, budget_gib, |c, r| decide(c, r, m, l))
    }

    #[test]
    fn a_release_beside_somebody_elses_phone_and_tablet_is_told_before_it_starts() {
        // the release's own two, then somebody's phone and tablet
        let up = vec![
            on(Class::Phone),
            on(Class::AndroidPhone),
            on(Class::Phone),
            on(Class::Tablet),
        ];
        let e = check(&[Class::Phone], up, 38).unwrap_err();
        assert!(e.contains("about 34 of a 38 GiB budget"), "{e}");
        assert!(
            e.contains("still to boot: 1, about 9 GiB; short by 5 GiB"),
            "{e}"
        );
    }

    #[test]
    fn room_for_all_of_them_passes_and_each_counts_against_the_next() {
        assert!(
            check(
                &[Class::Phone, Class::AndroidPhone],
                vec![on(Class::Phone)],
                38
            )
            .is_ok()
        );
        // 9 running and 9 each: the fourth does not fit in 38
        let e = check(&[Class::Phone; 4], vec![on(Class::Phone)], 38).unwrap_err();
        assert!(
            e.contains("still to boot: 1, about 9 GiB; short by 7 GiB"),
            "{e}"
        );
    }

    #[test]
    fn a_kind_is_read_by_its_word_and_an_unknown_one_lists_them() {
        assert_eq!(parse_class("android-tablet"), Ok(Class::AndroidTablet));
        assert!(parse_class("pixel").unwrap_err().contains("android-phone"));
    }
}
