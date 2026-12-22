//! The row of each `smix sim` command by the command's name, for its help,
//! where clap has a name and no parsed action.

use super::Row;

/// The row of each command that acts on a device.
const ROWS: &[(&str, Row)] = &[
    ("screenshot", Row::Action("screenshot")),
    ("launch", Row::Action("launch")),
    ("terminate", Row::Action("terminate")),
    ("install", Row::Action("install")),
    ("uninstall", Row::Action("uninstall")),
    ("clear-data", Row::Action("clear_app_sandbox")),
    ("openurl", Row::Action("open_url")),
    ("permission", Row::Action("set_permission")),
    ("push", Row::Action("send_push")),
    ("keychain-reset", Row::Action("keychain_reset")),
    ("reverse", Row::Action("reverse_port")),
    ("wake", Row::Action("wake")),
    ("stay-awake", Row::Action("set_stay_awake")),
    ("frontmost", Row::Action("frontmost_app")),
    ("crashes", Row::Action("crash_reports")),
    ("boot", Row::Command("power_on")),
    ("shutdown", Row::Command("power_off")),
    ("erase", Row::Command("erase")),
    ("delete", Row::Command("delete")),
    ("repair", Row::Command("repair_posterboard")),
    ("posture", Row::Command("set_posture")),
    ("lock", Row::Command("lock")),
    ("orientation", Row::Command("turn")),
    ("accessibility", Row::Command("accessibility")),
    ("settings", Row::Command("settings")),
    ("locale", Row::Command("settings")),
    ("navigation", Row::Command("navigation")),
    ("split", Row::Command("split_screen")),
    ("keyboard", Row::Command("hardware_keyboard")),
    ("log", Row::Command("app_log")),
    ("exec", Row::Command("exec")),
    ("notification list", Row::Command("notifications")),
    ("notification tap", Row::Command("open_notification")),
];

/// The row of `smix sim <name>`; `None` where it acts on no device.
pub(crate) fn sim_row_named(name: &str) -> Option<Row> {
    ROWS.iter()
        .find(|(command, _)| *command == name)
        .map(|(_, row)| *row)
}

/// The commands of `smix sim` that read `row`.
#[cfg(test)]
pub(crate) fn sim_commands_of(row: Row) -> Vec<&'static str> {
    ROWS.iter()
        .filter(|(_, of)| *of == row)
        .map(|(command, _)| *command)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::every_verb::tests::{every_sim_action, typed};
    use super::super::row_of;
    use super::*;
    use std::collections::BTreeMap;

    /// The name a command's help reads and the action a command line parses
    /// to lead to one row.
    #[test]
    fn a_command_s_name_and_its_action_name_the_same_row() {
        let by_action: BTreeMap<&str, Row> = every_sim_action()
            .into_iter()
            .map(|(verb, action)| (typed(verb, &action), row_of(&action)))
            .filter(|(_, row)| *row != Row::NoDevice)
            .collect();
        let by_name: BTreeMap<&str, Row> = ROWS.iter().copied().collect();
        assert_eq!(by_name, by_action);
        assert_eq!((ROWS.len(), by_name.len()), (33, 33));
    }
}
