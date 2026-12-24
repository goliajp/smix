//! `smix sim log`: the logcat of an Android emulator or a registered
//! physical Android device, narrowed by app, time, text and priority,
//! printed once or followed for a set time. An iPhone, an iPad and an iOS
//! Simulator are refused by name.

use std::time::Duration;

use chrono::{DateTime, Local, NaiveTime, TimeZone};

use crate::CliError;
use smix_adb::bounded::DEVICE_BOUND;
use smix_error::Cause;
use smix_sdk::device_control::{Availability, command_availability};
use smix_simctl::registry::DeviceKind;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct LogArgs {
    /// Which Android device: an emulator by serial or alias, or a physical
    /// Android device registered with `smix sim register`, by its alias or
    /// serial.
    #[arg(long)]
    pub device: String,
    /// Only lines the app logged: the package name, matched by the uid it
    /// runs as. The app must be installed. A system app that shares a uid
    /// (Settings runs as 1000) gets every line of that uid.
    #[arg(long)]
    pub app: Option<String>,
    /// From this time on: a span back from now (`90s`, `10m`, `2h`) or a
    /// time today on this Mac's clock (`14:05`, `14:05:30`). Without it,
    /// everything the log buffer still holds (and, with `--follow`, only
    /// what comes after now).
    #[arg(long)]
    pub since: Option<String>,
    /// Only lines matching this regular expression (logcat's own `-e`).
    #[arg(long)]
    pub grep: Option<String>,
    /// The lowest priority shown: V, D, I, W, E or F.
    #[arg(long, value_parser = parse_level)]
    pub level: Option<char>,
    /// Keep printing new lines until `--timeout-ms` runs out.
    #[arg(long, requires = "timeout_ms")]
    pub follow: bool,
    /// With `--follow`: how many milliseconds to keep printing.
    #[arg(long = "timeout-ms", requires = "follow")]
    pub timeout_ms: Option<u64>,
}

fn parse_level(s: &str) -> Result<char, String> {
    let c = s.trim().to_ascii_uppercase();
    match c.as_str() {
        "V" | "D" | "I" | "W" | "E" | "F" => Ok(c.chars().next().unwrap_or('V')),
        _ => Err(format!("expected one of V, D, I, W, E, F; got `{s}`")),
    }
}

/// `--since` as logcat's `sss.mmm` epoch form, read against `now`.
pub(crate) fn since_epoch(text: &str, now: DateTime<Local>) -> Result<String, String> {
    let t = text.trim();
    let span = |n: &str, unit: i64| n.parse::<i64>().ok().and_then(|n| n.checked_mul(unit));
    let back = match t.char_indices().last() {
        Some((i, 's')) => span(&t[..i], 1),
        Some((i, 'm')) => span(&t[..i], 60),
        Some((i, 'h')) => span(&t[..i], 3600),
        _ => None,
    };
    let at = if let Some(secs) = back {
        chrono::Duration::try_seconds(secs)
            .and_then(|delta| now.checked_sub_signed(delta))
            .ok_or_else(|| format!("--since {text:?} is outside the supported time range"))?
    } else {
        let time = NaiveTime::parse_from_str(t, "%H:%M:%S")
            .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M"))
            .map_err(|_| {
                format!(
                    "--since {text:?} is neither a span back from now (90s, 10m, 2h) \
                     nor a time today (14:05, 14:05:30)"
                )
            })?;
        Local
            .from_local_datetime(&now.date_naive().and_time(time))
            .earliest()
            .ok_or_else(|| format!("--since {text:?} does not exist today on this clock"))?
    };
    if at > now {
        return Err(format!("--since {text:?} is later than now"));
    }
    Ok(format!(
        "{}.{:03}",
        at.timestamp(),
        at.timestamp_subsec_millis()
    ))
}

/// One line of the log as `--json` prints it, without its line ending.
fn line_fields(raw: &[u8]) -> serde_json::Map<String, serde_json::Value> {
    let text = String::from_utf8_lossy(raw);
    crate::outcome::fields!({ "line": text.trim_end_matches(['\n', '\r']) })
}

/// Hand on what adb prints: an object on a line of its own with `--json`,
/// the bytes as they are without.
///
/// # Errors
///
/// `silent` passed with nothing new from adb and adb had not ended.
async fn relay(out: tokio::process::ChildStdout, silent: Option<Duration>) -> Result<(), CliError> {
    use tokio::io::AsyncBufReadExt;
    let mut out = tokio::io::BufReader::new(out);
    let mut raw = Vec::new();
    loop {
        let read = out.read_until(b'\n', &mut raw);
        let read = match silent {
            None => read.await,
            Some(bound) => tokio::time::timeout(bound, read).await.map_err(|_| {
                CliError::host(format!(
                    "adb logcat did not answer in {} s: nothing new came and it had not ended, \
                     so it was ended",
                    bound.as_secs()
                ))
            })?,
        };
        if !read.is_ok_and(|n| n > 0) {
            return Ok(());
        }
        if crate::outcome::json() {
            crate::outcome::print_line(&line_fields(&raw));
        } else {
            crate::stdout::put_stdout_bytes(&raw);
        }
        raw.clear();
    }
}

/// The platform table's cell for reading a log on `kind`.
pub(crate) fn refusal_cell(kind: DeviceKind) -> Availability {
    command_availability("app_log", kind)
        .expect("COMMAND_PLATFORMS has an app_log row, which its own test holds")
}

/// How adb ended, or `None` once `limit` passed.
///
/// # Errors
///
/// The phone is not registered any more: adb was ended.
async fn followed(
    child: &mut tokio::process::Child,
    phone: Option<&smix_target::Phone>,
    limit: Duration,
) -> Result<Option<std::io::Result<std::process::ExitStatus>>, CliError> {
    let taken_back = async {
        match phone {
            Some(phone) => phone.taken_back().await,
            None => std::future::pending().await,
        }
    };
    let why = tokio::select! {
        ended = child.wait() => return Ok(Some(ended)),
        () = tokio::time::sleep(limit) => return Ok(None),
        why = taken_back => why,
    };
    child
        .kill()
        .await
        .map_err(|e| CliError::host(e.to_string()))?;
    let said = format!("log: {why}\nadb was ended, and nothing was left on the phone.");
    Err(CliError::said(why.cause(), said))
}

pub async fn run(args: LogArgs) -> Result<(), CliError> {
    let device = crate::device_resolve::address(&args.device)?;
    let phone = device
        .kind
        .is_physical()
        .then(|| smix_target::Phone::of(&device.id));
    let serial = device.id;
    let since = args
        .since
        .as_deref()
        .map(|t| since_epoch(t, Local::now()))
        .transpose()
        // the caller's own --since is not a time
        .map_err(|why| CliError::said(Cause::Flow, why))?;
    let uid = match &args.app {
        None => None,
        Some(pkg) => {
            let uid = smix_adb::AdbClient::new()
                .package_uid(&serial, pkg)
                .await
                .map_err(CliError::adb)?;
            // the caller named an app this device does not have
            Some(uid.ok_or_else(|| {
                let why = format!("{pkg} is not installed on {serial}, so it has no log lines");
                CliError::said(Cause::Flow, why)
            })?)
        }
    };
    let log = smix_adb::logcat::Logcat {
        since: since.as_deref(),
        uid,
        grep: args.grep.as_deref(),
        level: args.level,
        follow: args.follow,
        ..Default::default()
    };
    smix_lease::reach::allowed(&serial).map_err(|refused| {
        let cause = smix_target::registration::refusal_cause(&refused);
        CliError::said(cause, format!("log: {refused}"))
    })?;
    let mut cmd: tokio::process::Command = log
        .command(&serial)
        // the one way it fails: this machine's adb does not start
        .map_err(CliError::host)?
        .into();
    cmd.kill_on_drop(true).stdin(std::process::Stdio::null());
    if crate::outcome::json() || !args.follow {
        cmd.stdout(std::process::Stdio::piped());
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| CliError::host(format!("could not run adb: {e}")))?;
    // a log printed once ends by itself; one followed may be quiet for as
    // long as the app is
    let silent = (!args.follow).then_some(DEVICE_BOUND);
    let relayed = child
        .stdout
        .take()
        .map(|out| tokio::spawn(relay(out, silent)));
    let relayed = async move {
        match relayed {
            Some(relayed) => relayed.await.expect("the relay does not panic"),
            None => Ok(()),
        }
    };
    let status = match args.timeout_ms.filter(|_| args.follow) {
        Some(ms) => match followed(&mut child, phone.as_ref(), Duration::from_millis(ms)).await? {
            Some(status) => {
                relayed.await?;
                status
            }
            None => {
                child
                    .kill()
                    .await
                    .map_err(|e| CliError::host(e.to_string()))?;
                relayed.await?;
                eprintln!("log: stopped following after {ms} ms");
                return Ok(());
            }
        },
        // an error here drops the child, which ends it
        None => {
            relayed.await?;
            child.wait().await
        }
    }
    .map_err(|e| CliError::host(e.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(CliError::unjudged(
            "a typed reason from adb for the log command that exited non-zero",
            format!("adb {} exited {status}", log.args(&serial).join(" ")),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, 27, 14, 30, 0).unwrap()
    }

    #[test]
    fn since_is_a_span_back_or_a_time_today() {
        let n = now().timestamp();
        assert_eq!(since_epoch("90s", now()), Ok(format!("{}.000", n - 90)));
        assert_eq!(since_epoch("10m", now()), Ok(format!("{}.000", n - 600)));
        assert_eq!(since_epoch("2h", now()), Ok(format!("{}.000", n - 7200)));
        assert_eq!(
            since_epoch("14:05", now()),
            Ok(format!("{}.000", n - 25 * 60))
        );
        assert_eq!(
            since_epoch("14:29:30", now()),
            Ok(format!("{}.000", n - 30))
        );
        for bad in [
            "",
            "10",
            "m",
            "ten minutes",
            "25:00",
            "-5m",
            "9223372036854775807h",
            "9223372036854775807s",
        ] {
            assert!(since_epoch(bad, now()).is_err(), "{bad:?} was accepted");
        }
        assert!(since_epoch("15:00", now()).is_err(), "later than now");
    }

    #[test]
    fn a_log_line_is_one_object_without_its_line_ending() {
        assert_eq!(
            serde_json::Value::Object(line_fields(
                b"12-09 10:00:00.000  1234  1234 I Tag: said \"hi\"\r\n"
            )),
            serde_json::json!({ "line": "12-09 10:00:00.000  1234  1234 I Tag: said \"hi\"" })
        );
        // a byte that is not UTF-8 does not end the stream
        assert_eq!(line_fields(b"a\xffb\n")["line"], "a\u{fffd}b");
    }

    // red when a log printed once is read with no limit
    #[tokio::test]
    async fn an_adb_that_goes_quiet_before_its_log_ends_is_given_up() {
        let mut child = tokio::process::Command::new("/bin/sh")
            .args(["-c", "echo first; exec sleep 60"])
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("sh starts");
        let out = child.stdout.take().expect("piped");
        let began = std::time::Instant::now();
        let why = relay(out, Some(Duration::from_secs(1)))
            .await
            .expect_err("a log that never ends was taken for one that did");
        assert!(began.elapsed() < Duration::from_secs(20));
        assert_eq!(why.whose(), Cause::Host);
        assert!(why.to_string().contains("did not answer in 1 s"), "{why}");
    }

    #[test]
    fn a_simulator_is_refused_in_the_table_s_words() {
        let cell = command_availability("app_log", DeviceKind::Simulator);
        let Some(Availability::RefusedByName { why, instead, .. }) = cell else {
            panic!("the table does not refuse a simulator's log by name: {cell:?}");
        };
        assert_eq!(
            refusal_cell(DeviceKind::Simulator).refusal("MADE-UP-SIM"),
            Some(format!(
                "MADE-UP-SIM cannot do this: {why}\nInstead: {instead}"
            ))
        );
        assert_eq!(
            refusal_cell(DeviceKind::Emulator).refusal("emulator-5998"),
            None
        );
    }

    #[test]
    fn priority_accepts_one_letter() {
        assert_eq!(parse_level("w"), Ok('W'));
        assert!(parse_level("warn").is_err());
    }
}
