use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use smix_simctl::registry::{DeviceKind, MergedRegistry, RegisteredSim, SimRegistry};

use smix_simctl::{DeviceControlError, SimctlDevice};

use crate::{AdbError, Ask, Host, NoPlatform, Platform, PortFrom, Sources, TargetError};

mod a_list_adb_did_not_give;
mod a_list_simctl_did_not_give;
mod an_emulator_here_and_not_answering;

const SIM: &str = "0A000000-0000-4000-8000-000000000001";
const SIM_UNREGISTERED: &str = "0A000000-0000-4000-8000-000000000002";
const PHONE: &str = "R0000000001";

/// What a test says is running, and how often each was asked.
#[derive(Default)]
struct Fake {
    sims: Vec<&'static str>,
    /// simctl gives no answer
    simctl_silent: bool,
    adb: Vec<&'static str>,
    /// adb has not answered when its time is up
    adb_silent: bool,
    live: Vec<(&'static str, &'static str)>,
    /// every emulator row of `adb devices`: serial, state, the AVD it named
    listed: Vec<(&'static str, &'static str, Option<&'static str>)>,
    /// emulator processes: pid, AVD, console port
    processes: Vec<(u32, &'static str, Option<&'static str>)>,
    /// what adb gives for that list instead
    second_look_fails: Option<fn() -> AdbError>,
    asked_listed: AtomicU32,
    asked_sims: AtomicU32,
    asked_adb: AtomicU32,
    asked_live: AtomicU32,
    /// the process table gives no answer
    ps_silent: bool,
}

fn ran_out() -> AdbError {
    AdbError::TimedOut {
        subcommand: "devices".into(),
        serial: None,
        after: smix_adb::bounded::SERVER_BOUND,
    }
}

impl Sources for &Fake {
    fn simulators(&self) -> Result<Vec<SimctlDevice>, DeviceControlError> {
        self.asked_sims.fetch_add(1, Relaxed);
        if self.simctl_silent {
            return Err(DeviceControlError::Spawn(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "xcrun simctl list devices -j gave no answer within 10s",
            )));
        }
        Ok(self
            .sims
            .iter()
            .map(|u| {
                serde_json::from_value(serde_json::json!({
                    "udid": u, "name": "sim", "state": "Booted", "isAvailable": true,
                }))
                .expect("a simctl row")
            })
            .collect())
    }
    fn adb_serials(&self) -> Result<Vec<String>, AdbError> {
        self.asked_adb.fetch_add(1, Relaxed);
        if self.adb_silent {
            return Err(ran_out());
        }
        Ok(self.adb.iter().map(|s| s.to_string()).collect())
    }
    fn live_emulators(&self) -> Result<Vec<(String, String)>, AdbError> {
        self.asked_live.fetch_add(1, Relaxed);
        if self.adb_silent {
            return Err(ran_out());
        }
        Ok(self
            .live
            .iter()
            .map(|(s, a)| (s.to_string(), a.to_string()))
            .collect())
    }
    fn listed_emulators(&self) -> Result<Vec<crate::ListedDevice>, AdbError> {
        self.asked_listed.fetch_add(1, Relaxed);
        if let Some(why) = self.second_look_fails {
            return Err(why());
        }
        Ok(self
            .listed
            .iter()
            .map(|(serial, state, avd)| crate::ListedDevice {
                serial: serial.to_string(),
                state: state.to_string(),
                avd: avd.map(str::to_string),
                // a phone has no AVD to read; only an emulator's can go unread
                name_unread: (serial.starts_with("emulator-") && avd.is_none()).then(|| {
                    smix_adb::NameUnread::NoAnswer {
                        serial: serial.to_string(),
                        after: smix_adb::AVD_NAME_BOUND,
                    }
                }),
            })
            .collect())
    }
    fn emulator_processes(&self) -> Vec<crate::EmulatorProcess> {
        self.processes
            .iter()
            .map(|(pid, avd, port)| crate::EmulatorProcess {
                pid: *pid,
                avd: avd.to_string(),
                port: port.map(str::to_string),
            })
            .collect()
    }
    fn probe(
        &self,
        recorded: &smix_lease::ProcIdentity,
    ) -> Result<smix_lease::HolderProbe, smix_lease::procinfo::ProcUnreadable> {
        if self.ps_silent {
            return Err(smix_lease::procinfo::ProcUnreadable("ps: EIO".into()));
        }
        smix_lease::holder::probe_checked(recorded)
    }
}

fn row(json: serde_json::Value) -> RegisteredSim {
    serde_json::from_value(json).expect("a registry row")
}

fn registry() -> MergedRegistry {
    let mut reg = SimRegistry::default();
    reg.insert(
        "iphone",
        row(serde_json::json!({
            "deviceName": "iPhone Test", "kind": "simulator", "udid": SIM,
            "runtime": "r", "deviceType": "t", "runnerPort": 22300,
        })),
    );
    reg.insert(
        "pixel",
        row(serde_json::json!({
            "deviceName": "Pixel Test", "kind": "emulator", "udid": "emulator-6554",
            "runtime": "", "deviceType": "", "avdName": "pixel_avd",
        })),
    );
    reg.insert(
        "phone",
        row(serde_json::json!({
            "deviceName": "Phone Test", "kind": "physicalAndroid", "udid": PHONE,
            "runtime": "", "deviceType": "",
        })),
    );
    MergedRegistry {
        registry: reg,
        ..MergedRegistry::default()
    }
}

fn host(fake: &Fake) -> Host<&Fake> {
    Host::with(registry(), None, fake)
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn every_name_of_a_device_leads_to_it() {
    let fake = Fake {
        live: vec![("emulator-6556", "pixel_avd")],
        ..Fake::default()
    };
    let h = host(&fake);
    for name in ["iphone", "iPhone Test", SIM, &SIM.to_ascii_lowercase()] {
        assert_eq!(h.address(name).unwrap().id, SIM, "{name}");
    }
    // the AVD took another port this time: the alias follows it
    let pixel = h.address("pixel").unwrap();
    assert_eq!(pixel.id, "emulator-6556");
    assert_eq!(pixel.moved_from.as_deref(), Some("emulator-6554"));
    assert_eq!(
        h.names("pixel"),
        set(&[
            "pixel",
            "PIXEL",
            "emulator-6554",
            "EMULATOR-6554",
            "Pixel Test",
            "emulator-6556"
        ])
    );
}

#[test]
fn a_phone_nobody_registered_is_refused_and_a_registered_one_is_not() {
    let fake = Fake::default();
    let h = host(&fake);
    assert!(matches!(
        h.address("R9999999999"),
        Err(TargetError::Unknown { .. })
    ));
    let unknown = h.address("R9999999999").unwrap_err().to_string();
    assert!(unknown.contains("recorded aliases"), "{unknown}");
    assert!(unknown.contains("smix sim register"), "{unknown}");
    let phone = h.address(PHONE).unwrap();
    assert_eq!(
        (phone.id.as_str(), phone.kind),
        (PHONE, DeviceKind::PhysicalAndroid)
    );
    // a UDID simctl does not list and nothing registered
    assert!(matches!(
        h.address(SIM_UNREGISTERED),
        Err(TargetError::NotAddressable(_))
    ));
}

#[test]
fn a_raw_simulator_or_emulator_needs_no_registration() {
    let fake = Fake {
        sims: vec![SIM_UNREGISTERED],
        ..Fake::default()
    };
    let h = host(&fake);
    assert_eq!(
        h.address(SIM_UNREGISTERED).unwrap().kind,
        DeviceKind::Simulator
    );
    assert_eq!(
        h.address("emulator-6600").unwrap().kind,
        DeviceKind::Emulator
    );
}

#[test]
fn an_emulator_alias_whose_avd_is_not_running_is_refused() {
    let fake = Fake::default();
    assert!(matches!(
        host(&fake).address("pixel"),
        Err(TargetError::Emulator { .. })
    ));
}

#[test]
fn the_port_comes_from_the_first_rung_that_says() {
    let fake = Fake {
        adb: vec!["emulator-6600"],
        ..Fake::default()
    };
    let h = host(&fake);
    let at = |ask: Ask<'_>| {
        let t = h.target(&ask).unwrap();
        (t.port, t.port_from, t.platform)
    };
    let dev = |d| Ask {
        device: Some(d),
        ..Ask::default()
    };
    assert_eq!(
        at(Ask {
            port: Some(1),
            env_port: Some(2),
            ..dev("iphone")
        }),
        (1, PortFrom::Flag, Platform::Ios)
    );
    assert_eq!(
        at(Ask {
            env_port: Some(2),
            ..dev("iphone")
        }),
        (2, PortFrom::Env, Platform::Ios)
    );
    assert_eq!(
        at(dev("iphone")),
        (22300, PortFrom::Registry, Platform::Ios)
    );
    assert_eq!(
        at(dev("phone")),
        (28080, PortFrom::Default, Platform::Android)
    );
    assert_eq!(
        at(dev("emulator-6600")),
        (28080, PortFrom::Default, Platform::Android)
    );
    assert_eq!(
        at(Ask::default()),
        (22087, PortFrom::Default, Platform::Ios)
    );
}

#[test]
fn a_device_nothing_classifies_needs_a_platform() {
    let fake = Fake::default();
    let h = host(&fake);
    let ask = Ask {
        device: Some("emulator-5700"),
        ..Ask::default()
    };
    assert!(matches!(
        h.target(&ask),
        Err(TargetError::NoPlatform(NoPlatform::Device(_)))
    ));
    let said = Ask {
        platform: Some(Platform::Android),
        ..ask
    };
    assert_eq!(h.target(&said).unwrap().platform, Platform::Android);
}

#[test]
fn a_port_two_platforms_are_registered_on_is_refused_without_a_device() {
    let mut reg = registry();
    reg.registry.insert(
        "tablet",
        row(serde_json::json!({
            "deviceName": "Tablet", "kind": "emulator", "udid": "emulator-6560",
            "runtime": "", "deviceType": "", "runnerPort": 22300,
        })),
    );
    let fake = Fake::default();
    let h = Host::with(reg, None, &fake);
    let ask = Ask {
        port: Some(22300),
        ..Ask::default()
    };
    assert!(matches!(
        h.target(&ask),
        Err(TargetError::NoPlatform(NoPlatform::MixedPort(22300)))
    ));
}

// red when a list that ran out of time is read as one without the device
#[test]
fn an_adb_that_did_not_answer_has_not_said_the_device_is_absent() {
    let silent = Fake {
        adb_silent: true,
        ..Fake::default()
    };
    let h = host(&silent);
    let why = h.adb_knows("emulator-6600").expect_err("not known");
    assert_eq!(why.to_string(), "adb devices did not answer in 30 s");
    let ask = Ask {
        device: Some("emulator-6600"),
        ..Ask::default()
    };
    let refused = h.target(&ask).expect_err("nothing says what it is");
    assert!(
        matches!(
            refused,
            TargetError::NoPlatform(NoPlatform::AdbUnanswered { .. })
        ),
        "{refused:?}"
    );
    let refused = refused.to_string();
    assert!(refused.contains("did not answer in 30 s"), "{refused}");
    assert!(!refused.contains("neither adb nor"), "{refused}");
    let said = Ask {
        platform: Some(Platform::Android),
        ..ask
    };
    assert!(h.target(&said).is_ok(), "the platform was said");
    assert_eq!(silent.asked_adb.load(Relaxed), 1);
    let absent = Fake::default();
    assert!(matches!(
        host(&absent).adb_knows("emulator-6600"),
        Ok(false)
    ));
}

#[test]
fn one_host_asks_each_tool_at_most_once() {
    let fake = Fake {
        sims: vec![SIM_UNREGISTERED],
        adb: vec!["emulator-6600"],
        live: vec![("emulator-6554", "pixel_avd")],
        ..Fake::default()
    };
    let h = host(&fake);
    for _ in 0..3 {
        h.address(SIM_UNREGISTERED).unwrap();
        h.address("pixel").unwrap();
        h.names("pixel");
        h.kind_of("emulator-6600").unwrap();
        h.target(&Ask {
            device: Some("emulator-6600"),
            ..Ask::default()
        })
        .unwrap();
    }
    assert_eq!(
        (
            fake.asked_sims.load(Relaxed),
            fake.asked_adb.load(Relaxed),
            fake.asked_live.load(Relaxed)
        ),
        (1, 1, 1)
    );
}

#[test]
fn a_registered_name_is_answered_without_asking_any_tool() {
    let fake = Fake::default();
    let h = host(&fake);
    h.address("iphone").unwrap();
    h.target(&Ask {
        device: Some("iphone"),
        ..Ask::default()
    })
    .unwrap();
    assert_eq!(
        (
            fake.asked_sims.load(Relaxed),
            fake.asked_adb.load(Relaxed),
            fake.asked_live.load(Relaxed)
        ),
        (0, 0, 0)
    );
}

#[test]
fn an_emulator_alias_reads_the_runner_from_its_current_serial() {
    let t = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(t.path());
    for (serial, port) in [("emulator-6554", 22400), ("emulator-6556", 22600)] {
        let runner = smix_lease::Resource::Runner {
            port,
            proc: smix_lease::store::identify_self(),
            bundle: None,
            log: None,
        };
        smix_lease::store::add_resource(&leases, serial, runner).expect("live runner");
    }
    let fake = Fake {
        live: vec![
            ("emulator-6554", "another_avd"),
            ("emulator-6556", "pixel_avd"),
        ],
        ..Default::default()
    };
    let h = Host::with(registry(), Some(leases), &fake);
    assert_eq!(h.recorded_runner_port("pixel").unwrap(), Some(22600));
    assert_eq!(
        h.recorded_runner_port("emulator-6554").unwrap(),
        Some(22400)
    );
}

#[test]
fn a_live_runner_in_the_ledger_comes_before_the_registered_port_and_a_gone_one_does_not() {
    let t = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(t.path());
    let runner = |proc| smix_lease::Resource::Runner {
        port: 22400,
        proc,
        bundle: None,
        log: None,
    };
    let fake = Fake::default();
    let ask = Ask {
        device: Some("iphone"),
        ..Ask::default()
    };
    // this process is the runner the ledger names
    smix_lease::store::add_resource(&leases, SIM, runner(smix_lease::store::identify_self()))
        .expect("ledger row");
    let h = Host::with(registry(), Some(leases.clone()), &fake);
    let live = h.target(&ask).unwrap();
    assert_eq!((live.port, live.port_from), (22400, PortFrom::Ledger));
    // a recorded process that is not the one at that pid any more
    let mut gone = smix_lease::store::identify_self();
    gone.started_at = "Thu Jan  1 00:00:00 1970".into();
    smix_lease::store::add_resource(&leases, SIM, runner(gone)).expect("ledger row");
    let h = Host::with(registry(), Some(leases), &fake);
    let stale = h.target(&ask).unwrap();
    assert_eq!((stale.port, stale.port_from), (22300, PortFrom::Registry));
}

#[test]
fn an_unclassified_device_is_told_how_to_be_classified() {
    let fake = Fake::default();
    let err = host(&fake)
        .platform(
            &Ask {
                device: Some("emulator-5701"),
                ..Ask::default()
            },
            1,
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("register") && err.contains("--platform"),
        "{err}"
    );
}

/// A consumer dialled by port (`--runner-port 22088`, no device): the devices
/// registered on that port say which platform it is.
#[test]
fn with_no_device_the_ports_registered_devices_decide() {
    let fake = Fake::default();
    let h = host(&fake);
    let by_port = |port| {
        h.platform(
            &Ask {
                port: Some(port),
                ..Ask::default()
            },
            port,
        )
    };
    assert_eq!(by_port(22300), Ok(Platform::Ios), "one simulator holds it");
    assert_eq!(
        by_port(22999),
        Ok(Platform::Ios),
        "a port nobody registered"
    );
    let mut reg = registry();
    reg.registry.insert(
        "second",
        row(serde_json::json!({
            "deviceName": "Second", "kind": "simulator", "udid": SIM_UNREGISTERED,
            "runtime": "", "deviceType": "", "runnerPort": 22300,
        })),
    );
    let h = Host::with(reg, None, &fake);
    assert_eq!(
        h.platform(
            &Ask {
                port: Some(22300),
                ..Ask::default()
            },
            22300
        ),
        Ok(Platform::Ios),
        "two devices of one platform are not a conflict"
    );
}

#[test]
fn a_scope_is_matched_without_adb_unless_a_target_is_an_emulator_serial() {
    let fake = Fake {
        live: vec![("emulator-6556", "pixel_avd")],
        ..Fake::default()
    };
    let h = host(&fake);
    // a simulator command against a scope that lists an emulator alias
    let sim = h.scope_names(["iphone"]);
    assert!(sim.targets.contains(SIM));
    assert!(!sim.of("pixel").contains("emulator-6556"));
    assert_eq!(
        fake.asked_live.load(Relaxed),
        0,
        "adb was asked for a simulator"
    );
    // the emulator's serial now is a target: the alias must match it
    let emu = h.scope_names(["emulator-6556"]);
    assert!(emu.of("pixel").contains("emulator-6556"));
    assert_eq!(fake.asked_live.load(Relaxed), 1);
}

#[test]
fn a_udid_simctl_could_not_be_asked_about_is_refused_for_that_reason() {
    let fake = Fake {
        sims: vec![SIM_UNREGISTERED],
        simctl_silent: true,
        ..Default::default()
    };
    let h = Host::with(registry(), None, &fake);
    let err = h.address(SIM_UNREGISTERED).unwrap_err();
    assert!(
        matches!(&err, TargetError::SimctlUnanswered { .. }),
        "{err}"
    );
    let said = err.to_string();
    assert!(said.contains("simctl did not answer"), "{said}");
    assert!(!said.contains("smix sim register"), "{said}");
    // a registered one needs no answer from simctl
    assert!(h.address(SIM).is_ok());
}

fn ledger_runner(proc: smix_lease::ProcIdentity) -> smix_lease::Resource {
    smix_lease::Resource::Runner {
        port: 22400,
        proc,
        bundle: None,
        log: None,
    }
}

#[test]
fn a_ledger_that_cannot_be_read_is_not_a_device_without_a_runner() {
    let t = tempfile::tempdir().expect("tempdir");
    std::fs::write(t.path().join(format!("{SIM}.json")), "{not json").expect("write");
    let fake = Fake::default();
    let h = Host::with(
        registry(),
        Some(smix_lease::store::LeaseDir::at(t.path())),
        &fake,
    );
    let got = h.port(&Ask {
        device: Some("iphone"),
        ..Ask::default()
    });
    let Err(TargetError::PortUnreadable {
        device,
        ledger,
        source: crate::PortReadError::Lease(smix_lease::store::LeaseError::Malformed { .. }),
    }) = &got
    else {
        panic!("expected PortUnreadable, got {got:?}");
    };
    assert_eq!(device, "iphone");
    assert!(ledger.ends_with(&format!("{SIM}.json")), "{ledger}");
}

#[test]
fn a_runner_whose_process_cannot_be_read_is_not_gone() {
    let t = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(t.path());
    smix_lease::store::add_resource(
        &leases,
        SIM,
        ledger_runner(smix_lease::store::identify_self()),
    )
    .expect("ledger row");
    let fake = Fake {
        ps_silent: true,
        ..Fake::default()
    };
    let h = Host::with(registry(), Some(leases), &fake);
    let got = h.port(&Ask {
        device: Some("iphone"),
        ..Ask::default()
    });
    let Err(TargetError::PortUnreadable {
        source: crate::PortReadError::Process { source, port, pid },
        ..
    }) = got
    else {
        panic!("expected process table failure: {got:?}");
    };
    assert_eq!(pid, std::process::id());
    assert_eq!(port, 22400);
    assert!(source.0.contains("ps: EIO"));
}

#[test]
fn an_emulator_serial_nothing_knows_is_not_guessed_android() {
    let fake = Fake::default();
    let got = host(&fake).port(&Ask {
        device: Some("emulator-9999"),
        ..Ask::default()
    });
    assert!(
        matches!(&got, Err(TargetError::NoPlatform(NoPlatform::Device(d))) if d == "emulator-9999"),
        "expected NoPlatform::Device, got {got:?}"
    );
}

#[test]
fn a_live_runner_in_a_readable_ledger_is_dialled() {
    let t = tempfile::tempdir().expect("tempdir");
    let leases = smix_lease::store::LeaseDir::at(t.path());
    smix_lease::store::add_resource(
        &leases,
        SIM,
        ledger_runner(smix_lease::store::identify_self()),
    )
    .expect("ledger row");
    let fake = Fake::default();
    let h = Host::with(registry(), Some(leases), &fake);
    let got = h.port(&Ask {
        device: Some("iphone"),
        ..Ask::default()
    });
    assert!(matches!(got, Ok((22400, PortFrom::Ledger))), "{got:?}");
}

#[test]
fn an_explicit_platform_selects_its_default_port_without_a_device() {
    let fake = Fake::default();
    let host = host(&fake);
    for platform in [Platform::Ios, Platform::Android] {
        let ask = Ask {
            platform: Some(platform),
            ..Ask::default()
        };
        let resolved = host.target(&ask).unwrap();
        assert_eq!(resolved.platform, platform);
        assert_eq!(resolved.port_from, PortFrom::Default);
        assert_eq!(resolved.port, platform.default_port());
    }
}
