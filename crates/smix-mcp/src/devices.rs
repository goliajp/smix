//! What `smix_devices` lists: the simulators, the running Android emulators
//! and the devices this machine registered, and which of them `smix_use`
//! takes.

use std::collections::BTreeMap;

use serde::Serialize;
use smix_simctl::registry::{DeviceKind, EmulatorAddress, RegisteredSim};
use smix_target::{Host, Platform, Sources};

use crate::session::{drives, emulator_away};

/// One device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// Its UDID or serial; none for an emulator that is not up, whose
    /// serial is a port another one can take.
    pub udid: Option<String>,
    /// Its name; an emulator's is its AVD's.
    pub name: String,
    /// What simctl or adb says of it; none where neither was asked.
    pub state: Option<String>,
    /// `simulator`, `emulator`, `physical-ios` or `physical-android`.
    pub kind: &'static str,
    /// `ios` or `android`.
    pub platform: &'static str,
    /// Its name in this machine's registry.
    pub alias: Option<String>,
    /// Whether `smix_use` takes it, as far as listing it can tell: whether
    /// another session holds it is not read here.
    pub usable: bool,
    /// Why it is not usable.
    pub why: Option<String>,
}

/// The devices, and the lists that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    /// The devices read.
    pub rows: Vec<Row>,
    /// One sentence for each list that was not read.
    pub not_read: Vec<String>,
}

fn row(kind: DeviceKind, udid: Option<String>, name: &str) -> Row {
    Row {
        udid,
        name: name.to_string(),
        state: None,
        kind: kind.word(),
        platform: match Platform::of(kind) {
            Platform::Ios => "ios",
            Platform::Android => "android",
        },
        alias: None,
        usable: true,
        why: None,
    }
}

impl Row {
    fn refused(mut self, why: Option<String>) -> Self {
        self.usable = why.is_none();
        self.why = why;
        self
    }
}

/// The devices `host` can name. A phone is listed only when it is
/// registered: one adb or a cable shows is somebody's own. `fenced` says why
/// smix will not drive a running device, `None` when it will.
pub fn devices_listed<S: Sources>(
    host: &Host<S>,
    fenced: impl Fn(&str) -> Option<String>,
) -> Listed {
    let mut listed = Listed::default();
    simulators(host, &fenced, &mut listed);
    emulators(host, &fenced, &mut listed);
    for (alias, sim) in registered(host, DeviceKind::is_physical) {
        let mut phone = row(sim.kind, Some(sim.udid.clone()), &sim.device_name);
        phone.alias = Some(alias.to_string());
        listed
            .rows
            .push(phone.refused(drives(sim.kind, alias).err()));
    }
    listed
}

fn registered<S: Sources>(
    host: &Host<S>,
    of: impl Fn(DeviceKind) -> bool,
) -> impl Iterator<Item = (&str, &RegisteredSim)> {
    let rows = host.registry().registry.all();
    rows.filter(move |(_, sim)| of(sim.kind))
}

fn simulators<S: Sources>(
    host: &Host<S>,
    fenced: &impl Fn(&str) -> Option<String>,
    listed: &mut Listed,
) {
    let here = match host.simulators() {
        Ok(here) => here,
        Err(e) => {
            let said = format!("the iOS simulators could not be read: {e}");
            listed.not_read.push(said);
            return;
        }
    };
    let mut aliases = BTreeMap::new();
    for (alias, sim) in registered(host, |k| k == DeviceKind::Simulator) {
        let udid = sim.udid.to_ascii_uppercase();
        let known = here.iter().find(|d| d.udid.eq_ignore_ascii_case(&udid));
        if known.is_some_and(|d| d.is_available) {
            aliases.entry(udid).or_insert(alias);
            continue;
        }
        let mut gone = row(sim.kind, Some(sim.udid.clone()), &sim.device_name);
        gone.state = known.map(|d| d.state.clone());
        gone.alias = Some(alias.to_string());
        let why = "simctl does not list it as available".to_string();
        listed.rows.push(gone.refused(Some(why)));
    }
    for d in here.iter().filter(|d| d.is_available) {
        let mut one = row(DeviceKind::Simulator, Some(d.udid.clone()), &d.name);
        one.state = Some(d.state.clone());
        one.alias = aliases
            .get(&d.udid.to_ascii_uppercase())
            .map(ToString::to_string);
        // one that is off is booted by smix, which then answers for it
        let up = d.state == "Booted";
        let why = up.then(|| fenced(&d.udid)).flatten();
        listed.rows.push(one.refused(why));
    }
}

fn emulators<S: Sources>(
    host: &Host<S>,
    fenced: &impl Fn(&str) -> Option<String>,
    listed: &mut Listed,
) {
    let read = host.live_emulators().and_then(|live| {
        let known = registered(host, |k| k == DeviceKind::Emulator)
            .map(|(alias, sim)| Ok((alias, sim, host.emulator_address(sim)?)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok((live, known))
    });
    let (live, known) = match read {
        Ok(read) => read,
        Err(e) => {
            let said = format!("the Android emulators could not be read: {e}");
            listed.not_read.push(said);
            return;
        }
    };
    let mut aliases = BTreeMap::new();
    for (alias, sim, address) in &known {
        match address {
            EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } => {
                aliases.entry(serial).or_insert(alias);
            }
            EmulatorAddress::NotRunning { .. }
            | EmulatorAddress::NotAnswering { .. }
            | EmulatorAddress::NoIdentityRecorded { .. } => {
                let mut away = row(sim.kind, None, &sim.device_name);
                away.alias = Some(alias.to_string());
                let why = Some(emulator_away(alias, address));
                listed.rows.push(away.refused(why));
            }
        }
    }
    for (serial, avd) in live {
        let mut one = row(DeviceKind::Emulator, Some(serial.clone()), avd);
        one.state = Some("device".to_string());
        one.alias = aliases.get(serial).map(ToString::to_string);
        listed.rows.push(one.refused(fenced(serial)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::{MergedRegistry, SimRegistry};
    use smix_simctl::{DeviceControlError, SimctlDevice};
    use smix_target::{AdbError, EmulatorProcess, ListedDevice};

    const SIM: &str = "0A000000-0000-4000-8000-0000000005C1";
    const UP: &str = "0A000000-0000-4000-8000-0000000005C2";
    const OLD: &str = "0A000000-0000-4000-8000-0000000005C3";

    /// Two simulators, one of them booted, and one that cannot boot; two
    /// emulators; and adb's list, which shows two phones beside them.
    struct Here {
        reads: bool,
    }

    impl Here {
        fn read<T>(&self, list: T) -> Result<T, AdbError> {
            if self.reads {
                return Ok(list);
            }
            Err(AdbError::TimedOut {
                subcommand: "devices".into(),
                serial: None,
                after: std::time::Duration::from_secs(10),
            })
        }
    }

    impl Sources for Here {
        fn simulators(&self) -> Result<Vec<SimctlDevice>, DeviceControlError> {
            let one = |udid: &str, state: &str, available: bool| -> SimctlDevice {
                serde_json::from_value(serde_json::json!({"udid": udid, "name": "iPhone",
                    "state": state, "isAvailable": available}))
                .unwrap()
            };
            Ok(vec![
                one(SIM, "Shutdown", true),
                one(UP, "Booted", true),
                one(OLD, "Shutdown", false),
            ])
        }
        fn adb_serials(&self) -> Result<Vec<String>, AdbError> {
            let all = [
                "emulator-6600",
                "emulator-6602",
                "R5CT0000FAKE",
                "R5CT0000REAL",
            ];
            self.read(all.map(String::from).to_vec())
        }
        fn live_emulators(&self) -> Result<Vec<(String, String)>, AdbError> {
            let up = [("emulator-6600", "ours"), ("emulator-6602", "theirs")];
            self.read(up.map(|(s, avd)| (s.into(), avd.into())).to_vec())
        }
        fn listed_emulators(&self) -> Result<Vec<ListedDevice>, AdbError> {
            self.read(Vec::new())
        }
        fn emulator_processes(&self) -> Result<Vec<EmulatorProcess>, AdbError> {
            Ok(Vec::new())
        }
    }

    fn listed(reads: bool) -> Listed {
        let mut reg = SimRegistry::default();
        for (alias, kind, udid, avd) in [
            ("mine", "emulator", "emulator-6554", Some("ours")),
            ("off", "emulator", "emulator-6600", Some("not-up")),
            ("handset", "physicalIos", "FAKE-IPHONE", None),
            ("pixel", "physicalAndroid", "R5CT0000REAL", None),
            ("bare", "simulator", SIM, None),
            ("retired", "simulator", OLD, None),
        ] {
            let row = serde_json::json!({"deviceName": format!("name of {alias}"), "kind": kind,
                "udid": udid, "runtime": "", "deviceType": "", "avdName": avd});
            reg.insert(alias, serde_json::from_value(row).unwrap());
        }
        let mut view = MergedRegistry::default();
        view.registry = reg;
        // what the ledger answers for: one emulator, and neither simulator
        let fenced =
            |id: &str| (id != "emulator-6600").then(|| format!("{id} was not started by smix"));
        devices_listed(&Host::with(view, None, Here { reads }), fenced)
    }

    #[test]
    fn a_device_is_listed_with_its_kind_and_whether_it_can_be_used() {
        let here = listed(true);
        assert_eq!(here.not_read, Vec::<String>::new());
        let mut said = Vec::new();
        for row in &here.rows {
            assert_eq!(row.usable, row.why.is_none(), "{row:?}");
            let platform = match row.kind {
                "simulator" | "physical-ios" => "ios",
                _ => "android",
            };
            assert_eq!(row.platform, platform, "{row:?}");
            let (udid, alias) = (row.udid.as_deref(), row.alias.as_deref());
            said.push((udid, alias, row.kind, row.state.as_deref(), row.usable));
        }
        assert_eq!(
            said,
            [
                (
                    Some(OLD),
                    Some("retired"),
                    "simulator",
                    Some("Shutdown"),
                    false
                ),
                (Some(SIM), Some("bare"), "simulator", Some("Shutdown"), true),
                (Some(UP), None, "simulator", Some("Booted"), false),
                (None, Some("off"), "emulator", None, false),
                (
                    Some("emulator-6600"),
                    Some("mine"),
                    "emulator",
                    Some("device"),
                    true
                ),
                (
                    Some("emulator-6602"),
                    None,
                    "emulator",
                    Some("device"),
                    false
                ),
                (
                    Some("FAKE-IPHONE"),
                    Some("handset"),
                    "physical-ios",
                    None,
                    false
                ),
                (
                    Some("R5CT0000REAL"),
                    Some("pixel"),
                    "physical-android",
                    None,
                    true
                ),
            ]
        );
        let why = |at: usize| here.rows[at].why.as_deref().expect("a reason");
        assert!(
            why(3).contains("`smix sim boot --device off`"),
            "{}",
            why(3)
        );
        assert!(why(5).contains("not started by smix"), "{}", why(5));
        assert!(why(6).contains("a physical iPhone or iPad"), "{}", why(6));
    }

    #[test]
    fn a_list_that_was_not_read_leaves_the_others() {
        let here = listed(false);
        let kinds: Vec<&str> = here.rows.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                "simulator",
                "simulator",
                "simulator",
                "physical-ios",
                "physical-android"
            ]
        );
        assert_eq!(here.not_read.len(), 1, "{:?}", here.not_read);
        assert!(here.not_read[0].contains("adb"), "{:?}", here.not_read);
    }
}
