use super::*;

/// [`RealBringUp`] with the port forwarder's program said: on a phone it
/// is run as `<program> runner forward --device <udid> --device-port
/// <port>` in place of this executable. Everything else is the real
/// bring-up, so a failed one can be watched without a phone.
pub struct BringUpForwardingThrough<'a>(pub &'a Path);

impl BringUpAttempter for BringUpForwardingThrough<'_> {
    #[allow(
        clippy::too_many_arguments,
        reason = "The real attempt implements the same injectable launch interface"
    )]
    fn attempt(
        &mut self,
        ledger: &smix_lease::store::LeaseDir,
        root: &Path,
        udid: &str,
        port: u16,
        bundle: Option<&str>,
        runner_project: Option<&Path>,
        target: RunnerTarget<'_>,
        record_enabled: bool,
        supervise: bool,
        attach: bool,
        timeout_secs: u64,
    ) -> Result<Attempt, AttemptError> {
        attempt_with_its_pipe(
            ledger,
            root,
            udid,
            port,
            bundle,
            runner_project,
            target,
            record_enabled,
            supervise,
            attach,
            timeout_secs,
            Some(self.0),
        )
    }
}
