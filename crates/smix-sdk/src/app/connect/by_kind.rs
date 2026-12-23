use crate::*;
use smix_driver::{AndroidDriver, Driver, OwnerProbe};
use smix_simctl::registry::DeviceKind;

impl App {
    /// An app on the device `id` of `kind`, driven by the runner on `port`:
    /// the driver of the kind's platform, and
    /// [`device_control::for_kind`]'s control, which knows whether the
    /// device is a phone and so whether to ask for its opt-in.
    ///
    /// Like [`Self::connect_to_runner_lazy`] nothing is probed here. A
    /// runner that is not up, or a port that reaches another device, is
    /// reported by the first call that needs it.
    #[must_use]
    pub fn lazy_for(kind: DeviceKind, id: &str, port: u16) -> Self {
        let client = |probe: OwnerProbe| {
            let client = HttpRunnerClient::new(port)
                .with_port_owner_check(Some(id.to_string()), probe.checker());
            if kind.is_physical() {
                client.with_reach_check(smix_target::Phone::of(id).guarded().check())
            } else {
                client
            }
        };
        let driver: Box<dyn Driver> = match kind {
            DeviceKind::Simulator | DeviceKind::PhysicalIos => {
                Box::new(SimctlDriver::new(client(OwnerProbe::Ios)))
            }
            DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
                Box::new(AndroidDriver::new(client(OwnerProbe::Android)))
            }
        };
        App::new_with(driver, device_control::for_kind(kind, id)).with_udid(id)
    }
}
