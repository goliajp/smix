use super::*;

const SIM: &str = "A6E0D8D5-E9AA-43CD-BBFE-0F7CBC7F4150";
const EMU: &str = "emulator-6554";

#[test]
fn a_udid_is_ios_and_a_serial_is_not() {
    assert!(is_ios(SIM));
    assert!(!is_ios(EMU));
    assert!(!is_ios("R5CT00000000"));
}

#[test]
fn a_flows_values_become_the_devices() {
    assert_eq!(device_value(SIM, "appearance", "dark"), Ok("dark".into()));
    assert_eq!(device_value(EMU, "appearance", "dark"), Ok("yes".into()));
    assert_eq!(
        device_value(SIM, "textSize", "extraLarge"),
        Ok("extra-large".into())
    );
    assert_eq!(
        device_value(EMU, "textSize", "extraLarge"),
        Ok("1.15".into())
    );
    assert!(device_value(EMU, "textSize", "huge").is_err());
    assert!(device_value(SIM, "network", "offline").is_err());
    assert!(device_value("R5CT00000000", "network", "offline").is_err());
    assert_eq!(device_value(EMU, "network", "slow"), Ok("slow".into()));
    assert!(device_value(EMU, "network", "lossy").is_err());
}

#[test]
fn answers_read_back_in_the_devices_spelling() {
    let one = |s: &str| vec![s.to_string()];
    assert_eq!(
        parse(EMU, "appearance", &one("Night mode: auto\n")),
        Ok("auto".into())
    );
    assert_eq!(
        parse(SIM, "appearance", &one("light\n")),
        Ok("light".into())
    );
    assert_eq!(parse(EMU, "textSize", &one("1.0\n")), Ok("1.0".into()));
    assert_eq!(
        parse(
            EMU,
            "locale",
            &one("Locales for a.b for user 0 are [ja-JP]")
        ),
        Ok("ja-JP".into())
    );
    assert_eq!(
        parse(EMU, "locale", &one("Locales for a.b for user 0 are []")),
        Ok(String::new())
    );
    assert!(parse(EMU, "textSize", &one("null")).is_err());
}

#[test]
fn network_reads_offline_online_or_refuses_what_it_cannot_put_back() {
    let status = |down: &str, lat: &str| {
        format!(
            "Current network status:\n  download speed:          {down}\n  upload speed:            0 bits/s (0.0 KB/s)\n  minimum latency:  {lat}\n  maximum latency:  0 ms\nOK"
        )
    };
    let read = |air: &str, s: String| parse(EMU, "network", &[air.into(), s]);
    assert_eq!(
        read("disabled", status("0 bits/s (0.0 KB/s)", "0 ms")),
        Ok("online".into())
    );
    assert_eq!(
        read("enabled", status("0 bits/s (0.0 KB/s)", "0 ms")),
        Ok("offline".into())
    );
    assert!(read("disabled", status("236800 bits/s (28.9 KB/s)", "150 ms")).is_err());
    let edge = "Current network status:\n  download speed:     473600 bits/s (57.8 KB/s)\n  upload speed:       473600 bits/s (57.8 KB/s)\n  minimum latency:  80 ms\n  maximum latency:  400 ms\nOK";
    assert_eq!(read("disabled", edge.into()), Ok("slow".into()));
}

#[test]
fn an_empty_app_locale_clears_it() {
    let c = set(EMU, "locale", "", Some("a.b")).expect("cmd");
    assert_eq!(c[0].args, ["cmd", "locale", "set-app-locales", "a.b"]);
    let c = set(EMU, "locale", "ja-JP", Some("a.b")).expect("cmd");
    assert_eq!(c[0].args.last().map(String::as_str), Some("ja-JP"));
}

#[test]
fn language_and_time_zone_are_not_ios_device_settings() {
    assert!(read(SIM, "locale", Some("a.b")).is_err());
    assert!(set(SIM, "timeZone", "Asia/Tokyo", None).is_err());
}
