//! The words a scope refusal is said in.

use super::{HOLDER_ENV, Hold};
use chrono::DateTime;

/// A stored RFC 3339 time as this machine's clock reads it, to the second.
#[must_use]
pub fn shown(t: &str) -> String {
    DateTime::parse_from_rfc3339(t).map_or_else(
        |_| t.to_string(),
        |d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        },
    )
}

pub(super) fn unheld_text(name: &str, me: Option<&str>) -> String {
    let who = me.unwrap_or("<you>");
    format!(
        "this device is in scope {name}, which is driven only by whoever holds it, \
         and nobody does. Take it:\n  smix lease acquire --scope {name} --holder {who} --wait\n\
         then run device commands with {HOLDER_ENV}={who}."
    )
}

/// `unverified`: why the holder's own process could not be looked up, when
/// that is what kept the hold in place.
pub(super) fn refusal_text(
    name: &str,
    h: &Hold,
    me: Option<&str>,
    unverified: Option<&str>,
) -> String {
    let who = match me {
        Some(me) => format!("you run as {me}"),
        None => format!("{HOLDER_ENV} is not set"),
    };
    let until = h
        .until
        .as_deref()
        .map(|u| format!(", until {u}"))
        .unwrap_or_default();
    let unverified = match (unverified, &h.pid) {
        (Some(why), Some(p)) => format!(
            " Its process {} could not be verified ({why}), so the hold stands; \
             `ps -o pid,lstart,command -p {}` checks it by hand.",
            p.pid, p.pid
        ),
        _ => String::new(),
    };
    format!(
        "this device is in scope {name}, which {} holds (since {}{until}) — {who}.{unverified} \
         Wait for it:\n  smix lease acquire --scope {name} --holder <you> --wait\n\
         then run device commands with {HOLDER_ENV}=<you>. \
         `smix lease status --scope {name}` shows the queue.",
        h.holder,
        shown(&h.since)
    )
}

/// A scope directory that could not be listed: every scope in it is
/// unknown, so none of them can be said not to cover a device.
pub(super) fn unlisted(dir: &std::path::Path, why: &str) -> String {
    format!(
        "the scope directory {} could not be read ({why}), so whether a scope covers this \
         device cannot be told; nothing was run. Check it by hand: `ls -l {}`",
        dir.display(),
        dir.display()
    )
}
