//! A scope command reads the scope's file again after it wrote it.

use crate::cmd::host_read_back::Object;
use crate::outcome::{Verified, changes, fields};
use smix_error::Cause;
use smix_lease::scope::{Hold, Scope, ScopeDir};
use smix_runner_wire::ReadValue;

fn unreadable(e: &str) -> (Option<Object>, Verified) {
    (
        None,
        Verified::unread(format!(
            "the scope's file could not be read afterwards: {e}"
        )),
    )
}

/// What the scope read from its file says of a hold `holder` was given
/// or renewed.
fn held(read: Result<Scope, String>, holder: &str) -> (Option<Object>, Verified) {
    let scope = match read {
        Ok(scope) => scope,
        Err(e) => return unreadable(&e),
    };
    match &scope.holder {
        None => (
            Some(fields!({ "holder": null })),
            Verified::differs(
                Cause::Smix,
                ReadValue::flag(false),
                "the scope's file names no holder",
            ),
        ),
        Some(hold) => {
            let after = fields!({
                "holder": hold.holder,
                "since": hold.since,
                "lastSeen": hold.last_seen,
                "idleSecs": hold.idle_secs,
                "until": hold.until,
            });
            let verified = if hold.holder == holder {
                Verified::read_as_asked(&hold.holder)
            } else {
                Verified::differs(
                    Cause::Smix,
                    ReadValue::of(hold.holder.as_str().into()),
                    format!(
                        "the scope's file names {} as its holder, not {holder}",
                        hold.holder
                    ),
                )
            };
            (Some(after), verified)
        }
    }
}

/// What the scope read from its file says of a renewal that wrote
/// `wrote`: the holder is the same before and after one, so the time it
/// wrote is what shows it landed, and the label when one was given. A
/// later time is a later command of the same holder.
fn renewal(
    read: Result<Scope, String>,
    wrote: &Hold,
    with_until: bool,
) -> (Option<Object>, Verified) {
    let now = read.as_ref().ok().and_then(|scope| scope.holder.clone());
    let (after, verified) = held(read, &wrote.holder);
    let verified = match (verified, now) {
        (Verified::Matched(_), Some(now)) => {
            let at = |time: &str| chrono::DateTime::parse_from_rfc3339(time).ok();
            let seen = matches!((at(&now.last_seen), at(&wrote.last_seen)), (Some(now), Some(wrote)) if now >= wrote);
            match (seen, &now.until) {
                (false, _) => Verified::differs(
                    Cause::Smix,
                    ReadValue::of(now.last_seen.as_str().into()),
                    format!(
                        "the scope's file has lastSeen {}, not the {} this renewal wrote or a later one",
                        now.last_seen, wrote.last_seen
                    ),
                ),
                (true, until) if with_until && *until != wrote.until => Verified::differs(
                    Cause::Smix,
                    ReadValue::of(serde_json::json!({"until": until})),
                    match until {
                        Some(until) => format!(
                            "the scope's file has until `{until}`, not the one this renewal wrote"
                        ),
                        None => "the scope's file has no until after this renewal wrote one".into(),
                    },
                ),
                (true, until) => Verified::read_as_asked(until),
            }
        }
        (verified, _) => verified,
    };
    (after, verified)
}

/// What the scope read from its file says after `holder` let go of it.
fn let_go(read: Result<Scope, String>, holder: &str) -> (Option<Object>, Verified) {
    let scope = match read {
        Ok(scope) => scope,
        Err(e) => return unreadable(&e),
    };
    let now = scope.holder.as_ref().map(|h| h.holder.as_str());
    let queued = scope.queue.iter().any(|w| w.holder == holder);
    let verified = if now == Some(holder) {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(holder.into()),
            format!("the scope's file still names {holder} as its holder"),
        )
    } else if queued {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(queued.into()),
            format!("{holder} is still in the scope's queue"),
        )
    } else {
        Verified::read_as_asked(&(now, queued))
    };
    (Some(fields!({ "holder": now, "queued": queued })), verified)
}

/// What the scope read from its file says of a declaration.
fn covers(
    read: Result<Scope, String>,
    devices: &[String],
    require_holder: bool,
) -> (Option<Object>, Verified) {
    let scope = match read {
        Ok(scope) => scope,
        Err(e) => return unreadable(&e),
    };
    let verified = if scope.devices != devices {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(serde_json::json!(scope.devices)),
            format!(
                "the scope's file covers {}, not the devices given",
                scope.devices.join(", ")
            ),
        )
    } else if scope.require_holder != require_holder {
        Verified::differs(
            Cause::Smix,
            ReadValue::of(scope.require_holder.into()),
            format!(
                "the scope's file has requireHolder {}",
                scope.require_holder
            ),
        )
    } else {
        Verified::read_as_asked(&scope)
    };
    (
        Some(fields!({ "devices": scope.devices, "requireHolder": scope.require_holder })),
        verified,
    )
}

/// What listing the scopes again says of one that was removed.
fn undeclared(listed: Result<Vec<String>, String>, name: &str) -> (Option<Object>, Verified) {
    match listed {
        Err(e) => unreadable(&e),
        Ok(names) if names.iter().any(|n| n == name) => (
            Some(fields!({ "declared": true })),
            Verified::differs(
                Cause::Smix,
                ReadValue::of(true.into()),
                format!("{name} is still among this machine's scopes"),
            ),
        ),
        Ok(names) => (
            Some(fields!({ "declared": false })),
            Verified::read_as_asked(&names),
        ),
    }
}

/// A read-back is said, not judged: its words go into `verified`.
fn said<T>(read: Result<T, smix_lease::scope::ScopeError>) -> Result<T, String> {
    read.map_err(|e| e.to_string())
}

pub(super) fn acquired(dir: &ScopeDir, name: &str, holder: &str) {
    let (after, verified) = held(said(dir.peek(name)), holder);
    changes::LEASE_ACQUIRE
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

pub(super) fn renewed(dir: &ScopeDir, name: &str, wrote: &Hold, with_until: bool) {
    let (after, verified) = renewal(said(dir.peek(name)), wrote, with_until);
    changes::LEASE_RENEW
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

pub(super) fn released(dir: &ScopeDir, name: &str, holder: &str) {
    let (after, verified) = let_go(said(dir.peek(name)), holder);
    changes::LEASE_RELEASE
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

pub(super) fn declared(dir: &ScopeDir, name: &str, devices: &[String], require_holder: bool) {
    let (after, verified) = covers(said(dir.peek(name)), devices, require_holder);
    changes::LEASE_SCOPE
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

pub(super) fn removed(dir: &ScopeDir, name: &str) {
    let (after, verified) = undeclared(said(dir.names()), name);
    changes::LEASE_SCOPE
        .done(None, verified)
        .after_read(after.as_ref())
        .print();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scope(file: serde_json::Value) -> Result<Scope, String> {
        Ok(serde_json::from_value(file).expect("a scope's file"))
    }

    fn hold(holder: &str) -> serde_json::Value {
        json!({ "holder": holder, "since": "s", "lastSeen": "l", "idleSecs": 90 })
    }

    fn why(verified: &Verified) -> &str {
        verified.why().expect("verified")
    }

    #[test]
    fn a_hold_is_verified_by_the_holder_the_file_names() {
        let file = || scope(json!({ "devices": ["d"], "holder": hold("a") }));
        let (after, verified) = held(file(), "a");
        assert_eq!(verified, Verified::read_in_a_test());
        let after = serde_json::Value::Object(after.expect("read"));
        assert_eq!(after["holder"], "a");
        assert_eq!(after["idleSecs"], 90);
        assert!(after["until"].is_null(), "{after}");

        assert!(why(&held(file(), "b").1).contains("names a as its holder, not b"));
        assert!(why(&held(scope(json!({ "devices": ["d"] })), "a").1).contains("no holder"));
        let (after, verified) = held(Err("s.json: EIO".into()), "a");
        assert!(after.is_none());
        assert!(why(&verified).contains("s.json: EIO"));
    }

    #[test]
    fn a_renewal_is_verified_by_the_time_and_the_label_it_wrote() {
        let hold_at = |seen: &str, until: Option<&str>| Hold {
            until: until.map(str::to_string),
            last_seen: seen.into(),
            ..serde_json::from_value(hold("a")).expect("a hold")
        };
        let file = |seen: &str, until: Option<&str>| {
            scope(json!({ "devices": ["d"], "holder": hold_at(seen, until) }))
        };
        let (at, later) = ("2026-08-06T10:00:05+00:00", "2026-08-06T10:00:09+00:00");
        let wrote = hold_at(at, Some("10:30 tests"));

        let (after, verified) = renewal(file(at, Some("10:30 tests")), &wrote, true);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            serde_json::Value::Object(after.expect("read"))["lastSeen"],
            at
        );
        // the holder's next command moved the time on
        assert_eq!(
            renewal(file(later, Some("10:30 tests")), &wrote, true).1,
            Verified::read_in_a_test()
        );

        let earlier = renewal(file("2026-08-06T10:00:01+00:00", None), &wrote, false);
        assert!(why(&earlier.1).contains("lastSeen 2026-08-06T10:00:01+00:00, not the"));
        let other = renewal(file(at, Some("09:30 build")), &wrote, true);
        assert!(why(&other.1).contains("until `09:30 build`, not the one this renewal wrote"));
        let none = renewal(file(at, None), &wrote, true);
        assert!(why(&none.1).contains("no until after this renewal wrote one"));
        // a renewal without --until wrote no label and compares none
        assert_eq!(
            renewal(file(at, Some("09:30 build")), &wrote, false).1,
            Verified::read_in_a_test()
        );

        let taken = scope(json!({ "devices": ["d"], "holder": hold("b") }));
        assert!(why(&renewal(taken, &wrote, true).1).contains("names b as its holder, not a"));
    }

    #[test]
    fn a_release_is_verified_when_the_file_names_the_holder_nowhere() {
        let (after, verified) = let_go(scope(json!({ "devices": ["d"] })), "a");
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(after, Some(fields!({ "holder": null, "queued": false })));
        // the next in line has it now
        let next = let_go(scope(json!({ "devices": ["d"], "holder": hold("b") })), "a");
        assert_eq!(next.1, Verified::read_in_a_test());
        let still = let_go(scope(json!({ "devices": ["d"], "holder": hold("a") })), "a");
        assert!(why(&still.1).contains("still names a"));
    }

    #[test]
    fn a_declaration_is_verified_by_the_devices_and_the_rule_read() {
        let file = || scope(json!({ "devices": ["d", "e"], "requireHolder": true }));
        let asked = ["d".to_string(), "e".to_string()];
        let (after, verified) = covers(file(), &asked, true);
        assert_eq!(verified, Verified::read_in_a_test());
        assert_eq!(
            after,
            Some(fields!({ "devices": ["d", "e"], "requireHolder": true }))
        );
        assert!(why(&covers(file(), &asked[..1], true).1).contains("covers d, e"));
        assert!(why(&covers(file(), &asked, false).1).contains("requireHolder true"));
    }

    #[test]
    fn a_removal_is_verified_by_a_listing_without_the_scope() {
        assert_eq!(
            undeclared(Ok(vec!["t".into()]), "s").1,
            Verified::read_in_a_test()
        );
        let still = undeclared(Ok(vec!["s".into(), "t".into()]), "s");
        assert!(why(&still.1).contains("still among"));
        assert_eq!(still.0, Some(fields!({ "declared": true })));
    }

    #[test]
    fn a_scope_held_by_another_fails_the_hold() {
        let file = scope(json!({ "devices": ["d"], "holder": hold("a") }));
        let (_, verified) = held(file, "b");
        crate::outcome::held::result_fails_on_what_it_read(
            changes::LEASE_ACQUIRE.done(None, verified),
            "lease acquire",
        );
    }
}
