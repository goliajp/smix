//! What `smix sim permission` says of a change: the state read afterwards,
//! held against the one asked for, or why there is none to read.

use crate::outcome::Verified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_sdk::PermissionAction;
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
        smix_simctl::tcc::Kept::Tcc(_) => {
            format!("the simulator's privacy database, where {name} is kept, gave no state for it")
        }
        smix_simctl::tcc::Kept::SpringBoard => {
            format!("SpringBoard, which keeps {name}, gave no state for it")
        }
    }
}

/// The state a change asks the device to read afterwards.
fn wanted(action: PermissionAction) -> &'static str {
    match action {
        PermissionAction::Grant => "granted",
        PermissionAction::Revoke => "denied",
        PermissionAction::Reset => "not asked",
    }
}

/// What `action` on `permission` came to, from what the device gave when
/// read afterwards: the state read and whether it is the one asked for,
/// with the line the text has under the change's own. `not_applied` is
/// what the change's own read found wrong, when it did.
pub(super) fn said(
    ios: bool,
    permission: Permission,
    action: PermissionAction,
    app: &str,
    not_applied: Option<String>,
    read: Result<Option<String>, String>,
) -> (Option<String>, Verified) {
    let (state, verified) = verdict(
        permission.name(),
        app,
        wanted(action),
        || why_unread(ios, permission),
        not_applied,
        read,
    );
    if let Some(line) = read_line(state.as_deref(), &verified) {
        println!("{line}");
    }
    (state, verified)
}

fn read_line(state: Option<&str>, verified: &Verified) -> Option<String> {
    match (state, verified.why()) {
        (Some(got), None) => Some(format!("  reads back: {got}")),
        (None, Some(why)) => Some(format!("  not read back: {why}")),
        (Some(_), Some(_)) | (None, None) => None,
    }
}

/// What was read of the permission after the change, held against what
/// was asked: the state read, when one was, and whether it is the one.
/// `not_applied` is what the change's own read found wrong, when it did.
/// `unread` is asked only when the read gave no state.
fn verdict(
    permission: &str,
    app: &str,
    want: &str,
    unread: impl FnOnce() -> String,
    not_applied: Option<String>,
    read: Result<Option<String>, String>,
) -> (Option<String>, Verified) {
    match (read, not_applied) {
        (Ok(state), Some(detail)) => {
            let read = ReadValue::of(serde_json::json!({"state": state, "applied": false}));
            (
                state,
                Verified::differs(
                    Cause::Device,
                    read,
                    format!("{app} {permission} was set to {want}, and {detail}"),
                ),
            )
        }
        (Ok(Some(got)), None) if got == want => {
            let read = Verified::read_as_asked(&got);
            (Some(got), read)
        }
        (Ok(Some(got)), None) => {
            let why = format!("{app} {permission} was set to {want} and reads {got}");
            let verified = Verified::differs(Cause::Device, ReadValue::word(got.clone()), why);
            (Some(got), verified)
        }
        (Ok(None), None) => (None, Verified::unread(unread())),
        (Err(e), _) => (
            None,
            Verified::unread(format!("{permission} could not be read back: {e}")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::Device;
    use smix_sdk::not_settable_on_a_simulator;
    use smix_simctl::SimctlPermission;
    use smix_simctl::registry::DeviceKind;
    use smix_simctl::tcc::Grant;

    #[test]
    fn the_permission_text_uses_the_same_line_for_both_unverified_outcomes() {
        use smix_error::Cause;
        use smix_runner_wire::ReadValue;

        let differs = Verified::differs(Cause::Device, ReadValue::word("denied"), "x");
        let unread = Verified::unread("x");
        let matched = Verified::read_in_a_test();
        assert_eq!(
            read_line(None, &differs).as_deref(),
            Some("  not read back: x")
        );
        assert_eq!(
            read_line(None, &unread).as_deref(),
            Some("  not read back: x")
        );
        assert_eq!(
            read_line(Some("granted"), &matched).as_deref(),
            Some("  reads back: granted")
        );
        assert_eq!(read_line(Some("denied"), &differs), None);
    }

    #[test]
    fn only_a_state_read_and_equal_to_the_one_asked_is_verified() {
        let read = |r: Result<Option<&str>, &str>| {
            verdict(
                "camera",
                "a.b",
                "granted",
                || "nowhere to read it".into(),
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
                Verified::differs(
                    Cause::Device,
                    ReadValue::word("denied"),
                    "a.b camera was set to granted and reads denied"
                )
            )
        );
        assert_eq!(
            read(Ok(None)),
            (None, Verified::unread("nowhere to read it"))
        );
        assert_eq!(
            read(Err("sqlite3: unable to open")),
            (
                None,
                Verified::unread("camera could not be read back: sqlite3: unable to open")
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
            String::new,
            Some("a.b has no runtime state for it afterwards".into()),
            Ok(Some("not asked".into())),
        );
        assert_eq!(state, Some("not asked".into()));
        assert_eq!(
            verified,
            Verified::differs(
                Cause::Device,
                ReadValue::of(serde_json::json!({"state": "not asked", "applied": false})),
                "a.b camera was set to not asked, and a.b has no runtime state for it afterwards",
            )
        );
    }

    /// The four a simulator run on 2026-12-10 answered with simctl's own
    /// refusal for every action, and no other.
    #[test]
    fn the_permissions_a_simulator_has_no_service_for_are_refused_by_name() {
        let refused: Vec<&str> = Permission::ALL
            .iter()
            .filter(|&&p| not_settable_on_a_simulator(p).is_some())
            .map(|p| p.name())
            .collect();
        assert_eq!(refused, ["bluetooth", "health", "faceid", "homekit"]);
        for &p in Permission::ALL {
            if let Some(why) = not_settable_on_a_simulator(p) {
                assert!(why.starts_with(&format!("{} cannot be set on a simulator", p.name())));
                assert!(why.contains("Nothing was sent"), "{why}");
            }
        }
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

    /// A grant, a revoke or a reset of a permission the simulator reads
    /// ended in a panic after the change was made: the reason for an
    /// unread permission was worked out for every permission, and for one
    /// that is read there was none.
    #[test]
    fn the_reason_for_no_state_is_asked_only_when_no_state_was_read() {
        let (state, verified) = verdict(
            "notifications",
            "a.b",
            "denied",
            || panic!("a state was read, and the reason for none was asked"),
            None,
            Ok(Some("denied".into())),
        );
        assert_eq!(state, Some("denied".into()));
        assert!(verified.why().is_none(), "{verified:?}");

        let mut asked = 0;
        for &p in Permission::ALL {
            for ios in [true, false] {
                assert!(!why_unread(ios, p).is_empty(), "{}", p.name());
                asked += 1;
            }
        }
        assert_eq!(asked, 2 * Permission::ALL.len());
        let why = why_unread(true, Permission::Notifications);
        assert!(
            why.contains("SpringBoard") && why.contains("gave no state"),
            "{why}"
        );
        let why = why_unread(true, Permission::Camera);
        assert!(
            why.contains("privacy database") && why.contains("gave no state"),
            "{why}"
        );
    }

    const ACTIONS: [PermissionAction; 3] = [
        PermissionAction::Grant,
        PermissionAction::Revoke,
        PermissionAction::Reset,
    ];
    const GRANTS: [Grant; 4] = [
        Grant::Allowed,
        Grant::Denied,
        Grant::Limited,
        Grant::NotAsked,
    ];

    type Read = Result<Option<String>, String>;

    /// A variant added to either enum stops this compiling until it is in
    /// the list above.
    fn every_variant_is_listed(action: PermissionAction, grant: Grant) {
        match action {
            PermissionAction::Grant | PermissionAction::Revoke | PermissionAction::Reset => {}
        }
        match grant {
            Grant::Allowed | Grant::Denied | Grant::Limited | Grant::NotAsked => {}
        }
    }

    /// Every permission and action on both platforms, with every state a
    /// read can give, with none, with a read that failed, and with a change
    /// its own read found not made: each ends in a result, and one that is
    /// not verified says why.
    #[test]
    fn every_permission_and_action_ends_in_a_result_whatever_was_read() {
        every_variant_is_listed(ACTIONS[0], GRANTS[0]);
        let refused = || Some("the package's line reads otherwise".to_owned());
        let mut reads: Vec<(Option<String>, Read)> = GRANTS
            .iter()
            .map(|grant| (None, Ok(Some(grant.word().to_owned()))))
            .collect();
        reads.push((None, Ok(None)));
        reads.push((None, Err("sqlite3: unable to open".to_owned())));
        reads.push((refused(), Ok(None)));
        reads.push((refused(), Ok(Some("granted".to_owned()))));
        assert_eq!(reads.len(), GRANTS.len() + 4);

        let mut built = 0;
        let mut as_asked = 0;
        for &permission in Permission::ALL {
            for action in ACTIONS {
                for (ios, kind) in [(true, DeviceKind::Simulator), (false, DeviceKind::Emulator)] {
                    for (not_applied, read) in &reads {
                        let at = format!(
                            "{} {action:?} ios={ios} read={read:?} not_applied={not_applied:?}",
                            permission.name()
                        );
                        let device = Device {
                            id: "D".into(),
                            kind,
                        };
                        let said = super::super::changed(
                            ios,
                            permission,
                            action,
                            "a.b",
                            device,
                            not_applied.clone(),
                            read.clone(),
                        );
                        let json = serde_json::to_value(&said).expect("a result serializes");
                        let object = json.as_object().unwrap_or_else(|| panic!("{at}: {json}"));
                        // a reading that differs fails the command
                        let ok = object["readOutcome"] != "differs";
                        assert_eq!(object["ok"], ok, "{at}");
                        assert_eq!(object["verb"], "sim permission", "{at}");
                        let state = match read {
                            Ok(Some(state)) => Some(state.as_str()),
                            Ok(None) | Err(_) => None,
                        };
                        let yes = not_applied.is_none() && state == Some(wanted(action));
                        assert_eq!(object["verified"], yes, "{at}");
                        if yes {
                            assert!(object["why"].is_null(), "{at}: {json}");
                            as_asked += 1;
                        } else {
                            let why = object["why"]
                                .as_str()
                                .unwrap_or_else(|| panic!("{at}: {json}"));
                            assert!(!why.trim().is_empty(), "{at}");
                        }
                        match state {
                            Some(state) => assert_eq!(object["after"]["state"], state, "{at}"),
                            None => assert!(object["after"].is_null(), "{at}: {json}"),
                        }
                        built += 1;
                    }
                }
            }
        }
        assert_eq!(
            built,
            Permission::ALL.len() * ACTIONS.len() * 2 * (GRANTS.len() + 4)
        );
        // of the states a read gives, one is the one an action asks for
        assert_eq!(as_asked, Permission::ALL.len() * ACTIONS.len() * 2);
    }

    #[test]
    fn a_permission_read_in_another_state_fails() {
        let (_, verified) = verdict(
            "camera",
            "a.b",
            "granted",
            || unreachable!("a state was read"),
            None,
            Ok(Some("denied".into())),
        );
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_PERMISSION.done(None, verified),
            "sim permission",
        );
    }
}
