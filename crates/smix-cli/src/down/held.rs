//! What `smix down` asks before it shuts a simulator down, after the lease:
//! whether an earlier step refused it, and whether a runner session on
//! this machine drives it.

use smix_capsule::holder_gate::DownError;
use smix_capsule::shutdown_gate::HolderVerdict;
use smix_simctl::registry::is_emulator_serial;

/// The devices a refusal earlier in this sweep leaves running.
#[derive(Debug, Default)]
pub(super) struct Skip {
    devices: Vec<(String, String)>,
    all_simulators: Option<String>,
}

impl Skip {
    /// Take in what the runner step answered.
    pub(super) fn add(&mut self, answer: &DownError) {
        match answer {
            DownError::Failed(_) => {}
            DownError::Refused { device: None, why } => self.all_simulators = Some(why.clone()),
            DownError::Refused {
                device: Some(id), ..
            } => self.add_device(id),
        }
    }

    pub(super) fn add_device(&mut self, id: &str) {
        self.add_reason(id, "its teardown was refused".into());
    }

    pub(super) fn add_reason(&mut self, id: &str, reason: String) {
        self.devices.push((id.to_string(), reason));
    }

    pub(super) fn why(&self, id: &str) -> Option<String> {
        if !is_emulator_serial(id)
            && let Some(why) = &self.all_simulators
        {
            return Some(format!(
                "{id} was left running: the runner teardown was refused without naming its \
                 simulator, so no simulator is shut down: {why}"
            ));
        }
        self.devices
            .iter()
            .find(|(device, _)| device.eq_ignore_ascii_case(id))
            .map(|(_, reason)| format!("{id} was left running: {reason}"))
    }
}

/// The question of steps 1 and 5 before a simulator is shut down, `None`
/// when it may be.
pub(super) fn shutdown_refusal(
    id: &str,
    skip: &Skip,
    gate: &dyn Fn(&str) -> HolderVerdict,
) -> Option<String> {
    if let Some(why) = skip.why(id) {
        return Some(why);
    }
    match gate(id) {
        HolderVerdict::Proceed => None,
        HolderVerdict::Refuse { why } => Some(why),
    }
}

/// Step 1's refusal of a ledger's shutdown: its boot row, then the question.
pub(super) fn simulator_refusal(
    boot_row: impl FnOnce() -> Option<String>,
    id: &str,
    gate: &dyn Fn(&str) -> HolderVerdict,
) -> Option<String> {
    boot_row().or_else(|| shutdown_refusal(id, &Skip::default(), gate))
}

/// Step 5's: may the registered device `id`, whose boot row allows it
/// (`boot_ok`), be shut down? A refusal of the question is a problem of
/// this run.
pub(super) fn shutdown_permitted(
    boot_ok: bool,
    alias: &str,
    id: &str,
    skip: &Skip,
    gate: &dyn Fn(&str) -> HolderVerdict,
    problems: &mut Vec<String>,
) -> bool {
    if !boot_ok {
        return false;
    }
    if let Some(why) = skip.why(id) {
        println!("  {alias} ({id}): {why}");
        return false;
    }
    let HolderVerdict::Refuse { why } = gate(id) else {
        return true;
    };
    println!("  {alias} ({id}): left running");
    super::report_problem(problems, why);
    false
}

#[cfg(test)]
mod tests;
