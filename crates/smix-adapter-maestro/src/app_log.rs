//! The app's own log on its device, as a live source for `expect.signal`:
//! the iOS unified log by subsystem, Android's logcat by the app's uid.

use crate::entry::FlowPlatform;

/// Prepare the live source after resolving the selected Android user's package.
pub(crate) async fn for_app(
    platform: FlowPlatform,
    device: &str,
    bundle_id: &str,
) -> Result<Option<(String, Vec<String>)>, smix_adb::AdbError> {
    let uid = match platform {
        FlowPlatform::Android => {
            smix_adb::AdbClient::new()
                .package_uid(device, bundle_id)
                .await?
        }
        FlowPlatform::Ios => None,
    };
    Ok(command(platform, device, bundle_id, uid))
}

/// The program and arguments that print `bundle_id`'s log on `device` from
/// now on. On Android the app is named by its uid, which `uid` gives (read
/// with [`smix_adb::AdbClient::package_uid`]); `None` there means the package is not installed.
fn command(
    platform: FlowPlatform,
    device: &str,
    bundle_id: &str,
    uid: Option<u32>,
) -> Option<(String, Vec<String>)> {
    match platform {
        FlowPlatform::Ios => Some((
            "xcrun".into(),
            vec![
                "simctl".into(),
                "spawn".into(),
                device.into(),
                "log".into(),
                "stream".into(),
                "--level".into(),
                "debug".into(),
                "--style".into(),
                "compact".into(),
                "--predicate".into(),
                format!("subsystem == \"{}\"", bundle_id.replace('"', "")),
            ],
        )),
        FlowPlatform::Android => uid.map(|uid| {
            (
                smix_adb::adb_path().0.display().to_string(),
                smix_adb::logcat::Logcat {
                    format: smix_adb::logcat::LogFormat::Brief,
                    uid: Some(uid),
                    follow: true,
                    ..Default::default()
                }
                .args(device),
            )
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_streams_the_apps_subsystem_live() {
        let (prog, args) = command(FlowPlatform::Ios, "UDID", "com.example.shop", None).unwrap();
        assert_eq!(prog, "xcrun");
        assert!(args.contains(&"stream".to_string()), "live, not `log show`");
        assert_eq!(args.last().unwrap(), "subsystem == \"com.example.shop\"");
    }

    #[test]
    fn android_reads_the_apps_uid_from_now() {
        let (_, args) = command(
            FlowPlatform::Android,
            "emulator-5554",
            "com.example.shop",
            Some(10189),
        )
        .unwrap();
        assert!(args.contains(&"--uid=10189".to_string()));
        assert!(command(FlowPlatform::Android, "emulator-5554", "x", None).is_none());
    }
}
