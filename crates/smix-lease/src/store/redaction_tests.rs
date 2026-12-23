use super::redacted;

#[test]
fn a_ledger_keeps_no_secret_a_command_line_carried() {
    assert_eq!(
        redacted("smix run --env QA_EMAIL=a@b.jp --env QA_PASSWORD=hunter2 flow.yaml"),
        "smix run --env QA_EMAIL=… --env QA_PASSWORD=… flow.yaml"
    );
    assert_eq!(
        redacted("smix sim boot --device qip --unlock-pin 1234 --wait-ms 600000"),
        "smix sim boot --device qip --unlock-pin … --wait-ms 600000"
    );
    assert_eq!(redacted("smix run --env=K=v x"), "smix run --env=K=… x");
    assert_eq!(
        redacted("smix tap --device x text:Env"),
        "smix tap --device x text:Env"
    );
    assert_eq!(
        redacted("smix sim launch com.x --device d --child-env API_TOKEN=t0k --child-env=B=2"),
        "smix sim launch com.x --device d --child-env API_TOKEN=… --child-env=B=…"
    );
    assert_eq!(
        redacted("smix fill id:pw --text hunter2 --reads=hunter2 --text-env QA_PW --device d"),
        "smix fill id:pw --text … --reads=… --text-env QA_PW --device d"
    );
    // on a selector verb `--text` names what is tapped, not a secret
    assert_eq!(
        redacted("smix tap --text OK --device d"),
        "smix tap --text OK --device d"
    );
}

#[test]
fn a_ledger_an_older_smix_wrote_is_rewritten_without_the_secret() {
    let root = tempfile::Builder::new()
        .prefix("smix-scrub-")
        .tempdir()
        .unwrap();
    let dir = super::LeaseDir::at(root.path());
    let old = r#"{"deviceId":"emulator-6590","holder":{"pid":1,"startedAt":"x",
            "cmd":"smix run --env QA_PASSWORD=hunter2 f.yaml"},"acquiredAt":"a","heartbeatAt":"a",
            "resources":[{"kind":"androidRunner","serial":"emulator-6590","port":1,
            "proc":{"pid":2,"startedAt":"y","cmd":"smix run --env QA_PASSWORD=hunter2 f.yaml"}}]}"#;
    let path = super::lease_path(&dir, "emulator-6590").unwrap();
    std::fs::write(&path, old).unwrap();
    let lease = super::read(&dir, "emulator-6590").unwrap().unwrap();
    let on_disk = std::fs::read_to_string(&path).unwrap();
    // what the caller reads is the holder as recorded
    assert_eq!(lease.holder.pid, 1);
    assert_eq!(lease.resources.len(), 1);
    assert!(!on_disk.contains("hunter2"), "{on_disk}");
    assert_eq!(on_disk.matches("QA_PASSWORD=…").count(), 2, "{on_disk}");
}

#[test]
fn a_value_with_spaces_is_left_out_whole() {
    let line = |args: &[&str]| crate::holder::redacted_args(args.iter().copied());
    let boot = ["smix", "sim", "boot", "--unlock-pin", " abc XYZ ", "--cold"];
    assert_eq!(line(&boot), "smix sim boot --unlock-pin … --cold");
    assert_eq!(
        line(&["smix", "sim", "boot", "--unlock-pin=abc XYZ"]),
        "smix sim boot --unlock-pin=…"
    );
    assert_eq!(
        line(&["smix", "run", "--env", "PW=a b c", "x.yaml"]),
        "smix run --env PW=… x.yaml"
    );
    let script = "smix lease acquire qa; smix sim boot --unlock-pin 'abc XYZ'";
    assert_eq!(
        line(&["sh", "-c", script]),
        "sh -c smix lease acquire qa; smix sim boot --unlock-pin …"
    );
    // a longer flag before it, and an argument that begins with a flag
    let script = "smix fill id:u --text-env QA_USER; smix fill id:p --text 'abc XYZ'";
    assert_eq!(
        line(&["sh", "-c", script]),
        "sh -c smix fill id:u --text-env QA_USER; smix fill id:p --text …"
    );
    assert_eq!(
        line(&["su", "--command=smix sim boot --unlock-pin 'abc XYZ'"]),
        "su --command=smix sim boot --unlock-pin …"
    );
    // a ledger's line is redacted again as it is written
    assert_eq!(super::redacted(&line(&boot)), line(&boot));
}

/// The process table is where the line comes from, and it still has the
/// arguments apart.
#[test]
fn a_live_process_s_line_holds_no_word_of_the_value() {
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "read held; true", "--unlock-pin", "abc XYZ 09"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let line = (0..200)
        .find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let cmd = crate::holder::identify_checked(child.id()).unwrap()?.cmd;
            cmd.contains("--unlock-pin").then_some(cmd)
        })
        .expect("the child shows its arguments");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(line.ends_with("--unlock-pin …"), "{line}");
}
