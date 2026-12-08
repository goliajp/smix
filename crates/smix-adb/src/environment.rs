//! Android flow settings and the device shell or emulator console that owns each operation.

/// One operation on an already selected device.
pub struct Operation {
    /// Shell or emulator console.
    pub channel: Channel,
    /// Arguments following the channel.
    pub args: Vec<String>,
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}
fn shell(args: &[&str]) -> Operation {
    Operation {
        channel: Channel::Shell,
        args: words(args),
    }
}
fn console(args: &[&str]) -> Operation {
    Operation {
        channel: Channel::Console,
        args: words(args),
    }
}

/// Read the setting, including both parts of emulator network state.
pub fn read(setting: &str, app: Option<&str>) -> Result<Vec<Operation>, String> {
    Ok(match setting {
        "appearance" => vec![shell(&["cmd", "uimode", "night"])],
        "textSize" => vec![shell(&["settings", "get", "system", "font_scale"])],
        "timeZone" => vec![shell(&["getprop", "persist.sys.timezone"])],
        "locale" => {
            let app = app.ok_or("an app's language needs the app")?;
            vec![shell(&["cmd", "locale", "get-app-locales", app])]
        }
        "network" => vec![
            shell(&["cmd", "connectivity", "airplane-mode"]),
            console(&["network", "status"]),
        ],
        _ => {
            return Err(format!("unknown Android environment setting {setting:?}"));
        }
    })
}

/// Apply the setting in device order.
pub fn set(setting: &str, value: &str, app: Option<&str>) -> Result<Vec<Operation>, String> {
    Ok(match setting {
        "appearance" => vec![shell(&["cmd", "uimode", "night", value])],
        "textSize" => vec![shell(&["settings", "put", "system", "font_scale", value])],
        "timeZone" => vec![shell(&["cmd", "alarm", "set-timezone", value])],
        "locale" => {
            let app = app.ok_or("an app's language needs the app")?;
            // no `--locales` sets the empty list: the app follows the device again
            let mut args = words(&["cmd", "locale", "set-app-locales", app]);
            if !value.is_empty() {
                args.extend(["--locales".into(), value.into()]);
            }
            vec![Operation {
                channel: Channel::Shell,
                args,
            }]
        }
        "network" => match value {
            "offline" => vec![shell(&["cmd", "connectivity", "airplane-mode", "enable"])],
            "slow" => vec![
                shell(&["cmd", "connectivity", "airplane-mode", "disable"]),
                console(&["network", "speed", "edge"]),
                console(&["network", "delay", "edge"]),
            ],
            _ => vec![
                shell(&["cmd", "connectivity", "airplane-mode", "disable"]),
                console(&["network", "speed", "full"]),
                console(&["network", "delay", "none"]),
            ],
        },
        _ => {
            return Err(format!("unknown Android environment setting {setting:?}"));
        }
    })
}

/// How adb addresses this part of an Android device.
pub enum Channel {
    /// Shell on the selected device.
    Shell,
    /// Console on the selected emulator.
    Console,
}

impl Channel {
    /// Address the selected device through the caller's adb installation.
    pub fn command(
        self,
        serial: &str,
        adb: &dyn Fn() -> Result<std::process::Command, String>,
    ) -> Result<std::process::Command, String> {
        let mut cmd = adb()?;
        let verb = match self {
            Self::Shell => "shell",
            Self::Console => "emu",
        };
        cmd.args(["-s", serial, verb]);
        Ok(cmd)
    }
}
