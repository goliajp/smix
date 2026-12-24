//! Which activity starts an app, and whether the device lets it start.
//!
//! `cmd package resolve-activity` answers `No activity found` for every
//! app that is not direct-boot aware while the user is still locked (a
//! PIN set and not yet entered since the boot). The package's own filter
//! table in `dumpsys package` lists the launcher either way, and
//! `dumpsys user` says whether the user is locked.

/// The categories an app is started through, in the order tried: a
/// phone's launcher, then a TV's.
const LAUNCHERS: [&str; 2] = [
    "android.intent.category.LAUNCHER",
    "android.intent.category.LEANBACK_LAUNCHER",
];
const MAIN: &str = "android.intent.action.MAIN";

/// The activity `am start -n <pkg>/<this>` takes, from `dumpsys package
/// <pkg>`: the first MAIN filter in a launcher category of the
/// `Activity Resolver Table`.
#[must_use]
pub fn launcher_from_dumpsys(text: &str, pkg: &str) -> Option<String> {
    let component = format!("{pkg}/");
    // (action heading, activity, the filter's Action / Category lines)
    let mut filters: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    let mut heading = "";
    let mut in_table = false;
    for line in text.lines() {
        let t = line.trim();
        if !line.starts_with(' ') && !t.is_empty() {
            in_table = t == "Activity Resolver Table:";
            continue;
        }
        if !in_table || t.is_empty() {
            continue;
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        if let [_, name, "filter", _] = words[..] {
            filters.push((heading, name, Vec::new()));
        } else if let Some(h) = t.strip_suffix(':').filter(|h| !h.contains(' ')) {
            heading = h;
        } else if let Some((_, _, lines)) = filters.last_mut() {
            lines.push(t);
        }
    }
    let quoted = |key: &str, value: &str| format!("{key}: \"{value}\"");
    LAUNCHERS.iter().find_map(|category| {
        filters
            .iter()
            .filter(|(h, _, lines)| *h == MAIN || lines.contains(&quoted("Action", MAIN).as_str()))
            .find(|(_, _, lines)| lines.contains(&quoted("Category", category).as_str()))
            .and_then(|(_, name, _)| name.strip_prefix(&component))
            .map(relative)
    })
}

/// `.Main` names a class relative to the package and `com.x.ui.Main` one
/// in full; a bare `Main` is relative.
fn relative(activity: &str) -> String {
    if activity.contains('.') {
        activity.to_string()
    } else {
        format!(".{activity}")
    }
}

/// Where the first started user is on its way from boot to unlocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserState {
    /// `BOOTING`: the user is being started.
    Booting,
    /// `RUNNING_LOCKED`: started, its storage still locked. Every boot
    /// passes through this; a device with a credential stays here until
    /// it is entered. Which of the two it is, `dumpsys lock_settings`
    /// says ([`crate::credential_is_set`]).
    Locked,
    /// `RUNNING_UNLOCKING`: the storage is being unlocked, which no
    /// credential is waited for.
    Unlocking,
    /// `RUNNING_UNLOCKED`.
    Unlocked,
}

/// `dumpsys user`'s `Started users state: [0=RUNNING_LOCKED]` line,
/// trimmed, when it is there.
#[must_use]
pub fn started_users_line(dumpsys_user: &str) -> Option<&str> {
    dumpsys_user
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("Started users state:"))
}

/// The state of the first started user, from `dumpsys user`. `None` when
/// the line is not there to read or names a state not listed here.
#[must_use]
pub fn user_state(dumpsys_user: &str) -> Option<UserState> {
    let line = started_users_line(dumpsys_user)?.strip_prefix("Started users state:")?;
    let state = line.trim().trim_matches(['[', ']']).split(',').next()?;
    let (_, state) = state.trim().split_once('=')?;
    match state {
        "BOOTING" => Some(UserState::Booting),
        "RUNNING_LOCKED" => Some(UserState::Locked),
        "RUNNING_UNLOCKING" => Some(UserState::Unlocking),
        "RUNNING_UNLOCKED" => Some(UserState::Unlocked),
        _ => None,
    }
}

/// Whether the current user is still locked, from `dumpsys user`'s
/// `Started users state: [0=RUNNING_LOCKED]`. `None` when the line is
/// not there to read, and for a user still being started. A user without
/// a credential is locked too for a while on every boot, so `true` does
/// not say that a credential is set or waited for.
#[must_use]
pub fn user_is_locked(dumpsys_user: &str) -> Option<bool> {
    match user_state(dumpsys_user)? {
        UserState::Booting => None,
        UserState::Locked | UserState::Unlocking => Some(true),
        UserState::Unlocked => Some(false),
    }
}

/// Pull the activity out of `cmd package resolve-activity --brief`.
///
/// Two lines on a hit — a `priority=… isDefault=…` header, then the
/// component as `<pkg>/<activity>` — and the single line
/// `No activity found` on a miss. Captured from an API 33 emulator on
/// 2026-07-22; the fixtures under `tests/fixtures/` are that output
/// verbatim, so this stays checkable without a device.
///
/// `None`: the device named none — a locked user does that for most
/// apps — and the caller reads [`launcher_from_dumpsys`] next.
///
/// A class in the application's package may be abbreviated to `.Class`.
/// A class in another namespace must keep its fully qualified name.
#[must_use]
pub fn parse_resolved_activity(text: &str, bundle_id: &str) -> Option<String> {
    let prefix = format!("{bundle_id}/");
    let class = text
        .lines()
        .find_map(|line| line.trim().strip_prefix(&prefix))?;
    let class = class
        .strip_prefix(bundle_id)
        .filter(|tail| tail.starts_with('.'))
        .unwrap_or(class);
    let activity = relative(class);
    (activity.len() > 1).then_some(activity)
}

#[cfg(test)]
mod tests {
    use super::*;

    // `adb shell dumpsys package dev.smix.fixture` on an API 36 emulator
    // with a PIN set, rebooted and not unlocked (2026-11-04)
    const LOCKED: &str = include_str!("../tests/fixtures/dumpsys-package-locked-api36.txt");

    #[test]
    fn the_launcher_is_read_from_the_filter_table_while_locked() {
        assert_eq!(
            launcher_from_dumpsys(LOCKED, "dev.smix.fixture").as_deref(),
            Some(".MainActivity")
        );
        assert_eq!(launcher_from_dumpsys(LOCKED, "dev.smix.other"), None);
    }

    // the shape of a consumer app's table on API 36: a phone
    // entry and a TV entry, neither called `.MainActivity`
    const TWO_ENTRIES: &str = "Activity Resolver Table:
  Non-Data Actions:
      android.intent.action.MAIN:
        1b440a6 com.x/.nativeapp.tv.TvActivity filter bd64ae7
          Action: \"android.intent.action.MAIN\"
          Category: \"android.intent.category.LEANBACK_LAUNCHER\"
        42bca85 com.x/.nativeapp.MainActivity filter 637f0da
          Action: \"android.intent.action.MAIN\"
          Category: \"android.intent.category.LAUNCHER\"
      android.intent.action.VIEW:
        5aa0011 com.x/.Links filter 1100aa0
          Action: \"android.intent.action.VIEW\"
          Category: \"android.intent.category.LAUNCHER\"

Receiver Resolver Table:
  Non-Data Actions:
      android.intent.action.MAIN:
        77aa001 com.x/.Rx filter 0011aa7
          Category: \"android.intent.category.LAUNCHER\"
";

    #[test]
    fn a_phone_launcher_comes_before_a_tv_one_and_other_tables_do_not_count() {
        assert_eq!(
            launcher_from_dumpsys(TWO_ENTRIES, "com.x").as_deref(),
            Some(".nativeapp.MainActivity")
        );
        // the phone entry's category is the line before the VIEW heading
        let phone = "android.intent.category.LAUNCHER\"\n      android.intent.action.VIEW";
        assert_eq!(TWO_ENTRIES.matches(phone).count(), 1);
        let tv_only = TWO_ENTRIES.replace(
            phone,
            "android.intent.category.DEFAULT\"\n      android.intent.action.VIEW",
        );
        assert_eq!(
            launcher_from_dumpsys(&tv_only, "com.x").as_deref(),
            Some(".nativeapp.tv.TvActivity")
        );
    }

    #[test]
    fn the_user_state_reads_locked_unlocked_or_unknown() {
        // `dumpsys user` lines from the same emulator, locked then unlocked
        assert_eq!(
            user_is_locked("  Started users state: [0=RUNNING_LOCKED]\n"),
            Some(true)
        );
        assert_eq!(
            user_is_locked("  Started users state: [0=RUNNING_UNLOCKED]\n"),
            Some(false)
        );
        assert_eq!(user_is_locked("Users:\n  UserInfo{0:Owner:c13}\n"), None);
    }
}
