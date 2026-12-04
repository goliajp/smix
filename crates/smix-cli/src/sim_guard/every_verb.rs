#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::Cli;
    use crate::DeviceKindArg;
    use crate::SimAction;
    use crate::accessibility_cmd;
    use crate::app_data_cmd;
    use crate::appearance_cmd;
    use crate::budget_cmd;
    use crate::keyboard_cmd;
    use crate::locale_cmd;
    use crate::lock_cmd;
    use crate::navigation_cmd;
    use crate::notification_cmd;
    use crate::orientation_cmd;
    use crate::permission_cmd;
    use crate::push_cmd;
    use crate::settings_cmd;
    use crate::sim_create;
    use crate::sim_log;
    use crate::sim_split;
    use crate::terminate_cmd;

    /// Every `smix sim` verb, one of each, for the reconciliations below.
    ///
    /// Hand-written and therefore the kind of copy that goes stale — so
    /// the test underneath it checks the list against the command tree
    /// clap builds from the enum itself. A verb that leaves this list
    /// takes its reconciliation with it, silently, which is exactly the
    /// failure the reconciliation exists to catch.
    fn every_sim_action() -> Vec<(&'static str, SimAction)> {
        let d = String::new;
        vec![
            (
                "list",
                SimAction::List {
                    json: false,
                    registered: false,
                },
            ),
            (
                "register",
                SimAction::Register {
                    alias: d(),
                    udid: d(),
                    locale: None,
                    runner_port: None,
                    kind: DeviceKindArg::Simulator,
                    name: None,
                    avd: None,
                },
            ),
            (
                "resolve",
                SimAction::Resolve {
                    device: d(),
                    json: false,
                },
            ),
            (
                "migrate",
                SimAction::Migrate {
                    dry_run: false,
                    from: Vec::new(),
                },
            ),
            ("unregister", SimAction::Unregister { alias: d() }),
            (
                "allow-destructive",
                SimAction::AllowDestructive { device: d() },
            ),
            (
                "boot",
                SimAction::Boot {
                    device: d(),
                    cold: false,
                    no_window: false,
                    window: false,
                    wait: 0,
                    unlock_pin: None,
                },
            ),
            ("shutdown", SimAction::Shutdown { device: d() }),
            ("erase", SimAction::Erase { device: d() }),
            ("repair", SimAction::Repair { device: d() }),
            (
                "screenshot",
                SimAction::Screenshot {
                    device: d(),
                    out: std::path::PathBuf::new(),
                    runner_port: None,
                },
            ),
            (
                "posture",
                SimAction::Posture {
                    device: d(),
                    posture: smix_simctl::posture::Posture::Open,
                },
            ),
            (
                "launch",
                SimAction::Launch {
                    device: d(),
                    bundle_id: d(),
                    child_env: Vec::new(),
                    launch_args: Vec::new(),
                },
            ),
            (
                "terminate",
                SimAction::Terminate(terminate_cmd::TerminateArgs {
                    device: d(),
                    bundle_id: d(),
                    reclaim: false,
                }),
            ),
            (
                "install",
                SimAction::Install {
                    device: d(),
                    app_path: std::path::PathBuf::new(),
                },
            ),
            (
                "uninstall",
                SimAction::Uninstall {
                    device: d(),
                    bundle_id: d(),
                },
            ),
            (
                "clear-data",
                SimAction::ClearData(app_data_cmd::ClearDataArgs {
                    device: d(),
                    bundle_id: d(),
                }),
            ),
            (
                "openurl",
                SimAction::Openurl {
                    device: d(),
                    url: d(),
                },
            ),
            (
                "appearance",
                SimAction::Appearance(appearance_cmd::AppearanceArgs {
                    device: d(),
                    mode: smix_simctl::Appearance::Light,
                }),
            ),
            (
                "accessibility",
                SimAction::Accessibility(accessibility_cmd::AccessibilityArgs {
                    device: d(),
                    screen_reader: None,
                    switch_control: None,
                    reduce_motion: None,
                    reduce_transparency: None,
                    bold_text: None,
                    increase_contrast: None,
                    text_size: None,
                    json: false,
                }),
            ),
            (
                "settings",
                SimAction::Settings(settings_cmd::SettingsArgs {
                    device: Some(d()),
                    set: Vec::new(),
                    app: None,
                    relaunch: false,
                    default: false,
                    list: false,
                    json: false,
                }),
            ),
            (
                "create",
                SimAction::Create(sim_create::CreateArgs {
                    ios: false,
                    android: true,
                    image: Some(d()),
                    profile: d(),
                    runtime: None,
                    name: d(),
                }),
            ),
            ("delete", SimAction::Delete { device: d() }),
            (
                "log",
                SimAction::Log(sim_log::LogArgs {
                    device: d(),
                    app: None,
                    since: None,
                    grep: None,
                    level: None,
                    follow: false,
                    timeout: None,
                }),
            ),
            (
                "split",
                SimAction::Split(sim_split::SplitArgs {
                    device: d(),
                    primary: None,
                    secondary: None,
                    ratio: None,
                    exit: true,
                    keep: None,
                }),
            ),
            (
                "navigation",
                SimAction::Navigation(navigation_cmd::NavigationArgs {
                    device: d(),
                    mode: None,
                }),
            ),
            (
                "orientation",
                SimAction::Orientation(orientation_cmd::OrientationArgs {
                    device: d(),
                    orientation: smix_driver::Orientation::Portrait,
                    port: None,
                }),
            ),
            ("keychain-reset", SimAction::KeychainReset { device: d() }),
            (
                "budget",
                SimAction::Budget(budget_cmd::BudgetArgs {
                    need: Vec::new(),
                    device: None,
                    wait: 0,
                }),
            ),
            (
                "locale",
                SimAction::Locale(locale_cmd::LocaleArgs {
                    device: d(),
                    lang: d(),
                    reboot: false,
                }),
            ),
            (
                "push",
                SimAction::Push(push_cmd::PushArgs {
                    device: d(),
                    bundle: d(),
                    payload: d(),
                }),
            ),
            ("lock", SimAction::Lock(lock_cmd::LockArgs { device: d() })),
            (
                "notification",
                SimAction::Notification(notification_cmd::NotificationArgs {
                    action: notification_cmd::NotificationAction::List {
                        device: d(),
                        bundle: d(),
                        json: false,
                    },
                }),
            ),
            (
                "keyboard",
                SimAction::Keyboard(keyboard_cmd::KeyboardArgs {
                    device: d(),
                    keys: vec![],
                    full_access: None,
                    reboot: false,
                }),
            ),
            (
                "exec",
                SimAction::Exec {
                    device: d(),
                    verb: d(),
                    args: Vec::new(),
                },
            ),
            (
                "reverse",
                SimAction::Reverse {
                    device: d(),
                    port: 0,
                    to: None,
                    remove: false,
                },
            ),
            ("wake", SimAction::Wake { device: d() }),
            (
                "stay-awake",
                SimAction::StayAwake {
                    device: d(),
                    state: false,
                },
            ),
            (
                "permission",
                SimAction::Permission(permission_cmd::PermissionArgs {
                    device: d(),
                    bundle_id: d(),
                    permission: d(),
                    action: Some(smix_sdk::PermissionAction::Grant),
                }),
            ),
            (
                "frontmost",
                SimAction::Frontmost {
                    device: d(),
                    json: false,
                },
            ),
            (
                "crashes",
                SimAction::Crashes {
                    device: d(),
                    app: None,
                    json: false,
                },
            ),
        ]
    }

    /// One verb out of the list above, by the name clap knows it by.
    fn sim_verb(want: &str) -> SimAction {
        every_sim_action()
            .into_iter()
            .find(|(n, _)| *n == want)
            .map(|(_, a)| a)
            .unwrap_or_else(|| panic!("no `smix sim {want}`"))
    }

    /// The kinds of device a verb reaches. Panics for the verbs that
    /// take no device, which the callers below never ask about.
    fn verb_kinds(action: &SimAction) -> Vec<smix_simctl::registry::DeviceKind> {
        sim_verb_supports(action)
            .expect("this verb acts on a device")
            .to_vec()
    }

    /// The list above names every `sim` subcommand and no others.
    ///
    /// Read off the clap tree, which is generated from the enum, so the
    /// two cannot drift: adding a verb and forgetting to list it here
    /// fails, and so does listing one that no longer exists.
    #[test]
    fn the_enumeration_of_sim_verbs_matches_the_command_tree() {
        use clap::CommandFactory;
        use std::collections::BTreeSet;

        let cmd = Cli::command();
        let sim = cmd
            .get_subcommands()
            .find(|c| c.get_name() == "sim")
            .expect("smix sim exists");
        let from_clap: BTreeSet<&str> =
            sim.get_subcommands().map(clap::Command::get_name).collect();
        let listed: BTreeSet<&str> = every_sim_action().iter().map(|(n, _)| *n).collect();
        assert_eq!(
            listed, from_clap,
            "the hand-written verb list and the command tree disagree"
        );
    }

    /// A verb the platform table answers for supports exactly what the
    /// table says works — not a kind more, not a kind less.
    ///
    /// The CLI used to keep its own list of which devices each verb
    /// reached, and by 10.2 the two had drifted in five places, every
    /// one of them the CLI refusing something the backend carries out:
    /// `launch`, `terminate` and `openurl` were simulator-only while
    /// `AndroidDeviceControl` ran all three through `am`; `install`
    /// excluded a physical iPhone whose `DevicectlClient::install` had
    /// been wired since 10.2; `keychain-reset` claimed a phone the table
    /// refuses. A consumer met the first of those and read its refusal
    /// as a report that something had broken.
    ///
    /// Equality rather than containment: a CLI that claimed a kind the
    /// table refuses would reach a backend with nothing behind it.
    #[test]
    fn a_verb_the_table_answers_for_supports_exactly_what_the_table_says() {
        use smix_sdk::device_control::{Availability, availability};
        use smix_simctl::registry::DeviceKind;

        let mut reconciled = 0;
        for (name, action) in every_sim_action() {
            let Some(table_action) = table_action_of(&action) else {
                continue;
            };
            reconciled += 1;
            let claimed = sim_verb_supports(&action)
                .unwrap_or_else(|| panic!("{name} names a table row but takes no device"));
            // Both sides in `DeviceKind::ALL` order, so the comparison
            // is about membership and never about the order a list was
            // written in.
            let supported: Vec<_> = DeviceKind::ALL
                .iter()
                .copied()
                .filter(|k| claimed.contains(k))
                .collect();
            let works: Vec<_> = DeviceKind::ALL
                .iter()
                .copied()
                .filter(|k| availability(table_action, *k) == Some(Availability::Works))
                .collect();
            assert_eq!(
                supported, works,
                "`smix sim {name}` and the platform table disagree about {table_action}"
            );
        }
        // Exact, so that a verb quietly dropping out of the table's
        // answer shows up here rather than in a consumer's refusal.
        assert_eq!(
            reconciled, 14,
            "the number of verbs answered by the platform table changed"
        );
    }

    /// The four the consumer round found refused while the backend
    /// carried them out.
    #[test]
    fn the_verbs_the_backend_carries_out_are_not_refused() {
        use smix_simctl::registry::DeviceKind::{Emulator, PhysicalAndroid, PhysicalIos};

        for verb in ["launch", "openurl"] {
            let kinds = verb_kinds(&sim_verb(verb));
            for kind in [Emulator, PhysicalAndroid, PhysicalIos] {
                assert!(
                    kinds.contains(&kind),
                    "`smix sim {verb}` refuses {kind:?} and the backend does it: {kinds:?}"
                );
            }
        }

        let terminate = verb_kinds(&sim_verb("terminate"));
        for kind in [Emulator, PhysicalAndroid] {
            assert!(
                terminate.contains(&kind),
                "terminate refuses {kind:?} and `am force-stop` does it: {terminate:?}"
            );
        }
        assert!(
            !terminate.contains(&PhysicalIos),
            "devicectl stops by pid and cannot find one from a bundle id: {terminate:?}"
        );

        assert!(
            verb_kinds(&sim_verb("install")).contains(&PhysicalIos),
            "install refuses a registered iPhone, and DevicectlClient::install is wired"
        );
    }

    /// A verb with no row in the platform table refuses in its own
    /// words.
    ///
    /// The sentence these used to share said the command runs through
    /// simctl. True of the six that do; false of every verb that does
    /// not, and it was the false half a consumer read.
    #[test]
    fn a_verb_the_table_cannot_answer_for_refuses_without_claiming_simctl() {
        for verb in ["erase", "keyboard", "exec"] {
            let action = sim_verb(verb);
            assert!(
                table_action_of(&action).is_none(),
                "{verb} has a table row now — reconcile it instead"
            );
            let said = refusal_for(
                &action,
                "emulator-5554",
                smix_simctl::registry::DeviceKind::Emulator,
            );
            assert!(
                !said.contains("runs through simctl"),
                "`smix sim {verb}` still claims simctl: {said}"
            );
            assert!(
                said.contains("iOS Simulator"),
                "`smix sim {verb}` does not say where it does work: {said}"
            );
            assert!(
                !said.contains("Android lifecycle goes through adb"),
                "a refusal carrying advice about another verb entirely: {said}"
            );
        }
    }
}
