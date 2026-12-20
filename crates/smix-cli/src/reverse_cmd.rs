//! What `smix sim reverse` says it changed: the pairs `adb reverse --list`
//! shows on the device after one was opened or closed.

use crate::outcome::result::Outcome;
use crate::outcome::{Device, Verified, changes, fields};
use smix_error::Cause;
use smix_runner_wire::ReadValue;

/// What was asked of the device's port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Open it onto this port of the host.
    Open {
        host_port: u16,
    },
    Close,
}

/// The list read after the change, held against what was asked.
fn verdict(port: u16, asked: Asked, listed: &Result<Vec<(u16, u16)>, String>) -> Verified {
    let listed = match listed {
        Ok(listed) => listed,
        Err(e) => {
            return Verified::unread(format!("adb reverse --list could not be read: {e}"));
        }
    };
    let now = listed
        .iter()
        .find(|(device_port, _)| *device_port == port)
        .map(|(_, host_port)| *host_port);
    match (asked, now) {
        (Asked::Open { host_port }, Some(read)) if read == host_port => {
            Verified::read_as_asked(&read)
        }
        (Asked::Close, None) => Verified::read_as_asked(&now),
        (Asked::Open { host_port }, Some(read)) => Verified::differs(
            Cause::Device,
            ReadValue::of(serde_json::json!({"devicePort": port, "hostPort": read})),
            format!("adb reverse --list shows tcp:{port} -> tcp:{read}, not tcp:{host_port}"),
        ),
        (Asked::Open { .. }, None) => Verified::differs(
            Cause::Device,
            ReadValue::flag(false),
            format!("adb reverse --list does not show tcp:{port}"),
        ),
        (Asked::Close, Some(read)) => Verified::differs(
            Cause::Device,
            ReadValue::flag(true),
            format!("adb reverse --list still shows tcp:{port} -> tcp:{read}"),
        ),
    }
}

/// The result of opening or closing `port` on `device`, from the list read
/// afterwards.
fn result(
    device: Device,
    port: u16,
    asked: Asked,
    listed: Result<Vec<(u16, u16)>, String>,
) -> Outcome {
    let result = changes::SIM_REVERSE.done(Some(device), verdict(port, asked, &listed));
    match listed {
        Ok(listed) => {
            let open: Vec<serde_json::Value> = listed
                .iter()
                .map(|(device_port, host_port)| {
                    serde_json::json!({ "devicePort": device_port, "hostPort": host_port })
                })
                .collect();
            result.after(&fields!({ "open": open }))
        }
        Err(_) => result,
    }
}

/// Read the device's reverse list and say what it shows of `port`.
pub(crate) async fn read_back(device: Device, port: u16, asked: Asked) -> Outcome {
    let listed = smix_adb::AdbClient::new()
        .reverse_list(&device.id)
        .await
        .map_err(|e| e.to_string());
    result(device, port, asked, listed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    /// Opening and closing a port, with the list read afterwards showing
    /// the pair asked for, another host port, other ports only, nothing,
    /// or not read.
    #[test]
    fn every_open_and_close_ends_in_a_result_whatever_the_list_showed() {
        use crate::outcome::held::{devices, held};
        const PORT: u16 = 8081;
        let lists = || {
            [
                Ok(vec![(3000, 3000), (PORT, 9000)]),
                Ok(vec![(PORT, PORT)]),
                Ok(vec![(3000, 3000)]),
                Ok(vec![]),
                Err("device offline".to_string()),
                Err(String::new()),
            ]
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for asked in [Asked::Open { host_port: 9000 }, Asked::Close] {
                // a thing to ask added to the enum stops this compiling
                match asked {
                    Asked::Open { .. } | Asked::Close => {}
                }
                for listed in lists() {
                    let shown = listed
                        .as_ref()
                        .map(|l| l.iter().find(|(d, _)| *d == PORT).map(|(_, h)| *h));
                    let yes = match asked {
                        Asked::Open { host_port } => shown == Ok(Some(host_port)),
                        Asked::Close => shown == Ok(None),
                    };
                    let at = format!("{device:?} {asked:?} {listed:?}");
                    let device = device.clone();
                    held("sim reverse", yes, &at, || {
                        result(device, PORT, asked, listed)
                    });
                    built += 1;
                    as_asked += usize::from(yes);
                }
            }
        }
        assert_eq!(built, 4 * 2 * 6);
        assert_eq!(as_asked, 4 * (1 + 2));
    }

    fn said(port: u16, asked: Asked, listed: Result<Vec<(u16, u16)>, String>) -> serde_json::Value {
        let device = Device {
            id: "emulator-5998".into(),
            kind: DeviceKind::Emulator,
        };
        serde_json::to_value(result(device, port, asked, listed)).expect("a result serializes")
    }

    #[test]
    fn an_opened_port_is_verified_by_its_pair_in_the_list() {
        let open = Asked::Open { host_port: 9000 };
        let got = said(8081, open, Ok(vec![(3000, 3000), (8081, 9000)]));
        assert_eq!(got["verified"], true);
        assert_eq!(got["verb"], "sim reverse");
        assert_eq!(
            got["after"],
            serde_json::json!({ "open": [
                { "devicePort": 3000, "hostPort": 3000 },
                { "devicePort": 8081, "hostPort": 9000 },
            ], "read": "forward-list" })
        );
        let got = said(8081, open, Ok(vec![(8081, 8081)]));
        assert_eq!(got["verified"], false);
        assert_eq!(
            got["why"],
            "adb reverse --list shows tcp:8081 -> tcp:8081, not tcp:9000"
        );
        let got = said(8081, open, Ok(vec![]));
        assert_eq!(got["why"], "adb reverse --list does not show tcp:8081");
        assert_eq!(
            got["after"],
            serde_json::json!({ "open": [], "read": "forward-list" })
        );
    }

    #[test]
    fn a_closed_port_is_verified_by_its_absence_and_a_failed_read_by_nothing() {
        let got = said(8081, Asked::Close, Ok(vec![(3000, 3000)]));
        assert_eq!(got["verified"], true);
        let got = said(8081, Asked::Close, Ok(vec![(8081, 9000)]));
        assert_eq!(
            got["why"],
            "adb reverse --list still shows tcp:8081 -> tcp:9000"
        );
        let got = said(8081, Asked::Close, Err("device offline".into()));
        assert_eq!(got["verified"], false);
        assert!(got["after"].is_null());
        assert_eq!(
            got["why"],
            "adb reverse --list could not be read: device offline"
        );
    }

    #[test]
    fn a_port_missing_from_the_list_fails_the_reverse() {
        let verified = verdict(8081, Asked::Open { host_port: 8081 }, &Ok(Vec::new()));
        crate::outcome::held::result_fails_on_what_it_read(
            changes::SIM_REVERSE.done(None, verified),
            "sim reverse",
        );
    }
}
