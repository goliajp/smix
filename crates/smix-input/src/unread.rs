//! Why a gesture, a key or a clear of an app's data leaves nothing to read
//! back, in the words every surface that sends one gives with
//! `verified: false`.

/// Why a swipe is never verified.
pub const SWIPE: &str = "a swipe names no target to read back";

/// Why a drag is never verified.
pub const DRAG: &str = "where a drop lands is the app's to decide";

/// Why a key is not verified where no focus was read around it.
pub const PRESS_KEY: &str = "a device button, a key on Android and a key on a device whose runner reports no keyboard state leave nothing that can be read; on an iPhone or iPad the focused element is read before and after the key";

/// Why an app's data cleared on Android is not verified.
pub const APP_DATA: &str = "an app's data is not readable from outside on Android without run-as on a debuggable build; the iOS sandbox is read back";
