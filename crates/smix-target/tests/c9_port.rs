//! Resolve the same registered simulator through every public port source.
use smix_lease::{Resource, store};
use smix_simctl::registry::{MergedRegistry, SimRegistry};
use smix_target::{Ask, Host, Platform, PortFrom, SystemSources, env_port};

const UDID: &str = "A0000000-0000-4000-8000-000000000001";

fn host(leases: store::LeaseDir, registered: Option<u16>) -> Host {
    let mut registry = SimRegistry::default();
    registry.insert(
        "test-sim",
        serde_json::from_value(serde_json::json!({
            "deviceName": "Test Simulator", "kind": "simulator", "udid": UDID,
            "runtime": "r", "deviceType": "t", "runnerPort": registered
        }))
        .unwrap(),
    );
    Host::with(
        MergedRegistry {
            registry,
            ..Default::default()
        },
        Some(leases),
        SystemSources,
    )
}

#[test]
fn removing_each_source_exposes_the_next_for_the_same_device() {
    let tmp = tempfile::tempdir().unwrap();
    let leases = store::LeaseDir::at(tmp.path());
    let mut ask = Ask {
        device: Some("test-sim"),
        port: Some(22001),
        env_port: env_port(Some("22002")).unwrap(),
        platform: None,
    };
    let runner = Resource::Runner {
        port: 22003,
        proc: store::identify_self(),
        bundle: None,
        log: None,
    };
    store::add_resource(&leases, UDID, runner.clone()).unwrap();
    let configured = host(leases.clone(), Some(22004));
    assert_eq!(configured.port(&ask).unwrap(), (22001, PortFrom::Flag));
    ask.port = None;
    assert_eq!(configured.port(&ask).unwrap(), (22002, PortFrom::Env));
    ask.env_port = None;
    assert_eq!(configured.port(&ask).unwrap(), (22003, PortFrom::Ledger));
    store::drop_resource_kind(&leases, UDID, &runner).unwrap();
    assert_eq!(configured.port(&ask).unwrap(), (22004, PortFrom::Registry));
    let default = host(leases, None);
    assert_eq!(
        default.port(&ask).unwrap(),
        (Platform::Ios.default_port(), PortFrom::Default)
    );
    ask.device = None;
    ask.platform = Some(Platform::Android);
    assert_eq!(
        default.port(&ask).unwrap(),
        (Platform::Android.default_port(), PortFrom::Default)
    );
    assert!(env_port(Some("0")).is_err());
}
