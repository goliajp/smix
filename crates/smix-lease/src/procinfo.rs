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

use std::collections::HashMap;

use crate::store::PsFacts;

/// One row of the process table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcRow {
    /// The process id.
    pub pid: u32,
    /// Its parent's process id.
    pub ppid: u32,
    /// Its command line, arguments joined by spaces, as `ps -o command=`
    /// shows it.
    pub cmd: String,
}

/// Start time, state and command line of `pid`, or `None` when there is
/// no process with that id.
///
/// Pid 0 is never a process here, as `ps` never lists it: on macOS the
/// kernel answers for it with its own task, and a ledger uses 0 for "no
/// process".
#[must_use]
pub fn facts(pid: u32) -> Option<PsFacts> {
    (pid != 0).then(|| sys::facts(pid)).flatten()
}

/// The parent of `pid`, or `None` when there is no process with that id.
#[must_use]
pub fn parent(pid: u32) -> Option<u32> {
    (pid != 0).then(|| sys::parent(pid)).flatten()
}

/// Every process this user can see, with its parent and command line.
#[must_use]
pub fn list() -> Vec<ProcRow> {
    sys::list()
}

/// Physical footprint in bytes of each of `pids` that could be read —
/// the number `footprint` and Activity Monitor's Memory column report.
/// A pid that is gone or belongs to another user is left out.
#[must_use]
pub fn footprints(pids: &[u32]) -> HashMap<u32, u64> {
    pids.iter()
        .filter_map(|&p| sys::footprint(p).map(|b| (p, b)))
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
/// `epoch` seconds as `ps -o lstart=` prints them in the C locale, in
/// local time: `Sun Nov 29 15:24:33 2026`, day of month padded with a
/// space.
fn lstart(epoch: i64) -> Option<String> {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let t: libc::time_t = epoch;
    // SAFETY: `tm` is plain data, fully written by a successful localtime_r.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the call.
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return None;
    }
    Some(format!(
        "{} {} {:>2} {:02}:{:02}:{:02} {}",
        DAYS.get(usize::try_from(tm.tm_wday).ok()?)?,
        MONTHS.get(usize::try_from(tm.tm_mon).ok()?)?,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        tm.tm_year + 1900
    ))
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
/// Arguments joined by spaces, the way `ps -o command=` joins them.
fn join_args<'a>(args: impl Iterator<Item = &'a [u8]>) -> String {
    args.map(String::from_utf8_lossy)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(target_os = "macos")]
mod sys {
    use super::{ProcRow, join_args, lstart};
    use crate::store::PsFacts;
    use std::mem::{MaybeUninit, size_of};

    // `struct kinfo_proc` from <sys/sysctl.h>, the record `ps` reads, by
    // offset: the `libc` crate does not define it for Apple targets. The
    // layout is the same on arm64 and x86_64 (checked with offsetof).
    // `proc_pidinfo` would be simpler, and refuses processes of another
    // user, root's included; this does not.
    const KINFO_SIZE: usize = 648;
    const START_SEC: usize = 0;
    const STAT: usize = 36;
    const COMM: usize = 243;
    const COMM_LEN: usize = 17;
    const PID: usize = 40;
    const PPID: usize = 560;
    const SZOMB: u8 = 5;

    struct Kinfo<'a>(&'a [u8]);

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
        fn pid(&self) -> u32 {
            u32::try_from(self.i32_at(PID)).unwrap_or(0)
        }
        fn ppid(&self) -> u32 {
            u32::try_from(self.i32_at(PPID)).unwrap_or(0)
        }
        fn zombie(&self) -> bool {
            self.0[STAT] == SZOMB
        }
        fn comm(&self) -> String {
            let raw = &self.0[COMM..COMM + COMM_LEN];
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            String::from_utf8_lossy(&raw[..end]).into_owned()
        }
    }

    fn sysctl(mib: &mut [libc::c_int], buf: &mut Vec<u8>) -> bool {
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
            return false;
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
        buf.truncate(size);
        rc == 0
    }

    fn kinfo(pid: u32) -> Option<Vec<u8>> {
        let mut mib = [
            libc::CTL_KERN,
            libc::KERN_PROC,
            libc::KERN_PROC_PID,
            libc::c_int::try_from(pid).ok()?,
        ];
        let mut buf = Vec::new();
        // a pid with no process answers with zero bytes
        (sysctl(&mut mib, &mut buf) && buf.len() >= KINFO_SIZE).then_some(buf)
    }

    /// argv of `pid` from `KERN_PROCARGS2`: argc, the executable path,
    /// padding, then argc NUL-terminated arguments. `None` for a process
    /// of another user, whose arguments the kernel does not hand out.
    fn argv(pid: u32) -> Option<String> {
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
        Some(join_args(rest[start..].split(|&b| b == 0).take(argc)))
    }

    fn cmd_of(pid: u32, k: &Kinfo<'_>) -> String {
        // what `ps` shows for a process whose arguments it may not read
        argv(pid).unwrap_or_else(|| format!("({})", k.comm()))
    }

    pub(super) fn facts(pid: u32) -> Option<PsFacts> {
        let buf = kinfo(pid)?;
        let k = Kinfo(&buf);
        Some(PsFacts {
            started_at: lstart(k.start())?,
            cmd: cmd_of(pid, &k),
            state: if k.zombie() { "Z" } else { "S" }.to_owned(),
        })
    }

    pub(super) fn parent(pid: u32) -> Option<u32> {
        kinfo(pid).map(|b| Kinfo(&b).ppid())
    }

    pub(super) fn list() -> Vec<ProcRow> {
        let mut mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL, 0];
        let mut buf = Vec::new();
        if !sysctl(&mut mib, &mut buf) {
            return Vec::new();
        }
        buf.as_chunks::<KINFO_SIZE>()
            .0
            .iter()
            .map(|c| Kinfo(c))
            .filter(|k| k.pid() != 0 && !k.zombie())
            .map(|k| ProcRow {
                pid: k.pid(),
                ppid: k.ppid(),
                cmd: cmd_of(k.pid(), &k),
            })
            .collect()
    }

    pub(super) fn footprint(pid: u32) -> Option<u64> {
        let mut info = MaybeUninit::<libc::rusage_info_v4>::zeroed();
        // SAFETY: the buffer is one rusage_info_v4, the flavour asked for.
        let rc = unsafe {
            libc::proc_pid_rusage(
                libc::c_int::try_from(pid).ok()?,
                libc::RUSAGE_INFO_V4,
                info.as_mut_ptr().cast(),
            )
        };
        // SAFETY: rc 0 means the kernel filled the struct.
        (rc == 0).then(|| unsafe { info.assume_init() }.ri_phys_footprint)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod sys {
    use super::{ProcRow, join_args, lstart};
    use crate::store::PsFacts;
    use std::sync::OnceLock;

    /// `/proc/<pid>/stat` after the command name: the fields from `state`
    /// on. The name is in parentheses and may itself hold spaces and `)`.
    fn stat_fields(pid: u32) -> Option<Vec<String>> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let after = stat.rsplit_once(')')?.1;
        Some(after.split_whitespace().map(str::to_owned).collect())
    }

    fn boot_time() -> Option<i64> {
        static BOOT: OnceLock<Option<i64>> = OnceLock::new();
        *BOOT.get_or_init(|| {
            std::fs::read_to_string("/proc/stat")
                .ok()?
                .lines()
                .find_map(|l| l.strip_prefix("btime "))?
                .trim()
                .parse()
                .ok()
        })
    }

    fn cmd_of(pid: u32) -> String {
        match std::fs::read(format!("/proc/{pid}/cmdline")) {
            Ok(raw) if !raw.is_empty() => {
                join_args(raw.strip_suffix(&[0]).unwrap_or(&raw).split(|&b| b == 0))
            }
            // a kernel thread, or one whose arguments are hidden: `ps`
            // shows the bracketed name
            _ => std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .map(|c| format!("[{}]", c.trim_end()))
                .unwrap_or_default(),
        }
    }

    pub(super) fn facts(pid: u32) -> Option<PsFacts> {
        let fields = stat_fields(pid)?;
        let state = fields.first()?.clone();
        // field 22 of the whole line, 20 after `state`: clock ticks since boot
        let ticks: i64 = fields.get(19)?.parse().ok()?;
        // SAFETY: sysconf has no preconditions.
        let hz = i64::from(unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as i32).max(1);
        let started_at = lstart(boot_time()? + ticks / hz)?;
        Some(PsFacts {
            started_at,
            cmd: cmd_of(pid),
            state,
        })
    }

    pub(super) fn parent(pid: u32) -> Option<u32> {
        stat_fields(pid)?.get(1)?.parse().ok()
    }

    pub(super) fn list() -> Vec<ProcRow> {
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        dir.filter_map(Result::ok)
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter_map(|pid| {
                let ppid = stat_fields(pid)?.get(1)?.parse().ok()?;
                Some(ProcRow {
                    pid,
                    ppid,
                    cmd: cmd_of(pid),
                })
            })
            .collect()
    }

    pub(super) fn footprint(pid: u32) -> Option<u64> {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let kb: u64 = status
            .lines()
            .find_map(|l| l.strip_prefix("VmRSS:"))?
            .trim()
            .strip_suffix("kB")?
            .trim()
            .parse()
            .ok()?;
        Some(kb * 1024)
    }
}

/// A platform with no process table this process may read — iOS, where
/// these crates are built into the SDK's library. `ps` did not run there
/// either.
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
mod sys {
    use super::ProcRow;
    use crate::store::PsFacts;

    pub(super) fn facts(_pid: u32) -> Option<PsFacts> {
        None
    }

    pub(super) fn parent(_pid: u32) -> Option<u32> {
        None
    }

    pub(super) fn list() -> Vec<ProcRow> {
        Vec::new()
    }

    pub(super) fn footprint(_pid: u32) -> Option<u64> {
        None
    }
}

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
        let mine = facts(pid).expect("a live child is found");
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
        let mine = facts(1).expect("pid 1 is readable");
        assert_eq!(mine.started_at, ps(1, "lstart="));
        assert_eq!(parent(1), Some(0));
        assert!(list().iter().any(|r| r.pid == 1), "pid 1 is in the table");
    }

    #[test]
    fn an_exited_child_not_yet_collected_is_not_running() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        // left uncollected it stays in the table as a zombie
        std::thread::sleep(std::time::Duration::from_millis(300));
        let seen = facts(pid);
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
        assert!(crate::store::identify(pid).is_none());
    }

    #[test]
    fn pid_zero_is_no_process_as_ps_says() {
        assert!(facts(0).is_none());
        assert!(parent(0).is_none());
        assert!(crate::store::identify(0).is_none());
    }

    #[test]
    fn a_pid_with_no_process_is_none() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(facts(pid).is_none());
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
        assert_eq!(parent(me), Some(row.ppid));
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
}
