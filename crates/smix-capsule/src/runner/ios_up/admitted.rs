use super::*;
use smix_lease::ProcIdentity;

/// One bring-up with what stands around it: a simulator smix did not boot
/// or claim is refused first ([`crate::device_fence`]), and one that came
/// up is settled afterwards. `attempter` performs the attempts; what it
/// started is given back.
#[allow(
    clippy::too_many_arguments,
    reason = "The bring-up's inputs, with the attempt implementation and the ledger said by the caller"
)]
pub(in crate::runner) fn up_admitted(
    attempter: &mut dyn BringUpAttempter,
    leases: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    bundle: Option<&str>,
    runner_project: Option<&Path>,
    opts: UpOptions,
    target: RunnerTarget<'_>,
) -> Result<Option<ProcIdentity>, UpError> {
    if matches!(target, RunnerTarget::Simulator)
        && let Some(fence) = crate::device_fence::refused(leases, udid)
    {
        return Err(UpError::Fenced(fence));
    }
    let started = up_on_with(
        attempter,
        leases,
        root,
        udid,
        port,
        bundle,
        runner_project,
        opts,
        target,
    )?;
    crate::sim_after_up::settle(target, udid);
    Ok(started)
}
