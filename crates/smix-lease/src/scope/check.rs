//! Whether a scope keeps a device command off its devices.

use chrono::Utc;

use super::text::{self, refusal_text, unheld_text};
use super::{Alive, ScopeDir};
use crate::ProcIdentity;

/// The scope that keeps a command from `me` off `targets`, or `None`.
///
/// `targets` are every name the command's devices are known by; `ids`
/// gives the same for a scope's declared device. A scope covering one of
/// the targets refuses when somebody other than `me` holds it, and is
/// renewed when `me` does; one that requires a holder refuses while nobody
/// holds it. A scope that cannot be read refuses: answering
/// yes there would make the check absent on any machine whose scopes are
/// broken.
pub fn refusal(
    dir: &ScopeDir,
    targets: &std::collections::BTreeSet<String>,
    ids: &dyn Fn(&str) -> std::collections::BTreeSet<String>,
    me: Option<&str>,
    alive: &Alive<'_>,
) -> Option<String> {
    match check(dir, targets, ids, me, alive) {
        Check::Refused(why) => Some(why),
        Check::Covered | Check::Uncovered => None,
    }
}

/// What [`check`] found for a command's devices.
#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    /// A scope keeps the command off them; the text says whose.
    Refused(String),
    /// A scope covers one of them and lets the command run.
    Covered,
    /// No scope covers any of them, or the command names no device.
    Uncovered,
}

/// [`refusal`], also telling apart a device no scope covers. A holder
/// driving such a device has nothing that renews its own scope or keeps
/// the next holder off that device.
pub fn check(
    dir: &ScopeDir,
    targets: &std::collections::BTreeSet<String>,
    ids: &dyn Fn(&str) -> std::collections::BTreeSet<String>,
    me: Option<&str>,
    alive: &Alive<'_>,
) -> Check {
    if targets.is_empty() {
        return Check::Uncovered;
    }
    let mut covered = false;
    let names = match dir.names() {
        Ok(names) => names,
        Err(why) => return Check::Refused(text::unlisted(dir.path(), &why.to_string())),
    };
    for name in names {
        // Membership changes only when a scope is declared, so a read
        // without the lock settles a device the scope does not cover.
        // Taking the lock for it made every device command on the machine
        // wait behind the scope's holders.
        if let Ok(s) = dir.peek(&name)
            && s.devices.iter().all(|m| ids(m).is_disjoint(targets))
        {
            continue;
        }
        let read = dir.update(&name, |s| {
            let now = Utc::now();
            // why the holder's process could not be read, for the refusal
            let unverified = std::cell::RefCell::new(None);
            let held_by = s.holder.as_ref().and_then(|h| h.pid.clone());
            let settled = s.settle(now, &|p: &ProcIdentity| {
                let r = alive(p);
                if let Err(why) = &r
                    && held_by.as_ref() == Some(p)
                {
                    unverified.replace(Some(why.clone()));
                }
                r
            });
            if let Err(why) = settled {
                return Check::Refused(format!("scope {name}: {why}"));
            }
            if !s.devices.iter().any(|m| !ids(m).is_disjoint(targets)) {
                return Check::Uncovered;
            }
            match (&s.holder, me) {
                (None, _) if s.require_holder => Check::Refused(unheld_text(&name, me)),
                (None, _) => Check::Covered,
                (Some(h), Some(me)) if h.holder == me => {
                    s.touch(me, now);
                    Check::Covered
                }
                (Some(h), _) => {
                    Check::Refused(refusal_text(&name, h, me, unverified.borrow().as_deref()))
                }
            }
        });
        match read {
            Ok(Check::Uncovered) => {}
            Ok(Check::Covered) => covered = true,
            Ok(refused @ Check::Refused(_)) => return refused,
            Err(e) => return Check::Refused(format!("scope {name} could not be read: {e}")),
        }
    }
    if covered {
        Check::Covered
    } else {
        Check::Uncovered
    }
}
