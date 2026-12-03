//! How the process table's answers are spelled: the start time as `ps`
//! spells it in the C locale, and the arguments as `ps` joins them.

use super::ProcUnreadable;

/// `epoch` seconds as `ps -o lstart=` prints them in the C locale, in
/// local time: `Sun Nov 29 15:24:33 2026`, day of month padded with a
/// space.
pub(super) fn lstart(epoch: i64) -> Option<String> {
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

pub(super) fn start_text(pid: u32, epoch: i64) -> Result<String, ProcUnreadable> {
    lstart(epoch).ok_or_else(|| {
        ProcUnreadable(format!(
            "the start time of pid {pid} ({epoch} s after the epoch) has no local time"
        ))
    })
}

/// Arguments joined by spaces, the way `ps -o command=` joins them.
pub(super) fn join_args<'a>(args: impl Iterator<Item = &'a [u8]>) -> String {
    args.map(String::from_utf8_lossy)
        .collect::<Vec<_>>()
        .join(" ")
}
