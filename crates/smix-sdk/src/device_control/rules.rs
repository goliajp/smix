//! Which rule a refused cell follows.

macro_rules! refusal_rules {
    ($($(#[$doc:meta])+ $rule:ident => $name:literal),+ $(,)?) => {
        /// The rule behind a refused cell of a platform table.
        ///
        /// A sentence tells one caller what to do; the rule says which
        /// kind of refusal it is, so that cells refused for one reason can
        /// be found and held together.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum RefusalRule {
            $($(#[$doc])+ $rule),+
        }

        impl RefusalRule {
            /// Every rule.
            pub const ALL: &[Self] = &[$(Self::$rule),+];

            /// The rule's name.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$rule => $name),+
                }
            }
        }
    };
}

refusal_rules! {
    /// State of the whole device that its owner sees and keeps: settings,
    /// appearance, language, accessibility, lock, notifications, windows.
    OwnerDeviceState => "owner-device-state",
    /// Whether a device is on, or exists at all.
    OwnerDevicePower => "owner-device-power",
    /// The owner's own data, read or cleared.
    OwnerDeviceData => "owner-device-data",
    /// The platform's tool for this kind of device has no such verb.
    NoDeviceTool => "no-device-tool",
    /// The platform has no such thing.
    NoSuchConcept => "no-such-concept",
    /// It could be done, and smix is not wired to do it.
    NotWiredYet => "not-wired-yet",
    /// It may work on a physical device, and smix has not checked it on one.
    UnverifiedOnDevice => "unverified-on-device",
    /// A physical device takes its pushes from Apple or Google alone.
    RealPushServiceOnly => "real-push-service-only",
    /// A consent that means something only on a physical device.
    PhysicalOnlyConsent => "physical-only-consent",
    /// The device already shares this machine's network.
    HostSharedNetwork => "host-shared-network",
    /// A simulator's screen never sleeps.
    SimulatorNeverSleeps => "simulator-never-sleeps",
    /// Handed to simctl as it is, and simctl knows simulators alone.
    SimctlOnly => "simctl-only",
    /// This kind of device gets the same from another command.
    AnotherCommandDoesIt => "another-command-does-it",
    /// Devices of this system have no hardware for it.
    UnsupportedOnPlatform => "unsupported-on-platform",
}
