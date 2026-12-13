use super::*;

pub(super) fn finish_port(
    port: u16,
    consent: bool,
    mut acted: bool,
    mut problems: Vec<String>,
) -> Result<(), DownError> {
    // Sessions started outside `smix runner up`, narrowed to whoever
    // actually holds this port. Not ours to end on our own say-so.
    match decide_unrecorded(unrecorded_sessions_on(port), consent) {
        Unrecorded::None => {}
        Unrecorded::Taken(pids) => {
            for pid in pids {
                println!("stopping unrecorded runner session on port {port}: pid={pid}");
                match signal(pid, "-INT") {
                    Ok(()) => acted = true,
                    Err(e) => problems.push(format!(
                        "unrecorded runner session on port {port} was not stopped: {e}"
                    )),
                }
            }
        }
        Unrecorded::Reported(pids) => {
            return Err(DownError::Refused(unrecorded_refusal(port, &pids)));
        }
    }

    if acted {
        let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(15));
        loop {
            let look = deadline.look();
            // health-not-a-decider: waits for the port to go quiet after a
            // teardown. A session that is gone is the point here.
            if !health_ok(port) || deadline.passed_by(look) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    // closed is a refused connection: a port that only says nothing is not
    let port_said = port_after_teardown(port, &read_health(port)).map_err(|p| problems.push(p));
    finish_problems(problems)?;
    if let Ok(said) = port_said {
        println!("{said}");
    }
    Ok(())
}
