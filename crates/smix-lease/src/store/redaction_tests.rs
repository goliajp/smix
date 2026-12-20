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
