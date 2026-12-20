use crate::{A11yNode, Reading, reading_of, unread_note};

fn tree(json: &str) -> A11yNode {
    serde_json::from_str(json).expect("fixture parses")
}

const NODE: &str = r#""bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true"#;

fn window(kind: &str, package: &str, children: &str) -> String {
    format!(
        r#"{{"rawType":"android.widget.FrameLayout",{NODE},"window":{{"kind":"{kind}","package":"{package}","focused":false,"layer":0}},"children":[{children}]}}"#
    )
}

fn stack(extra: &str, windows: &[String]) -> A11yNode {
    tree(&format!(
        r#"{{"rawType":"android.view.WindowRoot",{NODE}{extra},"children":[{}]}}"#,
        windows.join(",")
    ))
}

const CLOCK: &str = r#"{"rawType":"android.widget.TextView","identifier":"clock","label":"4:47 PM","text":"4:47","bounds":{"x":42,"y":37,"w":115,"h":58},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}"#;
const INPUT: &str = r#"{"rawType":"android.widget.EditText","identifier":"compose_input","bounds":{"x":0,"y":300,"w":1080,"h":120},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}"#;

/// The tree read right after `compose_input` was found (the compose-input
/// and heading-only evidence, reduced): the status bar alone.
fn evidence() -> A11yNode {
    stack(
        r#","unreadableWindows":0"#,
        &[window("system", "com.android.systemui", CLOCK)],
    )
}

#[test]
fn the_evidence_tree_has_no_application_window() {
    let t = evidence();
    assert_eq!(t.children.len(), 1);
    assert_eq!(reading_of(&t), Reading::NoApplicationWindow);
    let note = unread_note(&t).expect("a note");
    assert!(
        note.contains("only com.android.systemui (system)"),
        "{note}"
    );
}

#[test]
fn a_window_root_with_no_window_has_no_application_window() {
    assert_eq!(
        reading_of(&stack(r#","unreadableWindows":0"#, &[])),
        Reading::NoApplicationWindow
    );
}

#[test]
fn a_window_root_whose_every_window_was_unreadable_is_not_read() {
    assert_eq!(
        reading_of(&stack(r#","unreadableWindows":2"#, &[])),
        Reading::Unreadable {
            application: None,
            all: 2
        }
    );
    assert_eq!(
        reading_of(&stack(
            r#","unreadableWindows":2,"unreadableApplicationWindows":1"#,
            &[]
        )),
        Reading::Unreadable {
            application: Some(1),
            all: 2
        }
    );
    // none of them the app's: there is no application window to read
    assert_eq!(
        reading_of(&stack(
            r#","unreadableWindows":1,"unreadableApplicationWindows":0"#,
            &[]
        )),
        Reading::NoApplicationWindow
    );
}

#[test]
fn a_tree_that_is_not_a_window_stack_is_read() {
    let ios = tree(&format!(
        r#"{{"rawType":"application","identifier":"dev.smix.fixture",{NODE},"children":[{CLOCK}]}}"#
    ));
    let probe = tree(&format!(
        r#"{{"rawType":"SemanticsRoots",{NODE},"children":[{INPUT}]}}"#
    ));
    let marked = tree(&format!(
        r#"{{"rawType":"application",{NODE},"window":{{"kind":"application","package":"dev.smix.fixture"}},"children":[{CLOCK}]}}"#
    ));
    for t in [&ios, &probe, &marked] {
        assert_eq!(
            reading_of(t),
            Reading::Read {
                application_windows: None
            }
        );
        assert_eq!(unread_note(t), None);
    }
}

#[test]
fn the_launcher_and_a_probe_merged_tree_are_read() {
    let launcher = stack(
        r#","unreadableWindows":0"#,
        &[
            window("system", "com.android.systemui", CLOCK),
            window("application", "com.google.android.apps.nexuslauncher", ""),
        ],
    );
    let accessibility = stack(
        r#","unreadableWindows":0"#,
        &[window("system", "com.android.systemui", CLOCK)],
    );
    let probe = tree(&format!(
        r#"{{"rawType":"SemanticsRoots",{NODE},"children":[{INPUT}]}}"#
    ));
    let merged = crate::beside_other_windows(accessibility, probe, Some("dev.smix.fixture"));
    for t in [&launcher, &merged] {
        assert_eq!(
            reading_of(t),
            Reading::Read {
                application_windows: Some(1)
            }
        );
    }
}

#[test]
fn an_unreadable_application_window_the_probe_replaced_leaves_it_read() {
    let probe = || {
        tree(&format!(
            r#"{{"rawType":"SemanticsRoots",{NODE},"children":[{INPUT}]}}"#
        ))
    };
    for extra in [
        r#","unreadableWindows":1,"unreadableApplicationWindows":1"#,
        r#","unreadableWindows":1"#,
    ] {
        let accessibility = stack(extra, &[window("system", "com.android.systemui", CLOCK)]);
        assert!(!reading_of(&accessibility).is_read(), "{extra}");
        let merged = crate::beside_other_windows(accessibility, probe(), Some("dev.smix.fixture"));
        assert_eq!(merged.children.len(), 2, "{extra}");
        assert_eq!(
            reading_of(&merged),
            Reading::Read {
                application_windows: Some(1)
            },
            "{extra}"
        );
        assert_eq!(unread_note(&merged), None, "{extra}");
    }
}

#[test]
fn only_an_unreadable_window_that_may_be_the_apps_leaves_it_unread() {
    let app = || window("application", "dev.smix.fixture", INPUT);
    let none_of_the_apps = stack(
        r#","unreadableWindows":1,"unreadableApplicationWindows":0"#,
        &[app()],
    );
    assert_eq!(
        reading_of(&none_of_the_apps),
        Reading::Read {
            application_windows: Some(1)
        }
    );
    let one_of_the_apps = stack(
        r#","unreadableWindows":1,"unreadableApplicationWindows":1"#,
        &[app()],
    );
    assert_eq!(
        reading_of(&one_of_the_apps),
        Reading::Unreadable {
            application: Some(1),
            all: 1
        }
    );
    let older_runner = stack(r#","unreadableWindows":2"#, &[app()]);
    assert_eq!(
        reading_of(&older_runner),
        Reading::Unreadable {
            application: None,
            all: 2
        }
    );
    let note = unread_note(&older_runner).expect("a note");
    assert!(note.contains("does not say"), "{note}");
}

#[test]
fn a_description_of_a_tree_not_read_says_so_first() {
    let d = crate::ScreenDescription {
        unread: unread_note(&evidence()),
        ..crate::ScreenDescription::default()
    };
    assert!(
        d.compact().starts_with("# no application window"),
        "{}",
        d.compact()
    );
    let json = serde_json::to_string(&d).expect("json");
    assert!(
        json.starts_with(r#"{"unread":"no application window"#),
        "{json}"
    );
}
