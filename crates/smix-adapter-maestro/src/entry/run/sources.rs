use super::*;

/// Start every `--log-file` tail and the `--app-log` program, each feeding
/// `tail`. The handles are given to [`stop_sources`] when the run ends.
pub(super) async fn start_sources(
    args: &FlowArgs,
    bundle_id: &str,
    tail: &smix_metro_log::MetroLogTail,
    gate: &PhoneGate,
) -> Vec<smix_metro_log::SubscriberHandle> {
    let mut sources: Vec<smix_metro_log::SubscriberHandle> = args
        .log_files
        .iter()
        .map(|path| smix_metro_log::FileTailSubscriber::start(path.clone(), tail.clone()))
        .collect();
    if !args.app_log {
        return sources;
    }
    let Some(device) = args.udid.as_deref() else {
        eprintln!("WARN: --app-log needs --device to know whose log to read");
        return sources;
    };
    match crate::app_log::for_app(args.platform, device, bundle_id).await {
        // the run ends at its first step, which says so
        _ if gate.ask().is_err() => {}
        Ok(Some((program, cmd_args))) => sources.push(smix_metro_log::ProcessSubscriber::start(
            program,
            cmd_args,
            tail.clone(),
        )),
        Err(e) => eprintln!("WARN: --app-log: {e}"),
        Ok(None) => eprintln!(
            "WARN: --app-log: {bundle_id} is not installed on {device}, so it has no log to read"
        ),
    }
    sources
}

/// Stop each source and wait for it: a log program is killed and reaped
/// before this returns. A file tail ends in the middle of an open or a
/// read, so a path that blocks in either does not hold the run.
pub(super) async fn stop_sources(sources: Vec<smix_metro_log::SubscriberHandle>) {
    for source in sources {
        source.join().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// How long a stop of the sources may take before it counts as hung.
    const HUNG_AFTER: Duration = Duration::from_secs(5);

    fn stat(pid: u32) -> String {
        let out = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .expect("ps runs");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[tokio::test]
    async fn a_log_program_is_gone_when_stop_sources_returns() {
        assert!(!stat(std::process::id()).is_empty(), "probe blind");
        let tail = smix_metro_log::MetroLogTail::new();
        let source = smix_metro_log::ProcessSubscriber::start(
            "/bin/sh".into(),
            vec!["-c".into(), "echo $$; exec sleep 30".into()],
            tail.clone(),
        );
        let began = std::time::Instant::now();
        let pid: u32 = loop {
            if let Some(first) = tail.snapshot().first() {
                break first.message.parse().expect("the first line is a pid");
            }
            assert!(began.elapsed() < HUNG_AFTER, "no pid printed");
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        let before = stat(pid);
        assert!(!before.is_empty() && !before.starts_with('Z'), "`{before}`");
        stop_sources(vec![source]).await;
        assert_eq!(stat(pid), "", "the first read after stop_sources returned");
    }

    #[tokio::test]
    async fn a_tail_whose_open_blocks_does_not_hold_stop_sources() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fifo = dir.path().join("log.fifo");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo runs");
        assert!(made.success(), "mkfifo: {made}");
        let source = smix_metro_log::FileTailSubscriber::start(
            fifo.clone(),
            smix_metro_log::MetroLogTail::new(),
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
        let stopped = tokio::time::timeout(HUNG_AFTER, stop_sources(vec![source])).await;

        // a writer's open returns only once a reader is in its own: it says
        // the tail was blocked there, and lets that open go, which the
        // runtime would wait for when it drops
        let (opened, writer) = std::sync::mpsc::channel();
        std::thread::spawn(move || opened.send(std::fs::File::options().write(true).open(fifo)));
        writer
            .recv_timeout(HUNG_AFTER)
            .expect("the tail was in the fifo's open")
            .expect("the fifo opens for writing");
        assert!(stopped.is_ok(), "stop_sources waited for the fifo's writer");
    }
}
