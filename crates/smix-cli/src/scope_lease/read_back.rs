//! A scope command reads the scope's file again after it wrote it.

use crate::cmd::host_read_back::{Object, print};
use crate::outcome::{Verified, changes, fields};
use smix_lease::scope::{Scope, ScopeDir};

fn unreadable(e: &str) -> (Option<Object>, Verified) {
    (
        None,
        Verified::No(format!(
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
            Verified::No("the scope's file names no holder".into()),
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
                Verified::Yes
            } else {
                Verified::No(format!(
                    "the scope's file names {} as its holder, not {holder}",
                    hold.holder
                ))
            };
            (Some(after), verified)
        }
    }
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
        Verified::No(format!(
            "the scope's file still names {holder} as its holder"
        ))
    } else if queued {
        Verified::No(format!("{holder} is still in the scope's queue"))
    } else {
        Verified::Yes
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
        Verified::No(format!(
            "the scope's file covers {}, not the devices given",
            scope.devices.join(", ")
        ))
    } else if scope.require_holder != require_holder {
        Verified::No(format!(
            "the scope's file has requireHolder {}",
            scope.require_holder
        ))
    } else {
        Verified::Yes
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
            Verified::No(format!("{name} is still among this machine's scopes")),
        ),
        Ok(_) => (Some(fields!({ "declared": false })), Verified::Yes),
    }
}

pub(super) fn acquired(dir: &ScopeDir, name: &str, holder: &str) {
    let (after, verified) = held(dir.peek(name), holder);
    print(changes::LEASE_ACQUIRE.done(None, verified), after);
}

pub(super) fn renewed(dir: &ScopeDir, name: &str, holder: &str) {
    let (after, verified) = held(dir.peek(name), holder);
    print(changes::LEASE_RENEW.done(None, verified), after);
}

pub(super) fn released(dir: &ScopeDir, name: &str, holder: &str) {
    let (after, verified) = let_go(dir.peek(name), holder);
    print(changes::LEASE_RELEASE.done(None, verified), after);
}

pub(super) fn declared(dir: &ScopeDir, name: &str, devices: &[String], require_holder: bool) {
    let (after, verified) = covers(dir.peek(name), devices, require_holder);
    print(changes::LEASE_SCOPE.done(None, verified), after);
}

pub(super) fn removed(dir: &ScopeDir, name: &str) {
    let (after, verified) = undeclared(dir.names(), name);
    print(changes::LEASE_SCOPE.done(None, verified), after);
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
        match verified {
            Verified::No(why) => why,
            Verified::Yes => panic!("verified"),
        }
    }

    #[test]
    fn a_hold_is_verified_by_the_holder_the_file_names() {
        let file = || scope(json!({ "devices": ["d"], "holder": hold("a") }));
        let (after, verified) = held(file(), "a");
        assert_eq!(verified, Verified::Yes);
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
    fn a_release_is_verified_when_the_file_names_the_holder_nowhere() {
        let (after, verified) = let_go(scope(json!({ "devices": ["d"] })), "a");
        assert_eq!(verified, Verified::Yes);
        assert_eq!(after, Some(fields!({ "holder": null, "queued": false })));
        // the next in line has it now
        let next = let_go(scope(json!({ "devices": ["d"], "holder": hold("b") })), "a");
        assert_eq!(next.1, Verified::Yes);
        let still = let_go(scope(json!({ "devices": ["d"], "holder": hold("a") })), "a");
        assert!(why(&still.1).contains("still names a"));
    }

    #[test]
    fn a_declaration_is_verified_by_the_devices_and_the_rule_read() {
        let file = || scope(json!({ "devices": ["d", "e"], "requireHolder": true }));
        let asked = ["d".to_string(), "e".to_string()];
        let (after, verified) = covers(file(), &asked, true);
        assert_eq!(verified, Verified::Yes);
        assert_eq!(
            after,
            Some(fields!({ "devices": ["d", "e"], "requireHolder": true }))
        );
        assert!(why(&covers(file(), &asked[..1], true).1).contains("covers d, e"));
        assert!(why(&covers(file(), &asked, false).1).contains("requireHolder true"));
    }

    #[test]
    fn a_removal_is_verified_by_a_listing_without_the_scope() {
        assert_eq!(undeclared(Ok(vec!["t".into()]), "s").1, Verified::Yes);
        let still = undeclared(Ok(vec!["s".into(), "t".into()]), "s");
        assert!(why(&still.1).contains("still among"));
        assert_eq!(still.0, Some(fields!({ "declared": true })));
    }
}
