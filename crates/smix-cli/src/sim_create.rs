//! `smix sim create`: make a new simulator (`--ios`, with simctl) or AVD
//! (`--android`, from a system image that is already installed, with the
//! SDK's own avdmanager).
//!
//! Creating is all it does. The device is not registered and not started:
//! `smix sim register` and `smix sim boot` do that, under the same rules
//! as any other device. It is recorded as one smix made, so `smix sim
//! delete` may remove it.

use smix_adb::avd::AvdManager;
use std::path::PathBuf;

use crate::CliError;
use smix_error::Cause;

/// What the command line said.
#[derive(clap::Args, Debug)]
#[command(group(clap::ArgGroup::new("platform").required(true).args(["ios", "android"])))]
pub struct CreateArgs {
    /// Make an iOS simulator.
    #[arg(long)]
    pub ios: bool,
    /// Make an Android emulator (AVD).
    #[arg(long)]
    pub android: bool,
    /// Android: the system image, as sdkmanager names it, e.g.
    /// `system-images;android-37.0;default;arm64-v8a`. It must be installed.
    #[arg(long, conflicts_with = "ios")]
    pub image: Option<String>,
    /// iOS: the device type, e.g. `iPhone 16`. Android: the hardware
    /// profile, as `avdmanager list device -c` names it, e.g. `pixel_8`.
    #[arg(long)]
    pub profile: String,
    /// iOS: the runtime identifier; the newest available iOS runtime when
    /// left out.
    #[arg(long, conflicts_with = "android")]
    pub runtime: Option<String>,
    /// The new device's name.
    #[arg(long)]
    pub name: String,
}

/// Where the image named by its sdkmanager package lives, relative to the
/// SDK: `system-images;android-37.0;default;arm64-v8a` →
/// `system-images/android-37.0/default/arm64-v8a`.
pub(crate) fn image_dir(package: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = package.split(';').collect();
    let well_formed = parts.len() == 4
        && parts[0] == "system-images"
        && parts
            .iter()
            .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(['/', '\\']));
    if !well_formed {
        return Err(format!(
            "{package:?} is not a system image package; it has four parts \
             separated by ';', like system-images;android-37.0;default;arm64-v8a"
        ));
    }
    Ok(parts.iter().collect())
}

/// An AVD name avdmanager accepts: letters, digits, `.`, `_` and `-`.
pub(crate) fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{name:?} is not an AVD name; use only letters, digits, '.', '_' and '-'"
        ))
    }
}

pub async fn run(simctl: &smix_simctl::SimctlClient, args: CreateArgs) -> Result<(), CliError> {
    if args.ios {
        return crate::sim_create_ios::run(
            simctl,
            &args.profile,
            args.runtime.as_deref(),
            &args.name,
        )
        .await;
    }
    // what the caller typed, and what this machine has or lacks
    let flow = |s: String| CliError::said(Cause::Flow, s);
    let host = |s: String| CliError::host(s);
    let package = args.image.ok_or_else(|| {
        flow("--android needs --image, the system image to make the AVD from".into())
    })?;
    check_name(&args.name).map_err(flow)?;
    let machine = smix_lease::store::machine_root()
        .ok_or_else(|| host("no machine directory: set HOME or SMIX_MACHINE_DIR".into()))?;
    let image = image_dir(&package).map_err(flow)?;
    let sdk = smix_adb::sdk_root().ok_or_else(|| {
        host("no Android SDK found: set ANDROID_HOME, or install it at its default location".into())
    })?;
    let home = crate::register_emulator::avd_home()
        .ok_or_else(|| host("neither ANDROID_AVD_HOME nor HOME is set".into()))?;
    let ini = home.join(format!("{}.ini", args.name));
    if ini.exists() || home.join(format!("{}.avd", args.name)).exists() {
        return Err(flow(format!(
            "an AVD named {:?} already exists in {}; smix does not replace it. \
             Pick another --name.",
            args.name,
            home.display()
        )));
    }
    if !sdk.join(&image).is_dir() {
        // the caller named an image this SDK does not have, as an app a
        // device does not have is the caller's
        return Err(flow(format!(
            "the image {} is not installed in {} (looked for {}), the SDK whose \
             emulator smix starts. Install it there with \
             sdkmanager --sdk_root=\"{}\" \"{}\" and run this again.",
            package,
            sdk.display(),
            image.display(),
            sdk.display(),
            package
        )));
    }
    let manager = AvdManager::in_sdk(&sdk).ok_or_else(|| {
        host(format!(
            "this SDK has no avdmanager (looked in {}/cmdline-tools/*/bin). Install \
             the command-line tools with sdkmanager \"cmdline-tools;latest\".",
            sdk.display()
        ))
    })?;
    let name = args.name.clone();
    let image_package = package.clone();
    let profile = args.profile.clone();
    let (status, said) =
        tokio::task::spawn_blocking(move || manager.create(&name, &image_package, &profile))
            .await
            // the task smix started for it did not come back
            .map_err(|e| CliError::said(Cause::Smix, e.to_string()))?
            .map_err(|e| host(format!("could not run avdmanager: {e}")))?;
    // the AVD's own file is checked as well as the exit status, so an exit
    // of 0 with nothing written is not reported as made
    let written = ini.is_file();
    let not_created = format!(
        "avdmanager did not create {:?} ({status}):\n{}",
        args.name,
        said.trim_end()
    );
    if !status.success() {
        return Err(CliError::unjudged(
            "a typed reason from avdmanager for the AVD it did not create",
            not_created,
        ));
    }
    if !written {
        // avdmanager said it made the AVD and this machine has no file of it,
        // as an AVD it said it removed and left is the machine's
        return Err(host(not_created));
    }
    smix_lease::owners::created::record_created(&machine, &args.name, "android").map_err(|e| {
        let said = format!(
            "created AVD {}, but could not record that smix made it ({e}), so smix sim \
             delete will refuse it",
            args.name
        );
        CliError::record_said(&e, said)
    })?;
    println!(
        "created: AVD {} ({}, {}) in {}\nregister it, then boot it: \
         smix sim register <alias> --device emulator-<port> --kind emulator --avd {}",
        args.name,
        package,
        args.profile,
        home.display(),
        args.name
    );
    // read above: the AVD's own file is there. An AVD is not a device
    // until it runs, so the result names none
    crate::outcome::changes::SIM_CREATE
        .done(None, crate::outcome::Verified::read_as_asked(&written))
        .after(&crate::outcome::fields!({ "avd": args.name, "file": ini }))
        .print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(clap::Parser)]
    struct Cmd {
        #[command(flatten)]
        args: CreateArgs,
    }

    fn parse(argv: &[&str]) -> Result<CreateArgs, clap::error::ErrorKind> {
        Cmd::try_parse_from(std::iter::once("create").chain(argv.iter().copied()))
            .map(|c| c.args)
            .map_err(|e| e.kind())
    }

    #[test]
    fn exactly_one_platform_is_named() {
        use clap::error::ErrorKind;
        let both = parse(&["--ios", "--android", "--profile", "d", "--name", "n"]);
        assert_eq!(both.err(), Some(ErrorKind::ArgumentConflict));
        let neither = parse(&["--profile", "d", "--name", "n"]);
        assert_eq!(neither.err(), Some(ErrorKind::MissingRequiredArgument));
        let ios = parse(&["--ios", "--profile", "iPhone 16", "--name", "n"]).expect("--ios parses");
        assert!(ios.ios && !ios.android && ios.runtime.is_none());
    }

    #[test]
    fn an_image_is_android_and_a_runtime_is_ios() {
        use clap::error::ErrorKind;
        let image = parse(&["--ios", "--image", "x", "--profile", "d", "--name", "n"]);
        assert_eq!(image.err(), Some(ErrorKind::ArgumentConflict));
        let runtime = parse(&[
            "--android",
            "--runtime",
            "r",
            "--profile",
            "d",
            "--name",
            "n",
        ]);
        assert_eq!(runtime.err(), Some(ErrorKind::ArgumentConflict));
    }

    #[test]
    fn an_image_package_names_its_directory_under_the_sdk() {
        assert_eq!(
            image_dir("system-images;android-37.0;default;arm64-v8a"),
            Ok(PathBuf::from(
                "system-images/android-37.0/default/arm64-v8a"
            ))
        );
    }

    #[test]
    fn a_package_that_is_not_a_system_image_or_climbs_out_is_refused() {
        for bad in [
            "platforms;android-37",
            "system-images;android-37.0;default",
            "system-images;android-37.0;;arm64-v8a",
            "system-images;..;default;arm64-v8a",
            "system-images;android-37.0/../x;default;arm64-v8a",
            "system-images;a;b;c;d",
        ] {
            assert!(image_dir(bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn an_avd_name_is_letters_digits_dot_underscore_and_dash() {
        assert!(check_name("qip-insight-api37").is_ok());
        assert!(check_name("a.b_c-1").is_ok());
        for bad in ["", "has space", "slash/x", "ü"] {
            assert!(check_name(bad).is_err(), "{bad:?} was accepted");
        }
    }
}
