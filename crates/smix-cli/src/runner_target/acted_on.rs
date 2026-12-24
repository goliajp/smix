//! The device a command acted on, for its result.

use crate::outcome::Device;

/// The port the first runner client of this process dials.
static DIALLED: std::sync::OnceLock<u16> = std::sync::OnceLock::new();

pub(super) fn dialled(port: u16) {
    DIALLED.get_or_init(|| port);
}

/// The device the command line named; for a command that named a port and
/// no device, the one device whose runner this machine's ledger records as
/// running on that port. `None` when neither says, or when nothing on this
/// machine tells the device's kind, adb running out of time included.
pub(crate) fn acted_on() -> Option<Device> {
    let id = match super::NAMED_DEVICE.get() {
        Some(named) => named.id.clone(),
        None => recorded_on(*DIALLED.get()?)?,
    };
    let kind = super::known_device_kind(&id).ok()??;
    Some(Device { id, kind })
}

/// The device whose recorded runner still runs on `port`, when the ledger
/// names exactly one.
fn recorded_on(port: u16) -> Option<String> {
    let host = crate::host::host();
    let Ok(ids) = host.leases()?.device_ids() else {
        return None;
    };
    let mut on_port = ids
        .into_iter()
        .filter(|id| matches!(host.recorded_runner_port(id), Ok(Some(p)) if p == port));
    let id = on_port.next()?;
    on_port.next().is_none().then_some(id)
}
