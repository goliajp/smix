use super::*;

const PHONE: &str = "FAKEPHONE01";

/// A directory of flow files, each `body` under a header of its own.
fn flows(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp dir");
    for (name, body) in files {
        let yaml = format!("appId: com.example.app\n---\n{body}\n");
        std::fs::write(dir.path().join(name), yaml).expect("a flow file");
    }
    dir
}

/// `file step N: what` for every step found in `main.yaml`.
fn found(files: &[(&str, &str)], platform: Platform) -> Vec<String> {
    let dir = flows(files);
    let main = dir.path().join("main.yaml");
    parse_flow_file(&main).expect("the flow parses");
    needed_by(&main, platform)
        .into_iter()
        .map(|n| {
            let name = n.file.file_name().expect("a file").to_string_lossy();
            format!("{name} {}: {}", n.step, n.said)
        })
        .collect()
}

#[test]
fn each_step_that_needs_the_opt_in_is_found_and_nothing_else() {
    let body = "- launchApp: { clearState: true }\n\
                - launchApp: { clearState: true, clearKeychain: true }\n\
                - clearState\n\
                - clearKeychain\n\
                - clearAppData\n\
                - clearUserDefaults: { keys: [k] }\n\
                - resetAppData: example://reset\n\
                - setClipboard: x\n\
                - pasteText: x\n\
                - copyTextFrom: { id: a }\n\
                - setLocation: { latitude: 1, longitude: 2 }\n\
                - clearLocation\n\
                - travel: { points: [{ latitude: 1, longitude: 2 }, { latitude: 3, longitude: 4 }] }\n\
                - addMedia: a.png\n\
                - launchApp\n\
                - launchApp: { stopApp: false, clearState: true }\n\
                - setPermissions: { camera: unset }\n\
                - pasteText\n\
                - openLink: example://x\n\
                - stopApp\n\
                - tapOn: OK";
    let found = found(&[("main.yaml", body)], Platform::Android);
    assert_eq!(found.len(), 14, "{found:#?}");
    for (i, line) in found.iter().enumerate() {
        assert!(
            line.starts_with(&format!("main.yaml {}:", i + 1)),
            "{found:#?}"
        );
    }
    assert!(found[1].ends_with("launchApp with clearState and clearKeychain"));
}

#[test]
fn blocks_and_files_that_will_run_are_read_through() {
    let main = "- runFlow: child.yaml\n\
                - repeat: { times: 2, commands: [tapOn: A, clearState] }\n\
                - retry: { maxRetries: 1, commands: [clearState] }\n\
                - runFlow: { commands: [clearState] }\n\
                - runFlow: { when: { platform: Android }, commands: [clearState] }\n\
                - runFlow: { when: { true: 'true' }, file: child.yaml }\n\
                - repeat: { times: 1, commands: [runFlow: child.yaml] }\n\
                - clearState";
    let files = [
        ("main.yaml", main),
        ("child.yaml", "- tapOn: A\n- clearState"),
    ];
    assert_eq!(
        found(&files, Platform::Android),
        [
            "child.yaml 2: clearState",
            "main.yaml 2.2: clearState",
            "main.yaml 3.1: clearState",
            "main.yaml 4.1: clearState",
            "main.yaml 5.1: clearState",
            "child.yaml 2: clearState",
            "child.yaml 2: clearState",
            "main.yaml 8: clearState",
        ]
    );
    // the block for the other platform does not run here
    assert_eq!(found(&files, Platform::Ios).len(), 7);
}

#[test]
fn what_only_the_run_can_decide_is_left_to_the_step() {
    let main = "- runFlow: { when: { visible: Reset }, commands: [clearState] }\n\
                - runFlow: { when: { notVisible: Home }, file: child.yaml }\n\
                - runFlow: { when: { true: '${CLEAN}' }, commands: [clearState] }\n\
                - repeat: { while: { visible: Next }, commands: [clearState] }\n\
                - repeat: { times: 0, commands: [clearState] }";
    let files = [("main.yaml", main), ("child.yaml", "- clearState")];
    assert_eq!(found(&files, Platform::Android), Vec::<String>::new());
}

#[test]
fn the_refusal_names_every_step_and_the_command_once() {
    let dir = flows(&[("main.yaml", "- clearState\n- tapOn: A\n- clearKeychain")]);
    let needs = needed_by(&dir.path().join("main.yaml"), Platform::Android);
    assert!(judge(PHONE, &needs, |_| Consent::Given).is_ok());
    assert!(judge(PHONE, &[], |_| unreachable!("nothing needs it")).is_ok());

    let said = judge(PHONE, &needs, |_| Consent::Missing)
        .expect_err("no opt-in")
        .to_string();
    let grant = format!("smix sim allow-destructive --device {PHONE}");
    assert_eq!(said.matches(&grant).count(), 1, "{said}");
    for step in ["main.yaml step 1: clearState", "main.yaml step 3: clearK"] {
        assert_eq!(said.matches(step).count(), 1, "{step}: {said}");
    }
    let unread = judge(PHONE, &needs, |_| Consent::Unread("torn".into())).expect_err("unread");
    assert!(
        matches!(unread, DeviceControlError::OptInUnread { .. }),
        "{unread}"
    );
}
