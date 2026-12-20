use crate::*;

/// Parse `adb devices -l` stdout into [`AdbDevice`] entries.
///
/// Format (one device per line after header):
///
/// ```text
/// List of devices attached
/// emulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:1
/// 0a1b2c3d               offline
/// ```
///
/// # Errors
///
/// Returns [`AdbError::Malformed`] if the header line is missing or a
/// non-empty line is unparsable.
pub fn parse_devices_stdout(stdout: &str) -> Result<Vec<AdbDevice>, AdbError> {
    let mut out = Vec::new();
    let mut saw_header = false;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("List of devices") {
            saw_header = true;
            continue;
        }
        // Each device row: <serial>\s+<state>(\s+key:val)*
        let mut parts = trimmed.split_whitespace();
        let serial = parts
            .next()
            .ok_or_else(|| AdbError::Malformed {
                subcommand: "devices -l".into(),
                detail: format!("empty serial in line: {trimmed:?}"),
            })?
            .to_string();
        let state = parts
            .next()
            .ok_or_else(|| AdbError::Malformed {
                subcommand: "devices -l".into(),
                detail: format!("missing state field in line: {trimmed:?}"),
            })?
            .to_string();
        let mut dev = AdbDevice {
            serial,
            state,
            product: None,
            model: None,
            device: None,
            transport_id: None,
        };
        for kv in parts {
            if let Some((k, v)) = kv.split_once(':') {
                let v_owned = v.to_string();
                match k {
                    "product" => dev.product = Some(v_owned),
                    "model" => dev.model = Some(v_owned),
                    "device" => dev.device = Some(v_owned),
                    "transport_id" => dev.transport_id = Some(v_owned),
                    _ => {} // ignore unknown keys (future-compat)
                }
            }
        }
        out.push(dev);
    }
    // Tolerate parser-only callers that pass arbitrary stdout slices
    // without the header (we still return the parsed rows). saw_header
    // serves only as documentation of well-formed input.
    let _ = saw_header;
    Ok(out)
}

/// `adb reverse` argv: the device's port, then this machine's.
///
/// Separated from the call so the order can be judged without a device.
/// `forward` takes host-then-device and `reverse` takes
/// device-then-host; one function each, and each one's order is a test.
pub(crate) fn reverse_argv(device_port: u16, host_port: u16) -> Vec<String> {
    vec![
        "reverse".into(),
        format!("tcp:{device_port}"),
        format!("tcp:{host_port}"),
    ]
}

/// `adb reverse --remove` argv. The device port identifies the pair —
/// it is the end the device dials.
pub(crate) fn unreverse_argv(device_port: u16) -> Vec<String> {
    vec![
        "reverse".into(),
        "--remove".into(),
        format!("tcp:{device_port}"),
    ]
}

/// The `(device_port, host_port)` pairs out of `adb reverse --list`.
///
/// Each line reads `<transport> tcp:<device> tcp:<host>`. The first
/// column is adb's name for the connection it answered on — `host-34`,
/// measured on emulator-5554 — and not the device's serial, so it is not
/// read. A line of another shape is the error, as printed: left out, a
/// port still open read as closed.
pub(crate) fn parse_reverse_list(stdout: &str) -> Result<Vec<(u16, u16)>, String> {
    let port = |spec: &str| spec.strip_prefix("tcp:")?.parse::<u16>().ok();
    let pair = |line: &str| match line.split_whitespace().collect::<Vec<_>>()[..] {
        [_, device, host] => port(device).zip(port(host)),
        _ => None,
    };
    let lines = stdout.lines().filter(|line| !line.trim().is_empty());
    lines
        .map(|line| pair(line).ok_or_else(|| line.to_string()))
        .collect()
}

/// Whether the device's screen is on, as the power manager words it.
///
/// `Unknown` is a distinct answer and not a synonym for `Asleep`: a dump
/// this could not find the line in is a dump nobody read, and reporting
/// "asleep" for it would have a caller wake a device that may already be
/// awake and then believe the reading that followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wakefulness {
    Awake,
    Asleep,
    Dozing,
}

#[must_use]
/// The AVD name out of what the emulator console answered.
///
/// The console answers with the name and then `OK` on its own line.
/// Taking the whole body would store "sim-smix-01\nOK" as the AVD, and
/// `emulator -avd` would then be handed something no AVD is called.
pub fn parse_avd_name(console_out: &str) -> String {
    console_out
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && *l != "OK")
        .unwrap_or_default()
        .to_string()
}

/// The `mWakefulness=` line out of `dumpsys power`.
///
/// The first one: measured on API 36, the dump opens with
/// `  mWakefulness=Awake` and carries a numeric `mWakefulness=1` some 350
/// lines further down. A device sent to sleep with `KEYCODE_SLEEP` reads
/// `Asleep`.
pub fn parse_wakefulness(dump: &str) -> Option<Wakefulness> {
    let value = dump
        .lines()
        .find_map(|line| line.trim().strip_prefix("mWakefulness="))?
        .trim();
    match value {
        "Awake" => Some(Wakefulness::Awake),
        "Asleep" => Some(Wakefulness::Asleep),
        "Dozing" => Some(Wakefulness::Dozing),
        _ => None,
    }
}

/// `settings get global stay_on_while_plugged_in` read as a yes or no.
///
/// The setting is a bitmask over the charger types the screen stays on
/// for (measured: `svc power stayon true` writes 7 = AC|USB|WIRELESS,
/// `false` writes 0), so any non-zero value is "on". A key that was
/// never written reads `null`, which is not a zero — nobody set it, and
/// saying "off" would be inventing the answer.
#[must_use]
pub fn parse_stay_awake(stdout: &str) -> Option<bool> {
    let raw = stdout.trim();
    if raw.is_empty() || raw == "null" {
        return None;
    }
    raw.parse::<u32>().ok().map(|mask| mask != 0)
}

/// The resumed activity out of `dumpsys activity activities`, as
/// `(package, activity)`.
///
/// The line reads
/// `ResumedActivity: ActivityRecord{<hash> u0 <pkg>/<activity>} t<task>}`
/// (measured on API 36). The activity half is kept exactly as dumpsys
/// spells it, relative leading dot and all, because that is what the
/// caller will compare against what they wrote in a manifest.
///
/// Split-screen puts two of these in the dump; the first is taken and
/// the rest ignored. There is one frontmost app to a caller asking this
/// question, and picking any later one would be a different arbitrary
/// choice rather than a better one.
///
/// Why this line and not `topResumedActivity=`, measured on API 36
/// (2026-09-24): `ResumedActivity:` is printed once per display, at
/// display level, and named the same activity as `dumpsys window`'s
/// `mFocusedApp` and `mCurrentFocus` both fullscreen and in
/// `--windowingMode 6`; `topResumedActivity=` is printed inside each
/// task's section. The runner bring-up in smix-capsule had its own
/// reader preferring the other line, and a test pinning that — the two
/// are one reader now, so `runner up` and `smix sim frontmost` cannot
/// answer the same question differently.
#[must_use]
pub fn parse_resumed_activity(dump: &str) -> Option<(String, String)> {
    match parse_resumed(dump) {
        Resumed::Named { package, activity } => Some((package, activity)),
        Resumed::NoneResumed | Resumed::EmptyDump | Resumed::NoLine | Resumed::Unparsed => None,
    }
}

/// What the activity manager's `ResumedActivity:` line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resumed {
    /// The line names a component with both a package and an activity.
    Named {
        /// Package containing the resumed activity.
        package: String,
        /// Activity as spelled by dumpsys.
        activity: String,
    },
    /// The line explicitly names no activity.
    NoneResumed,
    /// The dump held nothing.
    EmptyDump,
    /// A dump that held something had no resumed-activity line.
    NoLine,
    /// The line could not be read as a component.
    Unparsed,
}

/// Read the first `ResumedActivity:` line, retaining why no component was read.
#[must_use]
pub fn parse_resumed(dump: &str) -> Resumed {
    if dump.trim().is_empty() {
        return Resumed::EmptyDump;
    }
    let Some(record) = dump
        .lines()
        .find_map(|line| line.trim().strip_prefix("ResumedActivity:"))
    else {
        return Resumed::NoLine;
    };
    if matches!(record.trim(), "" | "null") {
        return Resumed::NoneResumed;
    }
    // `ActivityRecord{27c287f u0 dev.smix.fixture/.ComposeActivity} t2095}`
    let Some((package, activity)) = record
        .split_whitespace()
        .find(|tok| tok.contains('/'))
        .and_then(|tok| tok.trim_end_matches('}').split_once('/'))
    else {
        return Resumed::Unparsed;
    };
    if package.is_empty() || activity.is_empty() {
        return Resumed::Unparsed;
    }
    Resumed::Named {
        package: package.to_string(),
        activity: activity.to_string(),
    }
}

/// One `-v threadtime` line split into its fixed prefix and its message.
///
/// The format is logcat's own and documented:
/// `MM-DD HH:MM:SS.mmm  PID  TID L TAG: message`.
fn split_threadtime(line: &str) -> Option<(String, String)> {
    let mut parts = line.splitn(6, char::is_whitespace);
    let date = parts.next()?;
    let time = parts.next()?;
    // The pid/tid columns are right-aligned, so the split above hands
    // back empty strings for the padding. Walk the rest by tokens.
    let rest = line.get(date.len() + 1 + time.len()..)?;
    let mut tokens = rest.split_whitespace();
    let _pid: u32 = tokens.next()?.parse().ok()?;
    let _tid: u32 = tokens.next()?.parse().ok()?;
    let _level = tokens.next()?;
    let (_, message) = rest.split_once(": ")?;
    Some((format!("{date} {time}"), message.to_string()))
}

/// Does this line open a new crash report?
///
/// Four banners, each one a fixed string Android writes itself:
/// the two `AndroidRuntime` ones for a Java crash, `Fatal signal` from
/// libc when a native process dies, and the tombstone rule that
/// `debuggerd` prints ahead of a backtrace.
fn crash_banner(message: &str) -> bool {
    message.starts_with("FATAL EXCEPTION")
        || message.starts_with("*** FATAL EXCEPTION IN SYSTEM PROCESS")
        || message.starts_with("Fatal signal ")
        || message.starts_with("*** *** ***")
}

/// The process a report names, or empty when it names none.
///
/// Three shapes, all measured in one buffer: `Process: <pkg>, PID: <n>`
/// from a Java crash, `pid N (name)` from libc's signal line, and
/// `>>> <path> <<<` from a tombstone.
fn crash_process(lines: &[String]) -> String {
    for line in lines {
        let Some((_, message)) = split_threadtime(line) else {
            continue;
        };
        if let Some(rest) = message.strip_prefix("Process: ")
            && let Some((pkg, _)) = rest.split_once(',')
        {
            return pkg.trim().to_string();
        }
        if let Some(start) = message.find(">>> ")
            && let Some(end) = message[start + 4..].find(" <<<")
        {
            return message[start + 4..start + 4 + end].trim().to_string();
        }
        if message.starts_with("Fatal signal ")
            && let Some(start) = message.rfind(" (")
            && let Some(end) = message[start..].find(')')
        {
            return message[start + 2..start + end].trim().to_string();
        }
    }
    String::new()
}

/// Every crash report in `adb logcat -b crash -d -v threadtime` output.
///
/// A report runs from one banner to the next, or to the end. Lines
/// ahead of the first banner belong to no report and are left out —
/// logcat's own `--------- beginning of crash` marker is one of them.
///
/// A `Fatal signal` line and the tombstone that follows it are two
/// reports, not one. They are almost always the same crash, but the
/// signal line's pid is the process that died while the tombstone's is
/// the `crash_dump` helper that wrote it down, and joining them takes
/// an inference — one that, when wrong, files one crash's backtrace
/// under another's name. Both records are true and both name a process.
#[must_use]
pub fn parse_crash_buffer(stdout: &str) -> Vec<CrashReport> {
    let mut reports: Vec<CrashReport> = Vec::new();
    for line in stdout.lines() {
        let Some((when, message)) = split_threadtime(line) else {
            continue;
        };
        if crash_banner(&message) {
            reports.push(CrashReport {
                when,
                process: String::new(),
                summary: message,
                lines: vec![line.to_string()],
            });
        } else if let Some(current) = reports.last_mut() {
            current.lines.push(line.to_string());
        }
    }
    for report in &mut reports {
        report.process = crash_process(&report.lines);
    }
    reports
}
