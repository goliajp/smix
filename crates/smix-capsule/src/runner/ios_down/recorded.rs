use super::*;
use smix_lease::Resource;

pub(super) fn stop_recorded_runner(
    targets: &DownTargets<'_>,
    original: &RecordedRunner,
    problems: &mut Vec<String>,
) -> Result<bool, DownError> {
    let st = &original.state;
    let authorize = || targets.authorize_runner(original);
    authorize()?;
    let [_, supervisor] = crate::runner_state::runner_rows(&original.lease);
    // the supervisor can call down itself during a cycle
    if let Some(Resource::Supervisor { proc }) = supervisor
        && proc.pid != std::process::id()
        && let Some(cmd) = pid_command(proc.pid)?
        && (cmd.contains("smix") || cmd.contains("supervise"))
    {
        stop_supervisor(proc, &authorize, problems)?;
    }
    let acted = stop_runner_process(original, &authorize)?;
    let prior_problems = problems.len();
    let forwards = stop_forward_rows(
        targets.leases,
        &st.udid,
        &original.lease,
        original.lease.known_resources(),
        |port| {
            let allowed = targets.authorize_forward(&st.udid, port)?;
            if allowed {
                targets.runner_still_recorded(original)?;
            }
            Ok(allowed)
        },
    );
    report_forward_stop(forwards, problems);
    if !targets.refused.get() && problems.len() == prior_problems {
        authorize()?;
        if let Err(e) = forget_runner_lease(targets.leases, original) {
            problems.push(e);
        }
    }
    Ok(acted)
}

fn stop_runner_process(
    original: &RecordedRunner,
    authorize: &impl Fn() -> Result<(), DownError>,
) -> Result<bool, DownError> {
    let st = &original.state;
    let acted = match pid_command(st.pid)? {
        Some(cmd) if cmd.contains("xcodebuild") => {
            println!("stopping runner: pid={} udid={}", st.pid, st.udid);
            crate::runner_stop::stop_guarded(
                &original.proc,
                std::time::Duration::from_secs(30),
                authorize,
            )?
        }
        Some(other) => {
            eprintln!(
                "stale handle: pid {} is now {:?} (not xcodebuild) — dropping state without killing",
                st.pid, other
            );
            false
        }
        None => {
            println!("runner pid {} already gone — dropping stale handle", st.pid);
            false
        }
    };
    Ok(acted)
}
