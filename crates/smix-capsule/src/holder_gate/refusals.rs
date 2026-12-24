//! The refusals for a run somebody else's process is driving.

use smix_lease::ProcIdentity;
use smix_lease::holder::{Caller, caller};

const WAIT_OR_STOP: &str = "Wait for it to finish, or say `--take-over` to stop it deliberately.";

/// The refusal text, in one place so `up` and `down` say the same thing.
pub fn android_refusal(serial: &str, holder: &ProcIdentity, verb: &str) -> String {
    android(caller(), serial, holder, verb)
}

fn android(caller: Caller, serial: &str, holder: &ProcIdentity, verb: &str) -> String {
    format!(
        "{serial} is being driven by another process, so `runner {verb}` would \
         end a run that is not ours.\n\n  pid {}: {}\n\n\
         An Android device has one runner -- one instrumentation package, one \
         device-side port -- so there is no version of this that touches only \
         ours. {}",
        holder.pid,
        holder.cmd,
        caller.left_to_do(
            holder,
            "Wait for it, or say `--take-over` to replace it deliberately."
        ),
    )
}

/// The refusal `runner down` gives for a runner somebody else is driving.
pub fn ios_refusal(port: u16, holder: &ProcIdentity) -> String {
    ios(caller(), port, holder)
}

fn ios(caller: Caller, port: u16, holder: &ProcIdentity) -> String {
    format!(
        "the runner on port {port} is on a device another process is driving, so \
         `runner down` would end a run that is not ours.\n\n  pid {}: {}\n\n{}",
        holder.pid,
        holder.cmd,
        caller.left_to_do(holder, WAIT_OR_STOP),
    )
}

/// The refusal `runner down` gives for a port forward on a device
/// somebody else is driving.
pub fn ios_forward_refusal(port: u16, udid: &str, holder: &ProcIdentity) -> String {
    ios_forward(caller(), port, udid, holder)
}

fn ios_forward(caller: Caller, port: u16, udid: &str, holder: &ProcIdentity) -> String {
    format!(
        "the port forward on port {port} leads to {udid}, a device another process is \
         driving, so `runner down` would end a run that is not ours.\n\n  pid {}: {}\n\n{}",
        holder.pid,
        holder.cmd,
        caller.left_to_do(holder, WAIT_OR_STOP),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_told_who_and_since_when_and_only_a_person_how_to_stop_it() {
        let holder = ProcIdentity {
            pid: 4243,
            started_at: "Wed Dec 23 08:00:00 2026".into(),
            cmd: "smix run a.yaml".into(),
        };
        let said = |caller| {
            [
                android(caller, "emulator-6600", &holder, "up"),
                ios(caller, 22087, &holder),
                ios_forward(caller, 22087, "UDID-A", &holder),
            ]
        };
        for text in said(Caller::Person) {
            assert!(text.contains("pid 4243: smix run a.yaml"), "{text}");
            assert!(text.contains("or say `--take-over` to "), "{text}");
        }
        for text in said(Caller::Session) {
            assert!(text.contains("pid 4243: smix run a.yaml"), "{text}");
            assert!(!text.contains("take-over"), "{text}");
            assert!(
                text.ends_with(
                    "It has been running since Wed Dec 23 08:00:00 2026. Wait for it, ask \
                     whoever runs it, or use another device."
                ),
                "{text}"
            );
        }
    }
}
