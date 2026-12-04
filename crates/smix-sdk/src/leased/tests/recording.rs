use super::*;

/// Acquire, then put a plain file where the ledger directory was, so
/// the next ledger write fails.
async fn start_with_a_ledger_that_cannot_be_written(dev: &Recorder) -> String {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let root = tmp.path().join("leases");
    std::fs::create_dir_all(&root).expect("mkdir");
    let ex = executor(true);
    let leased = Leased::acquire(dev, &LeaseDir::at(&root), "UDID-RECFAIL", &ex).expect("granted");
    std::fs::remove_dir_all(&root).expect("rm leases");
    std::fs::write(&root, b"not a directory").expect("plain file");
    match leased.start_recording(Path::new("/tmp/run.mov")).await {
        Ok(()) => panic!("a recording that could not be recorded reported Ok"),
        Err(e) => e.to_string(),
    }
}

#[tokio::test]
async fn a_recording_that_would_not_stop_is_not_said_to_have_stopped() {
    let dev = Recorder::whose_stop_fails();
    let text = start_with_a_ledger_that_cannot_be_written(&dev).await;
    assert_eq!(dev.stop_count(), 1, "the recording was asked to stop");
    assert!(
        !text.contains("stopped it again"),
        "claims a stop that failed: {text}"
    );
    assert!(
        text.contains("recorder would not stop"),
        "the stop error: {text}"
    );
    assert!(text.contains("UDID-RECFAIL"), "the ledger error: {text}");
}

#[tokio::test]
async fn a_recording_that_stopped_says_so() {
    let dev = Recorder::new();
    let text = start_with_a_ledger_that_cannot_be_written(&dev).await;
    assert!(text.contains("stopped it again"), "{text}");
}

#[tokio::test]
async fn stopping_a_recording_drops_its_row() {
    let tmp = tempfile::tempdir().expect("tmpdir");
    let dev = Recorder::new();
    let ex = executor(true);
    let leased =
        Leased::acquire(&dev, &LeaseDir::at(tmp.path()), "UDID-REC2", &ex).expect("granted");
    leased
        .start_recording(Path::new("/tmp/run.mov"))
        .await
        .expect("start");
    leased.stop_recording().await.expect("stop");
    assert_eq!(dev.stop_count(), 1);
    assert!(
        store::read(&LeaseDir::at(tmp.path()), "UDID-REC2")
            .expect("read")
            .is_none(),
        "nothing is left owed once the recording is stopped"
    );
}
