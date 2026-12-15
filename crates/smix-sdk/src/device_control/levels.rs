/// What a device action can do, and therefore what it takes to be allowed
/// to do it.
///
/// Before this existed, `screenshot` and `keychain_reset` were the same
/// kind of thing: two methods on one trait, either callable by anyone
/// holding it. On a simulator that is merely untidy. On a physical device
/// — which is where this project is headed — the difference between those
/// two is the difference between a picture and somebody's data.
///
/// The level is not a comment. [`ACTION_LEVELS`] is checked against the
/// trait itself, so a method added without a level fails the build's
/// tests rather than quietly defaulting to harmless.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionLevel {
    /// Reads the device, changes nothing.
    Observe,
    /// Touches the app under test and nothing wider.
    App,
    /// Changes the device's own state — outside the app, and outside what
    /// a test is nominally about.
    Device,
    /// Irreversible, or wider than the app: data goes away, or the whole
    /// device is affected.
    Destructive,
}

/// Every [`DeviceControl`](super::DeviceControl) method, and what it is allowed to do.
///
/// Kept beside the trait deliberately. A table in a document drifts from
/// the code silently; this one is compared against the trait's own source
/// by a test, in both directions.
pub const ACTION_LEVELS: &[(&str, ActionLevel)] = &[
    // Metadata about the binding, not an action on the device.
    ("platform", ActionLevel::Observe),
    ("as_ios_simctl", ActionLevel::Observe),
    ("is_physical", ActionLevel::Observe),
    ("authorization_device", ActionLevel::Observe),
    ("allows", ActionLevel::Observe),
    ("take_launch_note", ActionLevel::Observe),
    // The app under test.
    ("launch", ActionLevel::App),
    ("launch_with_args", ActionLevel::App),
    ("terminate", ActionLevel::App),
    ("install", ActionLevel::App),
    ("open_url", ActionLevel::App),
    ("send_push", ActionLevel::App),
    ("set_permission", ActionLevel::App),
    // Reads.
    ("screenshot", ActionLevel::Observe),
    ("capture_bgra", ActionLevel::Observe),
    ("pasteboard_get", ActionLevel::Observe),
    // The device's own state. None of these are about the app, and all of
    // them outlive the test that set them.
    ("set_animations_quiet", ActionLevel::Device),
    ("pasteboard_set", ActionLevel::Device),
    ("add_media", ActionLevel::Device),
    ("location_set", ActionLevel::Device),
    ("location_start", ActionLevel::Device),
    // Putting the device's own location back is the same level as
    // taking it away. It is not `Observe`: nothing is read, something
    // is undone.
    ("location_clear", ActionLevel::Device),
    ("start_recording", ActionLevel::Device),
    ("stop_recording", ActionLevel::Device),
    ("recording_pid", ActionLevel::Observe),
    // Device, not App: the route is the device's, not the app's. It
    // serves whatever runs there, and it stays open after the test that
    // opened it has finished — which is what this level names.
    ("reverse_port", ActionLevel::Device),
    ("reverse_port_remove", ActionLevel::Device),
    // Arranging the device itself. Both outlive the test that set them
    // and neither takes anything away, which is this level exactly.
    ("wake", ActionLevel::Device),
    ("set_stay_awake", ActionLevel::Device),
    ("lay_for_orientation", ActionLevel::Device),
    // Asking the device what it is doing. Neither changes anything, so
    // neither needs the lease — a look must not fail because somebody
    // else is driving.
    ("frontmost_app", ActionLevel::Observe),
    ("crash_reports", ActionLevel::Observe),
    // Data goes away. `uninstall` takes the app's container with it;
    // `keychain_reset` is device-wide, not app-scoped.
    ("uninstall", ActionLevel::Destructive),
    ("keychain_reset", ActionLevel::Destructive),
    ("privacy_reset_all", ActionLevel::Destructive),
    ("clear_app_sandbox", ActionLevel::Destructive),
    ("user_defaults_delete", ActionLevel::Destructive),
];

/// Look up a method's level.
pub fn action_level(method: &str) -> Option<ActionLevel> {
    ACTION_LEVELS
        .iter()
        .find(|(m, _)| *m == method)
        .map(|(_, l)| *l)
}
