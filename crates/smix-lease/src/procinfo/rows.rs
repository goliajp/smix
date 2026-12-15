//! The whole process table and per-process memory, for display. A row
//! that cannot be read is left out: nothing here decides who holds a
//! device.

use std::collections::HashMap;

/// Physical footprint in bytes of each of `pids` that could be read —
/// the number `footprint` and Activity Monitor's Memory column report.
/// A pid that is gone or belongs to another user is left out.
#[must_use]
pub fn footprints(pids: &[u32]) -> HashMap<u32, u64> {
    pids.iter()
        .filter_map(|&p| footprint(p).map(|b| (p, b)))
        .collect()
}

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

#[cfg(target_os = "macos")]
/// Every process this user can see, with its parent and command line.
#[must_use]
pub fn list() -> Vec<ProcRow> {
    use super::sys::{KINFO_SIZE, Kinfo, cmd_of, sysctl};
    let mut mib = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL, 0];
    let mut buf = Vec::new();
    if sysctl(&mut mib, &mut buf).is_err() {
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

#[cfg(target_os = "macos")]
fn footprint(pid: u32) -> Option<u64> {
    use std::mem::MaybeUninit;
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

#[cfg(any(target_os = "linux", target_os = "android"))]
/// Every process this user can see, with its parent and command line.
#[must_use]
pub fn list() -> Vec<ProcRow> {
    use super::sys::{cmd_of, read_stat};
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let ppid = read_stat(pid).ok()??.ppid;
            Some(ProcRow {
                pid,
                ppid,
                cmd: cmd_of(pid),
            })
        })
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn footprint(pid: u32) -> Option<u64> {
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

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
/// Every process this user can see, with its parent and command line.
#[must_use]
pub fn list() -> Vec<ProcRow> {
    Vec::new()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
fn footprint(_pid: u32) -> Option<u64> {
    None
}
