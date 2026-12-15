/// What became of a recording the ledger does not name.
pub(super) fn recording_left(stopped: &Result<(), String>, pid: Option<u32>) -> String {
    match stopped {
        Ok(()) => "stopped it again rather than leave one nobody finds".into(),
        Err(stop) => {
            let pid = pid.map_or_else(|| "(unknown)".into(), |p| p.to_string());
            format!("stopping it failed: {stop}; pid {pid} still writes")
        }
    }
}
