//! Why an app's processes ended, as the system recorded it: what
//! `dumpsys activity exit-info <package>` prints from each process's
//! `ApplicationExitInfo`, the record an app reads back with
//! `getHistoricalProcessExitReasons`.

/// `ApplicationExitInfo.REASON_SIGNALED`: the process was ended by a
/// signal, whose number is the record's status.
pub const SIGNALED: u32 = 2;
/// `RunningAppProcessInfo.IMPORTANCE_FOREGROUND`: the app was in front.
pub const IN_FRONT: u32 = 100;

/// One process that ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitRecord {
    /// When, in the device's own words and clock.
    pub when: String,
    pub pid: u32,
    /// The process: the package, or `<package>:name` for an extra one.
    pub process: String,
    /// `ApplicationExitInfo`'s number for the reason.
    pub reason: u32,
    /// The same reason in the system's words, e.g. `SIGNALED`.
    pub reason_name: String,
    /// The signal's number, or the exit code, by the reason.
    pub status: i32,
    /// How much the process mattered to the user when it ended; see
    /// [`IN_FRONT`].
    pub importance: u32,
}

/// The value after `name=`, where a field starts: at the start of the
/// text or after a space.
fn value<'a>(record: &'a str, name: &str) -> Option<&'a str> {
    record
        .split_ascii_whitespace()
        .find_map(|word| word.strip_prefix(name)?.strip_prefix('='))
}

/// `reason=2 (SIGNALED) subreason=…` → `SIGNALED`.
fn reason_name(record: &str) -> Option<&str> {
    let at = record.find(" reason=")?;
    let (_, rest) = record[at..].split_once('(')?;
    Some(rest.split_once(") subreason=")?.0)
}

fn one(record: &str) -> Option<ExitRecord> {
    // the time holds a space, so it ends where the pid starts
    let (when, _) = record.split_once("timestamp=")?.1.split_once(" pid=")?;
    Some(ExitRecord {
        when: when.trim().to_string(),
        pid: value(record, "pid")?.parse().ok()?,
        process: value(record, "process")?.to_string(),
        reason: value(record, "reason")?.parse().ok()?,
        reason_name: reason_name(record)?.to_string(),
        status: value(record, "status")?.parse().ok()?,
        importance: value(record, "importance")?.parse().ok()?,
    })
}

/// A line the dump has around its records.
fn heading(line: &str) -> bool {
    [
        "ACTIVITY MANAGER PROCESS EXIT INFO",
        "Last Timestamp of Persistence Into Persistent Storage:",
        "package:",
        "Historical Process Exit for uid=",
    ]
    .iter()
    .any(|known| line.starts_with(known))
}

/// Every record in `dumpsys activity exit-info <package>`, newest first,
/// as the system lists them. None for an app that has not ended yet.
///
/// # Errors
///
/// The dump is not in the shape this knows. No record and an unreadable
/// one are different answers, so the second is never given as the first.
pub fn parse_exit_info(dump: &str) -> Result<Vec<ExitRecord>, String> {
    if !dump
        .trim_start()
        .starts_with("ACTIVITY MANAGER PROCESS EXIT INFO")
    {
        return Err("it does not start with the exit info's heading".into());
    }
    let mut records: Vec<String> = Vec::new();
    for line in dump.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("ApplicationExitInfo #") {
            records.push(String::new());
        } else if heading(line) {
            continue;
        } else if let Some(record) = records.last_mut() {
            record.push(' ');
            record.push_str(line);
        } else {
            return Err(format!("it has a line that belongs to no record: {line}"));
        }
    }
    records
        .iter()
        .map(|r| one(r).ok_or_else(|| format!("a record in it does not read:{r}")))
        .collect()
}

impl crate::AdbClient {
    /// `dumpsys activity exit-info <app>`, for [`parse_exit_info`].
    ///
    /// # Errors
    ///
    /// adb did not run the command, or it failed.
    pub async fn exit_info_dump(&self, serial: &str, app: &str) -> Result<String, crate::AdbError> {
        let app = crate::packages::shell_quoted(app);
        self.shell(serial, &["dumpsys", "activity", "exit-info", &app])
            .await
    }

    /// Send SIGKILL to `pid` from a root shell.
    ///
    /// # Errors
    ///
    /// adb did not run the command, or the device's `kill` failed.
    pub async fn kill_as_root(&self, serial: &str, pid: u32) -> Result<(), crate::AdbError> {
        self.shell(serial, &["su", "0", "kill", "-9", &pid.to_string()])
            .await?;
        Ok(())
    }

    /// Whether the device has a process with this pid.
    ///
    /// # Errors
    ///
    /// adb did not run the command, or it failed.
    pub async fn pid_is_there(&self, serial: &str, pid: u32) -> Result<bool, crate::AdbError> {
        let proc = format!("/proc/{pid}");
        let said = self
            .shell(
                serial,
                &["test", "-d", &proc, "&&", "echo", "up", "||", "true"],
            )
            .await?;
        Ok(said.trim() == "up")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // what an API 36.1 emulator (google_apis) printed for one app: before it
    // had ever ended, and after it was ended in front by SIGKILL, in the
    // background by SIGKILL, by `am force-stop`, and by `am kill`
    const NONE: &str = include_str!("../tests/fixtures/exit-info-36.1-none.txt");
    const FOUR: &str = include_str!("../tests/fixtures/exit-info-36.1-four-ways.txt");

    #[test]
    fn each_way_an_app_ended_reads_as_the_system_recorded_it() {
        let read = parse_exit_info(FOUR).expect("a device's own dump");
        let said: Vec<_> = read
            .iter()
            .map(|r| {
                (
                    r.pid,
                    r.reason,
                    r.reason_name.as_str(),
                    r.status,
                    r.importance,
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                (3919, 10, "USER REQUESTED", 0, 400),
                (3512, 10, "USER REQUESTED", 0, 100),
                (2990, SIGNALED, "SIGNALED", 9, 400),
                (2577, SIGNALED, "SIGNALED", 9, IN_FRONT),
            ]
        );
        assert_eq!(read[3].when, "2026-12-19 07:25:06.964");
        assert!(read.iter().all(|r| r.process == "dev.smix.fixture"));
    }

    #[test]
    fn an_app_that_never_ended_has_no_records() {
        assert_eq!(parse_exit_info(NONE), Ok(vec![]));
    }

    #[test]
    fn a_dump_in_another_shape_is_an_error_and_not_an_empty_answer() {
        for (dump, why) in [
            (String::new(), "heading"),
            ("Can't find service: activity\n".to_string(), "heading"),
            (FOUR.replace("reason=2 ", "why=2 "), "does not read"),
            (FOUR.replace("status=9", "status=killed"), "does not read"),
            (
                FOUR.replace("ApplicationExitInfo #", "ExitRecord #"),
                "belongs to no record",
            ),
        ] {
            let e = parse_exit_info(&dump).expect_err(&dump);
            assert!(e.contains(why), "{e}");
        }
    }
}
