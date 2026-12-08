//! Whether this machine has room for one more device.
//!
//! Two tasks on one 64 GiB Mac once booted seven simulators — an Apple TV
//! and a Vision Pro among them — and four emulators. Load went to 1000,
//! memory filled, swap was down to 0.6 GiB, and every session and the
//! user's own screen nearly stopped. Each boot had been fine on its own.
//!
//! So a boot first weighs what is already running. Each kind of device
//! counts what it holds idle, measured on this machine's kind of hardware
//! (`phys_footprint` summed over its processes, rounded up, Vision Pro at
//! what a consumer saw with an app open). The sum may use 60% of physical
//! memory by default (`SMIX_DEVICE_BUDGET_GIB` to say otherwise), and a
//! Vision Pro or Apple TV runs alone (`SMIX_HEAVY_DEVICES_ALONE=0` to let
//! them share). Whatever the weights say, a machine already short — the
//! kernel reporting critical memory pressure, or under 15% of memory free
//! — boots nothing. Swap is not the measure: macOS grows it as it needs it
//! and keeps it until the pages are touched again, so a Mac that once
//! filled it reads "36 GiB in use" for days after the pressure is gone
//! (studio, 2026-11-05: 32 GiB in use, 52% free, no swapping, and every
//! boot refused until the rule changed).
//! Refused, the boot names what is running, whose it is and since when;
//! `--wait-ms` queues instead, for as long as it is given.

use smix_target::Host;
use std::process::Command;

mod running;
pub use running::running;

/// The kinds of device a boot weighs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// An iPhone simulator.
    Phone,
    /// An iPad simulator.
    Tablet,
    /// An Apple TV simulator.
    Tv,
    /// An Apple Vision simulator.
    Vision,
    /// An Apple Watch simulator.
    Watch,
    /// An Android phone emulator.
    AndroidPhone,
    /// An Android tablet emulator.
    AndroidTablet,
}

impl Class {
    /// GiB it holds idle.
    pub fn weight(self) -> u64 {
        match self {
            Class::Phone | Class::Tablet => 9,
            Class::Tv => 4,
            Class::Vision => 12,
            Class::Watch => 3,
            Class::AndroidPhone => 7,
            Class::AndroidTablet => 8,
        }
    }

    fn runs_alone(self) -> bool {
        match self {
            Class::Tv | Class::Vision => true,
            Class::Phone
            | Class::Tablet
            | Class::Watch
            | Class::AndroidPhone
            | Class::AndroidTablet => false,
        }
    }

    /// Human-readable device kind.
    pub fn name(self) -> &'static str {
        match self {
            Class::Phone => "iPhone",
            Class::Tablet => "iPad",
            Class::Tv => "Apple TV",
            Class::Vision => "Vision Pro",
            Class::Watch => "Apple Watch",
            Class::AndroidPhone => "Android phone",
            Class::AndroidTablet => "Android tablet",
        }
    }

    /// From a simulator's device type identifier.
    pub fn of_device_type(id: &str) -> Class {
        if id.contains("Apple-Vision") {
            Class::Vision
        } else if id.contains("Apple-TV") {
            Class::Tv
        } else if id.contains("iPad") {
            Class::Tablet
        } else if id.contains("Watch") {
            Class::Watch
        } else {
            Class::Phone
        }
    }

    /// From an AVD's `config.ini`.
    pub fn of_avd_config(ini: &str) -> Class {
        let device = ini
            .lines()
            .find_map(|l| {
                l.strip_prefix("hw.device.name")
                    .map(|v| v.trim_start_matches([' ', '=']).to_string())
            })
            .unwrap_or_default()
            .to_lowercase();
        if device.contains("tablet") {
            Class::AndroidTablet
        } else {
            Class::AndroidPhone
        }
    }
}

/// A device that is running.
#[derive(Debug, Clone)]
pub struct Running {
    /// UDID or emulator serial.
    pub id: String,
    /// Android virtual device name, when available.
    pub avd: Option<String>,
    /// Device memory class.
    pub class: Class,
    /// Owner recorded in the device ledger.
    pub owner: Option<String>,
    /// Time the ledger row was acquired.
    pub since: Option<String>,
}

/// The machine's memory as it stands.
#[derive(Debug, Clone, Copy)]
pub struct Machine {
    /// Physical memory in GiB.
    pub total_gib: Option<u64>,
    /// `kern.memorystatus_vm_pressure_level`: 1 normal, 2 warning, 4 critical.
    pub pressure_level: Option<u64>,
    /// Percentage reported free by the host.
    pub free_percent: Option<u64>,
}

/// The limits a boot is held to.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Maximum total device weight.
    pub budget_gib: u64,
    /// Whether TV and Vision simulators need exclusive use.
    pub heavy_alone: bool,
}

/// Admission decision for a prospective boot.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// The target fits.
    Boot,
    /// The machine cannot admit the target.
    Refuse(String),
}

fn describe(r: &Running) -> String {
    format!(
        "{} {} (owner {}, since {})",
        r.class.name(),
        r.id,
        r.owner
            .as_deref()
            .unwrap_or("— (booted without --owner or SMIX_OWNER)"),
        r.since.as_deref().unwrap_or("unknown")
    )
}

/// Whether `target` may boot now.
pub fn decide(target: Class, running: &[Running], m: Machine, l: Limits) -> Verdict {
    let listed = || running.iter().map(describe).collect::<Vec<_>>().join("; ");
    if l.heavy_alone && target.runs_alone() && !running.is_empty() {
        return Verdict::Refuse(format!(
            "a {} runs alone, and {} running: {}",
            target.name(),
            running.len(),
            listed()
        ));
    }
    if l.heavy_alone
        && let Some(alone) = running.iter().find(|r| r.class.runs_alone())
    {
        return Verdict::Refuse(format!("{} is running, and it runs alone", describe(alone)));
    }
    let used: u64 = running.iter().map(|r| r.class.weight()).sum();
    if used + target.weight() > l.budget_gib {
        return Verdict::Refuse(format!(
            "a {} needs about {} GiB; running devices hold about {used} of a {} GiB budget: {}",
            target.name(),
            target.weight(),
            l.budget_gib,
            listed()
        ));
    }
    if m.pressure_level.is_some_and(|p| p >= 4) {
        return Verdict::Refuse("the system reports critical memory pressure".into());
    }
    if let Some(f) = m.free_percent.filter(|f| *f < 15) {
        return Verdict::Refuse(format!("the machine has {f}% of memory free"));
    }
    Verdict::Boot
}

/// The limits from the environment, refusing a value that is not one.
pub fn limits(total_gib: Option<u64>) -> Result<Limits, String> {
    let budget_gib = match std::env::var("SMIX_DEVICE_BUDGET_GIB") {
        Ok(v) => v.parse::<u64>().ok().filter(|n| *n > 0).ok_or_else(|| {
            format!("SMIX_DEVICE_BUDGET_GIB={v:?}: expected a whole number of GiB")
        })?,
        Err(_) => total_gib.map(|t| t * 6 / 10).ok_or(
            "could not read this machine's memory (sysctl hw.memsize); \
             set SMIX_DEVICE_BUDGET_GIB to say how much devices may use",
        )?,
    };
    let heavy_alone = match std::env::var("SMIX_HEAVY_DEVICES_ALONE").as_deref() {
        Err(_) | Ok("1") => true,
        Ok("0") => false,
        Ok(v) => return Err(format!("SMIX_HEAVY_DEVICES_ALONE={v:?}: expected 0 or 1")),
    };
    Ok(Limits {
        budget_gib,
        heavy_alone,
    })
}

fn sysctl(name: &str) -> Option<String> {
    let out = Command::new("sysctl").args(["-n", name]).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn parse_free_percent(s: &str) -> Option<u64> {
    s.lines()
        .find_map(|l| l.strip_prefix("System-wide memory free percentage:"))
        .and_then(|v| v.trim().trim_end_matches('%').parse().ok())
}

/// Read current host memory and pressure.
pub fn machine() -> Machine {
    let pressure = Command::new("memory_pressure").output().ok();
    Machine {
        total_gib: sysctl("hw.memsize")
            .and_then(|v| v.parse::<u64>().ok())
            .map(|b| b >> 30),
        pressure_level: sysctl("kern.memorystatus_vm_pressure_level").and_then(|v| v.parse().ok()),
        free_percent: pressure
            .and_then(|o| parse_free_percent(&String::from_utf8_lossy(&o.stdout))),
    }
}

fn avd_class(avd: &str) -> Class {
    // an AVD whose config cannot be read is weighed as the heavier kind
    match avd_home()
        .and_then(|d| std::fs::read_to_string(d.join(format!("{avd}.avd/config.ini"))).ok())
    {
        Some(ini) => Class::of_avd_config(&ini),
        None => Class::AndroidTablet,
    }
}

/// Where the emulator keeps its AVDs: `ANDROID_AVD_HOME`, else
/// `~/.android/avd`.
pub fn avd_home() -> Option<std::path::PathBuf> {
    std::env::var_os("ANDROID_AVD_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".android/avd"))
        })
}

/// What a `sim boot` of `device_ref` would add, or `None` when it adds
/// nothing to weigh: the device is already running, it is a physical
/// device, or nothing resolves it (the boot itself then says so).
fn target_of(host: &Host, device_ref: &str, running: &[Running]) -> Option<Class> {
    use smix_simctl::registry::DeviceKind;
    let registered = host.registered(device_ref);
    match registered.as_ref().map(|s| s.kind) {
        Some(DeviceKind::Emulator) => {
            let avd = registered.as_ref()?.avd_name()?.to_string();
            let up = running
                .iter()
                .any(|r| r.avd.as_deref() == Some(avd.as_str()));
            (!up).then(|| avd_class(&avd))
        }
        Some(DeviceKind::PhysicalIos) | Some(DeviceKind::PhysicalAndroid) => None,
        Some(DeviceKind::Simulator) | None => {
            let udid = registered
                .map(|s| s.udid.clone())
                .unwrap_or_else(|| device_ref.to_string());
            if running.iter().any(|r| r.id.eq_ignore_ascii_case(&udid)) {
                return None;
            }
            let devices = host.simulators().ok()?;
            let d = devices
                .iter()
                .find(|d| d.udid.eq_ignore_ascii_case(&udid))?;
            Some(Class::of_device_type(&d.device_type_identifier))
        }
    }
}

/// Weigh a new boot against the host inventory. A running target adds no weight.
pub fn check_boot(host: &Host, device_ref: &str) -> Result<Verdict, String> {
    let up = running(host)?;
    let Some(target) = target_of(host, device_ref, &up) else {
        return Ok(Verdict::Boot);
    };
    let m = machine();
    Ok(decide(target, &up, m, limits(m.total_gib)?))
}

/// Explain a refused boot with the same recovery steps at every entry point.
pub fn refusal(why: &str) -> String {
    format!(
        "not booting: {why}.\n  shut one down (`smix status` lists them, \
             `smix cleanup --owner <task>` takes a task's), or wait with --wait-ms <ms>"
    )
}
/// Require room before starting a simulator through an entry point without a wait option.
pub fn require_room(host: &Host, device: &str) -> Result<(), String> {
    match check_boot(host, device)? {
        Verdict::Boot => Ok(()),
        Verdict::Refuse(why) => Err(refusal(&why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, class: Class, owner: &str) -> Running {
        Running {
            id: id.into(),
            avd: None,
            class,
            owner: Some(owner.into()),
            since: Some("2026-11-03T07:00:00Z".into()),
        }
    }

    const ROOMY: Machine = Machine {
        total_gib: Some(64),
        pressure_level: Some(1),
        free_percent: Some(60),
    };
    const LIMITS: Limits = Limits {
        budget_gib: 38,
        heavy_alone: true,
    };

    #[test]
    fn a_boot_within_the_budget_goes_ahead() {
        let running = [
            run("SIM-1", Class::Phone, "a"),
            run("emulator-5554", Class::AndroidPhone, "b"),
        ];
        assert_eq!(
            decide(Class::Tablet, &running, ROOMY, LIMITS),
            Verdict::Boot
        );
    }

    #[test]
    fn past_the_budget_it_is_refused_naming_what_runs_and_whose() {
        let running = [
            run("SIM-1", Class::Phone, "task-a"),
            run("SIM-2", Class::Tablet, "task-a"),
            run("SIM-3", Class::Phone, "task-b"),
            run("emulator-5554", Class::AndroidPhone, "task-b"),
        ];
        let Verdict::Refuse(why) = decide(Class::Phone, &running, ROOMY, LIMITS) else {
            panic!()
        };
        assert!(why.contains("hold about 34 of a 38 GiB budget"), "{why}");
        assert!(
            why.contains("iPhone SIM-1 (owner task-a, since 2026-11-03T07:00:00Z)"),
            "{why}"
        );
    }

    #[test]
    fn a_vision_pro_or_apple_tv_runs_alone() {
        let one = [run("SIM-1", Class::Phone, "a")];
        assert!(
            matches!(decide(Class::Vision, &one, ROOMY, LIMITS), Verdict::Refuse(w) if w.contains("runs alone"))
        );
        let tv = [run("SIM-TV", Class::Tv, "a")];
        assert!(
            matches!(decide(Class::Phone, &tv, ROOMY, LIMITS), Verdict::Refuse(w) if w.contains("runs alone"))
        );
        let shared = Limits {
            heavy_alone: false,
            ..LIMITS
        };
        assert_eq!(decide(Class::Vision, &one, ROOMY, shared), Verdict::Boot);
    }

    #[test]
    fn swap_left_in_use_after_pressure_has_passed_does_not_refuse() {
        // studio on 2026-11-05: 32 GiB of swap still in use from earlier,
        // 52% free, the kernel at warning and not swapping
        let after = Machine {
            pressure_level: Some(2),
            free_percent: Some(52),
            ..ROOMY
        };
        assert!(matches!(
            decide(Class::Phone, &[], after, LIMITS),
            Verdict::Boot
        ));
    }

    #[test]
    fn a_machine_already_short_boots_nothing() {
        let critical = Machine {
            pressure_level: Some(4),
            ..ROOMY
        };
        assert!(
            matches!(decide(Class::Phone, &[], critical, LIMITS), Verdict::Refuse(w) if w.contains("critical memory pressure"))
        );
        let low_free = Machine {
            free_percent: Some(9),
            ..ROOMY
        };
        assert!(
            matches!(decide(Class::Phone, &[], low_free, LIMITS), Verdict::Refuse(w) if w.contains("9% of memory"))
        );
    }

    #[test]
    fn device_kinds_and_machine_readings_are_parsed() {
        assert_eq!(
            Class::of_device_type("com.apple.CoreSimulator.SimDeviceType.Apple-Vision-Pro-4K"),
            Class::Vision
        );
        assert_eq!(
            Class::of_device_type(
                "com.apple.CoreSimulator.SimDeviceType.Apple-TV-4K-4th-generation-4K"
            ),
            Class::Tv
        );
        assert_eq!(
            Class::of_device_type("com.apple.CoreSimulator.SimDeviceType.iPad-Pro-11-inch-M5-12GB"),
            Class::Tablet
        );
        assert_eq!(
            Class::of_device_type("com.apple.CoreSimulator.SimDeviceType.iPhone-17"),
            Class::Phone
        );
        assert_eq!(
            Class::of_avd_config("hw.device.name = pixel_tablet\nhw.ramSize=4096"),
            Class::AndroidTablet
        );
        assert_eq!(
            Class::of_avd_config("hw.device.name=pixel_9"),
            Class::AndroidPhone
        );
        assert_eq!(
            parse_free_percent("...\nSystem-wide memory free percentage: 65%\n"),
            Some(65)
        );
    }
}
