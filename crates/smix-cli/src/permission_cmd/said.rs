//! What `smix sim permission` says of a change: the state read afterwards,
//! held against the one asked for, or why there is none to read.

use crate::outcome::Verified;
use smix_sdk::device_control::Permission;

/// Why a permission has no state to read on this platform.
pub(super) fn why_unread(ios: bool, permission: Permission) -> String {
    let name = permission.name();
    if !ios {
        return format!(
            "{name} is not an Android runtime permission, so the package has no line to read"
        );
    }
    let Some(p) = permission.to_simctl() else {
        return format!("{name} is an Android permission; a simulator keeps nothing for it");
    };
    match smix_simctl::tcc::kept(p) {
        smix_simctl::tcc::Kept::Locationd => format!(
            "iOS keeps {name} outside the simulator's privacy database, where smix does not read"
        ),
        smix_simctl::tcc::Kept::Unmapped => format!(
            "smix maps no TCC service for {name}, so the simulator's privacy database is not read for it"
        ),
        smix_simctl::tcc::Kept::Tcc(_) | smix_simctl::tcc::Kept::SpringBoard => {
            unreachable!("{name} is read: from the privacy database, or from SpringBoard")
        }
    }
}

/// What was read of the permission after the change, held against what
/// was asked: the state read, when one was, and whether it is the one.
/// `not_applied` is what the change's own read found wrong, when it did.
pub(super) fn verdict(
    permission: &str,
    app: &str,
    want: &str,
    unread: String,
    not_applied: Option<String>,
    read: Result<Option<String>, String>,
) -> (Option<String>, Verified) {
    match (read, not_applied) {
        (Ok(state), Some(detail)) => (
            state,
            Verified::No(format!(
                "{app} {permission} was set to {want}, and {detail}"
            )),
        ),
        (Ok(Some(got)), None) if got == want => {
            let read = Verified::read_as_asked(&got);
            (Some(got), read)
        }
        (Ok(Some(got)), None) => {
            let why = format!("{app} {permission} was set to {want} and reads {got}");
            (Some(got), Verified::No(why))
        }
        (Ok(None), None) => (None, Verified::No(unread)),
        (Err(e), _) => (
            None,
            Verified::No(format!("{permission} could not be read back: {e}")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::SimctlPermission;

    #[test]
    fn only_a_state_read_and_equal_to_the_one_asked_is_verified() {
        let read = |r: Result<Option<&str>, &str>| {
            verdict(
                "camera",
                "a.b",
                "granted",
                "nowhere to read it".into(),
                None,
                r.map(|s| s.map(str::to_owned)).map_err(str::to_owned),
            )
        };
        assert_eq!(
            read(Ok(Some("granted"))),
            (Some("granted".into()), Verified::read_in_a_test())
        );
        assert_eq!(
            read(Ok(Some("denied"))),
            (
                Some("denied".into()),
                Verified::No("a.b camera was set to granted and reads denied".into())
            )
        );
        assert_eq!(
            read(Ok(None)),
            (None, Verified::No("nowhere to read it".into()))
        );
        assert_eq!(
            read(Err("sqlite3: unable to open")),
            (
                None,
                Verified::No("camera could not be read back: sqlite3: unable to open".into())
            )
        );
    }

    /// The change's own read found it not made: no later read makes it so.
    #[test]
    fn a_change_its_own_read_found_not_made_is_never_verified() {
        let (state, verified) = verdict(
            "camera",
            "a.b",
            "not asked",
            String::new(),
            Some("a.b has no runtime state for it afterwards".into()),
            Ok(Some("not asked".into())),
        );
        assert_eq!(state, Some("not asked".into()));
        assert_eq!(
            verified,
            Verified::No(
                "a.b camera was set to not asked, and a.b has no runtime state for it afterwards"
                    .into()
            )
        );
    }

    #[test]
    fn a_permission_smix_has_no_service_for_is_not_said_to_be_kept_elsewhere() {
        for unmapped in [Permission::FaceId, Permission::Health] {
            let why = why_unread(true, unmapped);
            assert!(why.starts_with("smix maps no TCC service for "), "{why}");
            assert!(!why.contains("iOS keeps"), "{why}");
        }
        for location in [Permission::Location, Permission::LocationAlways] {
            let why = why_unread(true, location);
            assert!(
                why.starts_with("iOS keeps location") && why.contains("privacy database"),
                "{why}"
            );
        }
        let why = why_unread(false, Permission::FaceId);
        assert!(why.contains("not an Android runtime permission"), "{why}");
        // every permission a simulator leaves unread has a reason, and the
        // ones it reads are not asked for one
        let unread: Vec<Permission> = Permission::ALL
            .iter()
            .copied()
            .filter(|p| {
                p.to_simctl().is_some_and(|s| {
                    s != SimctlPermission::Notifications && smix_simctl::tcc::service(s).is_none()
                })
            })
            .collect();
        assert_eq!(unread.len(), 4, "{unread:?}");
        for p in unread {
            assert!(!why_unread(true, p).is_empty());
        }
    }
}
