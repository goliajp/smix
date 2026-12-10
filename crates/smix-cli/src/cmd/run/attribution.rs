//! What is kept about each attempt of a flow: the record `smix diagnostic dump` reads, and the crash reports that appeared while it ran.

// Persist per-flow attempts so `smix diagnostic dump`
// (later, separate process) can render the attribution.
// Wire type doesn't implement the trait; convert to local
// shape here (thin adapter).
pub(super) fn record_attempts(flow_name: String, attempts: &[smix_runner_wire::FlowAttempt]) {
    struct AttemptView<'a>(&'a smix_runner_wire::FlowAttempt);
    impl<'a> smix_store::telemetry::FlowAttemptShape for AttemptView<'a> {
        fn attempt_index(&self) -> u32 {
            self.0.attempt_index
        }
        fn status(&self) -> &str {
            &self.0.status
        }
        fn error_class(&self) -> Option<&str> {
            self.0.error_class.as_deref()
        }
        fn ips_generated(&self) -> Option<&str> {
            self.0.ips_generated.as_deref()
        }
        fn wall_ms(&self) -> u64 {
            self.0.wall_ms
        }
    }
    let views: Vec<AttemptView> = attempts.iter().map(AttemptView).collect();
    smix_store::telemetry::record_flow_attempts(&flow_name, &views);
}

/// Snapshot the current set of `.ips` filenames under
/// `~/Library/Logs/DiagnosticReports/` matching the target bundle id
/// (or every `.ips` entry when `bundle_id` is None).
/// Used before / after each flow attempt so retry attribution can
/// diff the sets and attribute any new `.ips` to the attempt that
/// generated it.
///
/// Best-effort: returns empty on unreadable directory. Cost per call:
/// a single readdir + up to ~30 filename comparisons on a typical
/// developer machine.
pub(super) fn ips_snapshot(bundle_id: Option<&str>) -> std::collections::HashSet<String> {
    let mut set: std::collections::HashSet<String> = Default::default();
    let Some(home) = std::env::var_os("HOME") else {
        return set;
    };
    let dir = std::path::PathBuf::from(home).join("Library/Logs/DiagnosticReports");
    let Ok(read_dir) = std::fs::read_dir(&dir) else {
        return set;
    };
    // Match logic: when `bundle_id` is set, look for the last
    // component after the final `.` — bundle-id-shaped names
    // (com.foo.bar) match against the .ips filename prefix in
    // heuristic-match mode. When None, include EVERY `.ips` file:
    // callers use this snapshot as a before/after diff around a flow
    // run, so time-bounding does the relevance filtering — any crash
    // report that appears during the flow window is a candidate
    // regardless of process name.
    let bundle_leaf = bundle_id
        .and_then(|b| b.rsplit('.').next())
        .map(|s| s.to_lowercase());
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".ips") {
            continue;
        }
        let interesting = match &bundle_leaf {
            Some(leaf) => name.contains(leaf),
            None => true,
        };
        if interesting {
            set.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    set
}
