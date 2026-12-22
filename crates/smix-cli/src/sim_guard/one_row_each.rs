//! Each `sim` verb that names a device is answered by one row of the two
//! platform tables, and refused in that row's words.

#[cfg(test)]
mod tests {
    use super::super::every_verb::tests::every_sim_action;
    use super::super::*;
    use smix_sdk::device_control::{ACTION_PLATFORMS, COMMAND_PLATFORMS};
    use std::collections::BTreeSet;

    /// Both platform tables' rows, one after the other.
    fn every_row() -> Vec<(&'static str, [Availability; 4])> {
        [ACTION_PLATFORMS, COMMAND_PLATFORMS].concat()
    }

    /// The verbs that act on a device, with the row each names.
    fn verbs_with_a_row() -> Vec<(&'static str, SimAction, &'static str)> {
        every_sim_action()
            .into_iter()
            .filter_map(|(verb, action)| match row_of(&action) {
                Row::NoDevice => None,
                Row::Action(row) | Row::Command(row) => Some((verb, action, row)),
            })
            .collect()
    }

    #[test]
    fn every_sim_command_that_names_a_device_has_one_row() {
        let mut walked = 0;
        for (verb, action, row) in verbs_with_a_row() {
            let found = every_row().iter().filter(|(name, _)| *name == row).count();
            assert_eq!(found, 1, "`smix sim {verb}` names the row {row}");
            for kind in DeviceKind::ALL {
                assert!(
                    row_of(&action).cell(kind).is_some(),
                    "`smix sim {verb}`: {row} is not in the table it is said to be in"
                );
            }
            walked += 1;
        }
        assert_eq!(walked, 33, "the number of verbs with a row changed");

        // a verb leaving the walk above would leave it silently
        let on_the_books: BTreeSet<_> = every_sim_action()
            .into_iter()
            .filter(|(_, action)| row_of(action) == Row::NoDevice)
            .map(|(verb, _)| verb)
            .collect();
        assert_eq!(
            on_the_books,
            BTreeSet::from([
                "allow-destructive",
                "budget",
                "create",
                "list",
                "register",
                "resolve",
                "revoke-destructive",
                "unregister",
            ])
        );
    }

    #[test]
    fn no_command_is_answered_by_two_rows() {
        let names = |table: &[(&'static str, [Availability; 4])]| -> BTreeSet<&'static str> {
            table.iter().map(|(name, _)| *name).collect()
        };
        let (actions, commands) = (names(ACTION_PLATFORMS), names(COMMAND_PLATFORMS));
        assert_eq!(
            (actions.len(), commands.len()),
            (ACTION_PLATFORMS.len(), COMMAND_PLATFORMS.len()),
            "a row is written twice in one table"
        );
        let both: Vec<_> = actions.intersection(&commands).collect();
        assert!(both.is_empty(), "rows of both tables: {both:?}");

        let asked: BTreeSet<_> = every_sim_action()
            .iter()
            .filter_map(|(_, action)| match row_of(action) {
                Row::Command(row) => Some(row),
                Row::Action(_) | Row::NoDevice => None,
            })
            .collect();
        assert_eq!(
            asked, commands,
            "the rows the commands ask and the rows COMMAND_PLATFORMS has"
        );
    }

    #[test]
    fn a_refusal_is_the_cell_s_sentence() {
        const DEVICE: &str = "MADE-UP-DEVICE";
        let (mut refused, mut works) = (0, 0);
        for (verb, action, row) in verbs_with_a_row() {
            let (_, cells) = *every_row()
                .iter()
                .find(|(name, _)| *name == row)
                .expect("held by the walk above");
            for (kind, cell) in DeviceKind::ALL.iter().zip(cells) {
                let said = refusal_for(&action, DEVICE, *kind);
                match cell {
                    Availability::Works => {
                        assert_eq!(said, None, "`smix sim {verb}` on {kind:?}");
                        works += 1;
                    }
                    Availability::RefusedByName { why, instead, .. } => {
                        assert_eq!(
                            said,
                            Some(format!(
                                "{DEVICE} cannot do this: {why}\nInstead: {instead}"
                            )),
                            "`smix sim {verb}` on {kind:?}"
                        );
                        refused += 1;
                    }
                }
            }
        }
        assert_eq!(
            (refused, works),
            (60, 72),
            "cells refused and cells that work"
        );
    }

    #[test]
    fn the_cli_keeps_no_list_of_its_own() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let (mut tables, mut kept) = (0, Vec::new());
        let mut dirs = vec![src];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).expect("a source directory") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("a source file");
                    tables += text.matches("COMMAND_PLATFORMS").count();
                    // split, so that this file does not name them
                    for name in [concat!("POWER", "ABLE"), concat!("SIM", "CTL: &[")] {
                        if text.contains(name) {
                            kept.push(format!("{name} in {}", path.display()));
                        }
                    }
                }
            }
        }
        assert!(tables > 0, "no file names COMMAND_PLATFORMS: read nothing");
        assert!(kept.is_empty(), "lists kept beside the tables: {kept:?}");
    }
}
