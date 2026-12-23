//! What the process table says about a pid, read in this process.
//!
//! Every ledger probe used to ask `ps` three times per pid, and `smix
//! status` asked `footprint` about every simulator process: 3–4 s of a
//! 4.5 s command on a loaded Mac. The kernel answers the same questions
//! in microseconds.
//!
//! The start time is spelled the way `ps -o lstart=` spells it in the C
//! locale, because ledgers already on disk hold that spelling and the
//! identity check compares strings. `ps` itself follows the caller's
//! locale (`日 11/29 15:24:33 2026` under ja_JP), so two smix processes
//! with different locales disagreed about whether a holder was alive;
//! this spelling does not depend on the locale.
//!
//! A question the table could not answer is an error, never "no such
//! process": a holder whose pid could not be read is not a holder that
//! exited, and reading it as one let a teardown end a live run.

use crate::store::PsFacts;

mod args;
mod rows;
mod started;
pub use args::args;
pub use rows::{ProcRow, footprints, list};
pub use started::started;

/// The process table could not be asked about a pid, or answered with
/// something that is not a process record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcUnreadable(pub String);

impl std::fmt::Display for ProcUnreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ProcUnreadable {}

/// Start time, state and command line of `pid`; `Ok(None)` when there is
/// no process with that id.
///
/// Pid 0 is never a process here, as `ps` never lists it: on macOS the
/// kernel answers for it with its own task, and a ledger uses 0 for "no
/// process".
pub fn facts(pid: u32) -> Result<Option<PsFacts>, ProcUnreadable> {
    if pid == 0 {
        return Ok(None);
    }
    sys::facts(pid)
}

/// Whether `pid` is a process this user may not signal: another user's.
#[must_use]
pub fn is_another_users(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 asks and sends nothing
    let answer = unsafe { libc::kill(pid, 0) };
    answer != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// The parent of `pid`; `Ok(None)` when there is no process with that id.
pub fn parent(pid: u32) -> Result<Option<u32>, ProcUnreadable> {
    if pid == 0 {
        return Ok(None);
    }
    sys::parent(pid)
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
mod text;
#[cfg(all(
    test,
    any(target_os = "macos", target_os = "linux", target_os = "android")
))]
use text::lstart;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
use text::{arg_list, start_text};

/// The arguments as one line, without the values a ledger never keeps.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
fn shown(args: &[String]) -> String {
    crate::holder::redacted_args(args.iter().map(String::as_str))
}

#[cfg(target_os = "macos")]
mod sys {
    use super::{ProcUnreadable, arg_list, shown, start_text};
    use crate::store::PsFacts;
    use std::mem::size_of;

    // `struct kinfo_proc` from <sys/sysctl.h>, the record `ps` reads, by
    // offset: the `libc` crate does not define it for Apple targets. The
    // layout is the same on arm64 and x86_64 (checked with offsetof).
    // `proc_pidinfo` would be simpler, and refuses processes of another
    // user, root's included; this does not.
    pub(super) const KINFO_SIZE: usize = 648;
    const START_SEC: usize = 0;
    const START_USEC: usize = 8;
    const STAT: usize = 36;
    const COMM: usize = 243;
    const COMM_LEN: usize = 17;
    const PID: usize = 40;
    const PPID: usize = 560;
    const SZOMB: u8 = 5;

    pub(super) struct Kinfo<'a>(pub(super) &'a [u8]);

    impl Kinfo<'_> {
        fn i32_at(&self, at: usize) -> i32 {
            i32::from_ne_bytes(self.0[at..at + 4].try_into().expect("4 bytes"))
        }
        fn start(&self) -> i64 {
            i64::from_ne_bytes(
                self.0[START_SEC..START_SEC + 8]
                    .try_into()
                    .expect("8 bytes"),
            )
        }
        pub(super) fn pid(&self) -> u32 {
            u32::try_from(self.i32_at(PID)).unwrap_or(0)
        }
        pub(super) fn ppid(&self) -> u32 {
            u32::try_from(self.i32_at(PPID)).unwrap_or(0)
        }
        pub(super) fn zombie(&self) -> bool {
            self.0[STAT] == SZOMB
        }
        fn comm(&self) -> String {
            let raw = &self.0[COMM..COMM + COMM_LEN];
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            String::from_utf8_lossy(&raw[..end]).into_owned()
        }
    }

    pub(super) fn sysctl(mib: &mut [libc::c_int], buf: &mut Vec<u8>) -> std::io::Result<()> {
        let mut size = 0usize;
        let n = libc::c_uint::try_from(mib.len()).unwrap_or(0);
        // SAFETY: a null buffer asks only for the size.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                n,
                std::ptr::null_mut(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // room for processes started between the two calls
        size += size / 8 + KINFO_SIZE;
        buf.resize(size, 0);
        // SAFETY: buf is `size` bytes long.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                n,
                buf.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return Err(std::io::Error::last_os_error());
        }
        buf.truncate(size);
        Ok(())
    }

    /// What a `KERN_PROC_PID` answer means: no bytes is no process, a
    /// whole record is one, and anything else is not an answer.
    pub(super) fn kinfo_answer(
        pid: u32,
        asked: std::io::Result<Vec<u8>>,
    ) -> Result<Option<Vec<u8>>, ProcUnreadable> {
        match asked {
            Ok(b) if b.is_empty() => Ok(None),
            Ok(b) if b.len() >= KINFO_SIZE => Ok(Some(b)),
            Ok(b) => Err(ProcUnreadable(format!(
                "the kernel answered for pid {pid} with {} bytes, not a {KINFO_SIZE}-byte process record",
                b.len()
            ))),
            Err(e) => Err(ProcUnreadable(format!(
                "sysctl KERN_PROC_PID for pid {pid} failed: {e}"
            ))),
        }
    }

    fn kinfo(pid: u32) -> Result<Option<Vec<u8>>, ProcUnreadable> {
        // no process has a pid past the kernel's range, as on Linux
        let Ok(id) = libc::c_int::try_from(pid) else {
            return Ok(None);
        };
        let mut mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, id];
        let mut buf = Vec::new();
        kinfo_answer(pid, sysctl(&mut mib, &mut buf).map(|()| buf))
    }

    /// argv of `pid` from `KERN_PROCARGS2`: argc, the executable path,
    /// padding, then argc NUL-terminated arguments. `None` for a process
    /// of another user, whose arguments the kernel does not hand out.
    pub(super) fn argv(pid: u32) -> Option<Vec<String>> {
        let mut argmax: libc::c_int = 0;
        let mut size = size_of::<libc::c_int>();
        let mut mib = [libc::CTL_KERN, libc::KERN_ARGMAX];
        // SAFETY: mib, out-pointer and size describe one c_int.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                2,
                (&raw mut argmax).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || argmax <= 0 {
            return None;
        }
        let mut buf = vec![0u8; usize::try_from(argmax).ok()?];
        let mut size = buf.len();
        let mut mib = [
            libc::CTL_KERN,
            libc::KERN_PROCARGS2,
            libc::c_int::try_from(pid).ok()?,
        ];
        // SAFETY: buf is `size` bytes long.
        let rc = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                3,
                buf.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 || size < size_of::<libc::c_int>() {
            return None;
        }
        buf.truncate(size);
        let argc = usize::try_from(i32::from_ne_bytes(buf[..4].try_into().ok()?)).ok()?;
        let rest = &buf[4..];
        // skip the executable path, then the NUL padding after it
        let after_path = rest.iter().position(|&b| b == 0)?;
        let start = after_path + rest[after_path..].iter().position(|&b| b != 0)?;
        Some(arg_list(rest[start..].split(|&b| b == 0).take(argc)))
    }

    pub(super) fn cmd_of(pid: u32, k: &Kinfo<'_>) -> String {
        // what `ps` shows for a process whose arguments it may not read
        argv(pid).map_or_else(|| format!("({})", k.comm()), |a| shown(&a))
    }

    pub(super) fn facts(pid: u32) -> Result<Option<PsFacts>, ProcUnreadable> {
        let Some(buf) = kinfo(pid)? else {
            return Ok(None);
        };
        let k = Kinfo(&buf);
        Ok(Some(PsFacts {
            started_at: start_text(pid, k.start())?,
            cmd: cmd_of(pid, &k),
            state: if k.zombie() { "Z" } else { "S" }.to_owned(),
        }))
    }

    pub(super) fn parent(pid: u32) -> Result<Option<u32>, ProcUnreadable> {
        Ok(kinfo(pid)?.map(|b| Kinfo(&b).ppid()))
    }

    pub(super) fn started_us(pid: u32) -> Result<Option<i64>, ProcUnreadable> {
        Ok(kinfo(pid)?.map(|b| {
            let k = Kinfo(&b);
            k.start() * 1_000_000 + i64::from(k.i32_at(START_USEC))
        }))
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod sys {
    use super::{ProcUnreadable, arg_list, shown, start_text};
    use crate::store::PsFacts;
    use std::sync::OnceLock;

    /// The fields of `/proc/<pid>/stat` this module reads.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(super) struct Stat {
        pub(super) state: String,
        pub(super) ppid: u32,
        /// Clock ticks from boot to the process's start.
        pub(super) start_ticks: i64,
    }

    /// `/proc/<pid>/stat` as text. The command name is in parentheses and
    /// may itself hold spaces and `)`, so the fields are counted from the
    /// last `)`.
    pub(super) fn parse_stat(text: &str) -> Result<Stat, ProcUnreadable> {
        let bad = || ProcUnreadable(format!("/proc stat line is not one: {text:?}"));
        let fields: Vec<&str> = text
            .rsplit_once(')')
            .ok_or_else(bad)?
            .1
            .split_whitespace()
            .collect();
        Ok(Stat {
            state: (*fields.first().ok_or_else(bad)?).to_owned(),
            ppid: fields.get(1).and_then(|s| s.parse().ok()).ok_or_else(bad)?,
            // field 22 of the whole line, 20 after `state`
            start_ticks: fields
                .get(19)
                .and_then(|s| s.parse().ok())
                .ok_or_else(bad)?,
        })
    }

    /// `Ok(None)` when there is no such process, including one that went
    /// between opening the file and reading it.
    pub(super) fn read_stat(pid: u32) -> Result<Option<Stat>, ProcUnreadable> {
        let path = format!("/proc/{pid}/stat");
        match std::fs::read_to_string(&path) {
            Ok(text) => parse_stat(&text).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) if e.raw_os_error() == Some(libc::ESRCH) => Ok(None),
            Err(e) => Err(ProcUnreadable(format!("read {path}: {e}"))),
        }
    }

    fn boot_time() -> Result<i64, ProcUnreadable> {
        static BOOT: OnceLock<Option<i64>> = OnceLock::new();
        BOOT.get_or_init(|| {
            std::fs::read_to_string("/proc/stat")
                .ok()?
                .lines()
                .find_map(|l| l.strip_prefix("btime "))?
                .trim()
                .parse()
                .ok()
        })
        .ok_or_else(|| ProcUnreadable("/proc/stat has no readable btime line".into()))
    }

    pub(super) fn argv(pid: u32) -> Option<Vec<String>> {
        let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let args = raw.strip_suffix(&[0]).unwrap_or(&raw);
        (!raw.is_empty()).then(|| arg_list(args.split(|&b| b == 0)))
    }

    pub(super) fn cmd_of(pid: u32) -> String {
        match argv(pid) {
            Some(args) => shown(&args),
            // a kernel thread, or one whose arguments are hidden: `ps`
            // shows the bracketed name
            None => std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .map(|c| format!("[{}]", c.trim_end()))
                .unwrap_or_default(),
        }
    }

    pub(super) fn facts(pid: u32) -> Result<Option<PsFacts>, ProcUnreadable> {
        let Some(stat) = read_stat(pid)? else {
            return Ok(None);
        };
        let started_at = start_text(pid, boot_time()? + stat.start_ticks / hz())?;
        Ok(Some(PsFacts {
            started_at,
            cmd: cmd_of(pid),
            state: stat.state,
        }))
    }

    pub(super) fn parent(pid: u32) -> Result<Option<u32>, ProcUnreadable> {
        Ok(read_stat(pid)?.map(|s| s.ppid))
    }

    /// Clock ticks in a second.
    fn hz() -> i64 {
        // SAFETY: sysconf has no preconditions.
        i64::from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as i32).max(1)
    }

    pub(super) fn started_us(pid: u32) -> Result<Option<i64>, ProcUnreadable> {
        let Some(stat) = read_stat(pid)? else {
            return Ok(None);
        };
        Ok(Some(
            boot_time()? * 1_000_000 + stat.start_ticks * 1_000_000 / hz(),
        ))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
mod no_table;
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
use no_table as sys;

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn ps(pid: u32, field: &str) -> String {
        let out = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", field])
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    #[test]
    fn a_live_process_reads_as_ps_reads_it_in_the_c_locale() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        // Linux hands the parent back before the new image's arguments
        // are in place, and in that window both `ps` and this read an
        // empty command line
        let settled = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            ps(pid, "command=") == "sleep 30"
        });
        assert!(settled, "the child never showed its arguments");
        let mine = facts(pid)
            .expect("the table answers")
            .expect("a live child is found");
        let (lstart, command) = (ps(pid, "lstart="), ps(pid, "command="));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(mine.started_at, lstart);
        assert_eq!(mine.cmd, command);
        assert!(!mine.state.starts_with('Z'), "{}", mine.state);
    }

    #[test]
    fn a_process_of_another_user_reads_as_ps_reads_it() {
        // pid 1 is root's on every host these run on
        let mine = facts(1)
            .expect("the table answers")
            .expect("pid 1 is readable");
        assert_eq!(mine.started_at, ps(1, "lstart="));
        assert_eq!(parent(1), Ok(Some(0)));
        assert!(list().iter().any(|r| r.pid == 1), "pid 1 is in the table");
    }

    #[test]
    fn an_exited_child_not_yet_collected_is_not_running() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        // left uncollected it stays in the table as a zombie
        std::thread::sleep(std::time::Duration::from_millis(300));
        let seen = facts(pid).expect("the table answers");
        let state = ps(pid, "state=");
        child.wait().unwrap();
        assert!(
            state.starts_with('Z'),
            "the child was meant to be a zombie: {state:?}"
        );
        assert!(
            seen.as_ref().is_none_or(|f| f.state.starts_with('Z')),
            "{seen:?}"
        );
        assert!(matches!(crate::holder::identify_checked(pid), Ok(None)));
    }

    #[test]
    fn pid_zero_is_no_process_as_ps_says() {
        assert_eq!(facts(0).map(|f| f.is_none()), Ok(true));
        assert_eq!(parent(0), Ok(None));
        assert!(matches!(crate::holder::identify_checked(0), Ok(None)));
    }

    #[test]
    fn a_pid_with_no_process_is_none() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert_eq!(facts(pid).map(|f| f.is_none()), Ok(true));
        assert_eq!(parent(pid), Ok(None));
    }

    #[test]
    fn the_table_holds_this_process_and_its_parent() {
        let me = std::process::id();
        let rows = list();
        let row = rows
            .iter()
            .find(|r| r.pid == me)
            .expect("this process is listed");
        assert_eq!(row.ppid, std::os::unix::process::parent_id());
        assert_eq!(parent(me), Ok(Some(row.ppid)));
        assert_eq!(row.cmd, ps(me, "command="));
        assert!(rows.len() > 10, "{} rows", rows.len());
    }

    #[test]
    fn this_process_has_a_footprint_and_a_gone_one_has_none() {
        let mut child = Command::new("true").spawn().unwrap();
        let gone = child.id();
        child.wait().unwrap();
        let me = std::process::id();
        let read = footprints(&[me, gone]);
        assert!(read.get(&me).is_some_and(|&b| b > 1 << 20), "{read:?}");
        assert!(!read.contains_key(&gone));
    }

    #[test]
    fn the_start_time_pads_the_day_with_a_space() {
        // 2026-10-01 is a Thursday in every zone from UTC-12 to UTC+12 at noon UTC
        let s = lstart(1_790_856_000).unwrap();
        assert!(s.starts_with("Thu Oct  1 "), "{s}");
        assert!(s.ends_with(" 2026"), "{s}");
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_truncated_stat_is_unreadable_not_a_process_that_is_gone() {
        let whole = "4242 (sle ep) S 1 4242 4242 0 -1 4194304 99 0 0 0 0 0 0 0 20 0 1 0 \
                     1234567 5799936 200 18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 3 0 0";
        let read = sys::parse_stat(whole).expect("a whole line parses");
        assert_eq!(
            (read.state.as_str(), read.ppid, read.start_ticks),
            ("S", 1, 1_234_567)
        );
        for cut in ["4242 (sleep) S 1 4242", "4242 (sleep", ""] {
            assert!(
                sys::parse_stat(cut).is_err(),
                "expected a truncated stat to be unreadable, got {:?}",
                sys::parse_stat(cut)
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_failed_or_short_kinfo_answer_is_unreadable_not_a_process_that_is_gone() {
        assert_eq!(sys::kinfo_answer(4242, Ok(Vec::new())), Ok(None));
        let whole = vec![0u8; sys::KINFO_SIZE];
        assert_eq!(sys::kinfo_answer(4242, Ok(whole.clone())), Ok(Some(whole)));
        let failed = sys::kinfo_answer(4242, Err(std::io::Error::from_raw_os_error(libc::EPERM)));
        assert!(
            failed.is_err(),
            "expected a failed sysctl to be unreadable, got {failed:?}"
        );
        let short = sys::kinfo_answer(4242, Ok(vec![0u8; 10]));
        assert!(
            short.is_err(),
            "expected a short record to be unreadable, got {short:?}"
        );
    }
}
