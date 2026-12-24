//! Host-side commands for Apple's CoreDevice command-line tool.
use crate::DeviceControlError;
use tokio::process::{Child, Command};

/// The `devicectl` operations smix uses.
///
/// A closed set, and no count written beside it — a count is a list with
/// one entry, and this one went stale the day Xcode 27's devicectl grew
/// `capture`. Naming them as a closed set keeps the argv builder honest:
/// a new one has to be added here, and adding it means finding it in
/// `devicectl --help` first.
#[derive(Debug, Clone, Copy)]
pub enum DevicectlVerb<'a> {
    /// Start an app.
    Launch {
        /// Bundle id.
        bundle_id: &'a str,
        /// Process arguments.
        args: &'a [String],
    },
    /// Start an app on a URL. The only deeplink path a phone has.
    OpenUrl {
        /// Bundle id.
        bundle_id: &'a str,
        /// The URL to hand it.
        url: &'a str,
    },
    /// Stop a process by pid.
    Terminate {
        /// Process id on the device.
        pid: u32,
    },
    /// Install a `.app` bundle.
    Install {
        /// Path on the host.
        app_path: &'a str,
    },
    /// Remove an app.
    Uninstall {
        /// Bundle id.
        bundle_id: &'a str,
    },
    /// List what is installed.
    ListApps,
    /// Write the screen to a file. `devicectl` refuses without a
    /// destination, and says what it captured only in the JSON.
    Screenshot {
        /// Where the PNG goes, on this machine.
        destination: &'a str,
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Every device devicectl knows, with what each can do.
    ListDevices {
        /// Where devicectl writes the list.
        json_output: &'a str,
    },
    /// Record the screen to a file until interrupted.
    ScreenRecord {
        /// Where the movie goes, on this machine.
        destination: &'a str,
    },
    /// Hold the device at one coordinate until cleared.
    LocationCoordinate {
        /// Degrees north.
        latitude: f64,
        /// Degrees east.
        longitude: f64,
        /// Where devicectl writes what it set.
        json_output: &'a str,
    },
    /// Move the device along the route a file describes. Returns at once;
    /// the device keeps travelling.
    LocationRoute {
        /// The route, in devicectl's own JSON.
        route_file: &'a str,
        /// Where devicectl writes what it started.
        json_output: &'a str,
    },
    /// Stop simulating, and give the device its own location back.
    LocationClear {
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Put text on the device's pasteboard. The text arrives on stdin.
    PasteboardCopy {
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Read text off the device's pasteboard. The text is stdout, which
    /// is why the JSON can only go to a file.
    PasteboardPaste {
        /// Where devicectl writes what it read.
        json_output: &'a str,
    },
}

/// Arguments following `xcrun devicectl` for the selected device and pasteboard.
#[must_use]
pub fn argv(udid: &str, pasteboard: Option<&str>, verb: DevicectlVerb<'_>) -> Vec<String> {
    let d = udid.to_owned();
    match verb {
        DevicectlVerb::Launch { bundle_id, args } => {
            // `--json-output` before the bundle id: everything after it
            // is handed to the app as its arguments.
            let mut v = vec![
                "device".into(),
                "process".into(),
                "launch".into(),
                "--device".into(),
                d,
                "--json-output".into(),
                "-".into(),
                bundle_id.to_string(),
            ];
            v.extend(args.iter().map(ToString::to_string));
            v
        }
        DevicectlVerb::OpenUrl { bundle_id, url } => vec![
            "device".into(),
            "process".into(),
            "launch".into(),
            "--device".into(),
            d,
            "--payload-url".into(),
            url.to_string(),
            bundle_id.to_string(),
        ],
        DevicectlVerb::Terminate { pid } => vec![
            "device".into(),
            "process".into(),
            "terminate".into(),
            "--device".into(),
            d,
            "--pid".into(),
            pid.to_string(),
        ],
        DevicectlVerb::Install { app_path } => vec![
            "device".into(),
            "install".into(),
            "app".into(),
            "--device".into(),
            d,
            app_path.to_string(),
        ],
        DevicectlVerb::Uninstall { bundle_id } => vec![
            "device".into(),
            "uninstall".into(),
            "app".into(),
            "--device".into(),
            d,
            bundle_id.to_string(),
        ],
        DevicectlVerb::ListApps => vec![
            "device".into(),
            "info".into(),
            "apps".into(),
            "--device".into(),
            d,
        ],
        DevicectlVerb::Screenshot {
            destination,
            json_output,
        } => vec![
            "device".into(),
            "capture".into(),
            "screenshot".into(),
            "--device".into(),
            d,
            "--destination".into(),
            destination.to_string(),
            "--json-output".into(),
            json_output.to_string(),
        ],
        // The one form with no `--device`: it is the question of which
        // devices there are.
        DevicectlVerb::ListDevices { json_output } => vec![
            "list".into(),
            "devices".into(),
            "--json-output".into(),
            json_output.to_string(),
        ],
        // No `--duration`: it records until it is interrupted, and
        // `stop_recording` is what interrupts it.
        DevicectlVerb::ScreenRecord { destination } => vec![
            "device".into(),
            "capture".into(),
            "screen-record".into(),
            "--device".into(),
            d,
            "--destination".into(),
            destination.to_string(),
        ],
        // `--latitude -33.8` is refused — devicectl takes the value for
        // another option — so every coordinate is attached with `=`.
        DevicectlVerb::LocationCoordinate {
            latitude,
            longitude,
            json_output,
        } => vec![
            "device".into(),
            "simulate".into(),
            "location".into(),
            "coordinate".into(),
            "--device".into(),
            d,
            format!("--latitude={latitude}"),
            format!("--longitude={longitude}"),
            "--json-output".into(),
            json_output.to_string(),
        ],
        // The file form, not `--waypoints`: that option is a variadic
        // array that swallows every argument after it, `--device`
        // included, and no spelling of a negative latitude got through
        // it. The file takes both.
        DevicectlVerb::LocationRoute {
            route_file,
            json_output,
        } => vec![
            "device".into(),
            "simulate".into(),
            "location".into(),
            "route".into(),
            "--device".into(),
            d,
            "--route-file".into(),
            route_file.to_string(),
            "--json-output".into(),
            json_output.to_string(),
        ],
        DevicectlVerb::LocationClear { json_output } => vec![
            "device".into(),
            "simulate".into(),
            "location".into(),
            "clear".into(),
            "--device".into(),
            d,
            "--json-output".into(),
            json_output.to_string(),
        ],
        DevicectlVerb::PasteboardCopy { json_output } => {
            pasteboard_argv(pasteboard, "copy", d, json_output)
        }
        DevicectlVerb::PasteboardPaste { json_output } => {
            pasteboard_argv(pasteboard, "paste", d, json_output)
        }
    }
}

/// `copy` and `paste` differ in one word. With no `--device-pasteboard`
/// devicectl means the general one.
fn pasteboard_argv(
    pasteboard: Option<&str>,
    verb: &str,
    device: String,
    json_output: &str,
) -> Vec<String> {
    let mut v = vec![
        "device".into(),
        "pasteboard".into(),
        verb.into(),
        "--device".into(),
        device,
    ];
    if let Some(name) = pasteboard {
        v.push("--device-pasteboard".into());
        v.push(name.to_owned());
    }
    v.push("--json-output".into());
    v.push(json_output.to_string());
    v
}

/// `devicectl` with `args`, unless the device they name may not be reached.
fn asked(args: &[String]) -> std::io::Result<Command> {
    let cmd = command(args);
    smix_lease::reach::may_run(cmd.as_std())?;
    Ok(cmd)
}

fn command(args: &[String]) -> Command {
    let mut cmd = Command::new("xcrun");
    cmd.arg("devicectl")
        .args(args)
        .stdin(std::process::Stdio::null());
    cmd
}

/// Start a recording whose caller reads progress and later interrupts the child.
pub fn spawn_recording(
    udid: &str,
    destination: &str,
    stderr: std::fs::File,
) -> std::io::Result<Child> {
    asked(&argv(
        udid,
        None,
        DevicectlVerb::ScreenRecord { destination },
    ))?
    // one nobody stopped does not go on recording a phone after smix ended
    .kill_on_drop(true)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(stderr)
    .spawn()
}

/// Run `xcrun devicectl` and return stdout.
///
/// One funnel, like `simctl_capture_env` — so there is one place that
/// knows how the tool is invoked, and one place to record it.
pub async fn run(args: &[String]) -> Result<String, DeviceControlError> {
    let out = succeeded(args, asked(args)?.output().await?)?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `run` for the verbs whose stdin or stdout is the user's data: the
/// bytes go in and come back as they are, never through a lossy string.
pub async fn run_feeding(args: &[String], stdin: &[u8]) -> Result<Vec<u8>, DeviceControlError> {
    exchange(&mut asked(args)?, args, stdin).await
}

async fn exchange(
    cmd: &mut Command,
    args: &[String],
    stdin: &[u8],
) -> Result<Vec<u8>, DeviceControlError> {
    use tokio::io::AsyncWriteExt;

    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut pipe = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("devicectl stdin was not piped"))?;
    let write = async move { pipe.write_all(stdin).await };
    // devicectl reads to end of input; the pipe has to close for it to go on.
    // A devicectl that refuses before reading closes the pipe, and its
    // stderr says why — a broken pipe does not. Its exit is asked first.
    let (written, output) = tokio::join!(write, child.wait_with_output());
    let out = succeeded(args, output?)?;
    written?;
    Ok(out.stdout)
}

fn succeeded(
    args: &[String],
    out: std::process::Output,
) -> Result<std::process::Output, DeviceControlError> {
    if out.status.success() {
        return Ok(out);
    }
    Err(DeviceControlError::non_zero_exit(
        args.first().map_or("devicectl", String::as_str),
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).as_ref(),
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn binary_input_can_cross_a_full_output_pipe() {
        // Fill stdout before reading stdin, then echo bytes that are not UTF-8.
        let mut child = Command::new("sh");
        child.args(["-c", "dd if=/dev/zero bs=65536 count=16 2>/dev/null && cat"]);
        let input = vec![0xfe; 1 << 20];
        let output =
            tokio::time::timeout(Duration::from_secs(10), exchange(&mut child, &[], &input))
                .await
                .expect("both pipes must drain")
                .unwrap();
        let (prefix, echo) = output.split_at(1 << 20);
        assert!(prefix.iter().all(|b| *b == 0));
        assert_eq!(echo, input);
    }

    #[tokio::test]
    async fn a_refusal_before_reading_stdin_keeps_the_child_error() {
        let mut child = Command::new("sh");
        child.args(["-c", "echo 'device refused input' >&2; exit 23"]);
        let result = exchange(&mut child, &["device".into()], &vec![0xff; 1 << 20]).await;
        assert!(
            matches!(result, Err(DeviceControlError::NonZeroExit {code: 23, stderr, ..})
                         if stderr.contains("device refused input"))
        );
    }
}
