//! `smix sim appearance --device <device> light|dark` — a simulator through
//! `simctl ui`, an emulator through the system night mode.

use smix_simctl::registry::DeviceKind;
use smix_simctl::{Appearance, SimctlClient};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct AppearanceArgs {
    /// Which device, by UDID, emulator serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// `light` or `dark`.
    #[arg(value_parser = parse_appearance)]
    pub mode: Appearance,
}

pub fn parse_appearance(s: &str) -> Result<Appearance, String> {
    match s.to_ascii_lowercase().as_str() {
        "light" => Ok(Appearance::Light),
        "dark" => Ok(Appearance::Dark),
        other => Err(format!("expected 'light' or 'dark', got {:?}", other)),
    }
}

pub async fn run(simctl: &SimctlClient, args: AppearanceArgs) -> Result<(), crate::CliError> {
    let (device, mode) = (args.device.as_str(), args.mode);
    let kind = crate::device_kind_of(device);
    if kind != DeviceKind::Emulator {
        let udid = crate::resolve_device(device)?;
        crate::device_for::holding(kind, &udid, async {
            Ok(simctl.set_appearance(&udid, mode).await?)
        })
        .await?;
        println!("appearance: {udid} → {}", mode.as_str());
        return Ok(());
    }
    let serial = crate::resolve_android_serial(device)?;
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let s = serial.clone();
    crate::with_device_lease(&control, &serial, |leased| async move {
        smix_adb::AdbClient::new()
            .set_night_mode(&s, mode == Appearance::Dark)
            .await
            .map_err(crate::CliError::Other)?;
        Ok(((), leased))
    })
    .await?;
    println!("appearance: {serial} → {}", mode.as_str());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_modes_parse_in_any_case() {
        assert_eq!(parse_appearance("Dark"), Ok(Appearance::Dark));
        assert_eq!(parse_appearance("light"), Ok(Appearance::Light));
        assert!(parse_appearance("dim").is_err());
    }
}
