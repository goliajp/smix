use super::unrecorded::{PortSessions, sessions_left, still_serves, unrecorded_sessions_on};
use super::*;

/// What a port's teardown reads of the machine, and how it signals.
pub(super) struct PortProbes<'a> {
    pub(super) survey: &'a dyn Fn(u16) -> PortSessions,
    pub(super) health_ok: &'a dyn Fn(u16) -> bool,
    pub(super) read_health: &'a dyn Fn(u16) -> HealthRead,
    pub(super) signal: &'a mut dyn FnMut(u32, &str) -> Result<(), String>,
}

impl<'a> PortProbes<'a> {
    pub(super) fn live(signal: &'a mut dyn FnMut(u32, &str) -> Result<(), String>) -> Self {
        PortProbes {
            survey: &unrecorded_sessions_on,
            health_ok: &health_ok,
            read_health: &read_health,
            signal,
        }
    }
}

pub(super) fn finish_port(
    port: u16,
    consent: bool,
    recorded: bool,
    acted: bool,
    mut problems: Vec<String>,
    probes: &mut PortProbes<'_>,
) -> Result<(), DownError> {
    // Sessions started outside `smix runner up`, narrowed to whoever
    // actually holds this port. Not ours to end on our own say-so.
    let left = sessions_left(recorded, || (probes.survey)(port));
    let decided = decide_unrecorded(left.sessions, consent);
    let device = left.device.as_deref();
    let acted = end_unrecorded(
        port,
        device,
        decided,
        acted,
        &mut problems,
        &mut probes.signal,
    )?;

    if acted {
        let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(15));
        loop {
            let look = deadline.look();
            // health-not-a-decider: waits for the port to go quiet after a
            // teardown. A session that is gone is the point here.
            if !(probes.health_ok)(port) || deadline.passed_by(look) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    // closed is a refused connection: a port that only says nothing is not
    let port_said = port_after_teardown(port, &(probes.read_health)(port))
        .map_err(|p| problems.push(still_serves(port, recorded, &left.not_asked, p)));
    finish_problems(problems)?;
    if let Ok(said) = port_said {
        println!("{said}");
    }
    Ok(())
}
