/// The app a device has in front, as the device names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmost {
    /// The package or bundle that owns what is on screen.
    pub package: String,
    /// The entry point inside it, spelled the way the platform spells
    /// it — on Android that is the resumed activity, leading dot and
    /// all, so it compares against what a manifest says.
    pub activity: String,
}
