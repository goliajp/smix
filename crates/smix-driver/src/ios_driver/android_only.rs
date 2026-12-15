use crate::*;
use smix_input::{Mouse, WindowSize};

impl IosDriver {
    /// `mouse` on iOS: refused by name. XCUITest's hover is macOS-only, and
    /// a simulator's pointer is the Mac's own: moving it takes it from the
    /// person at the Mac.
    pub(crate) fn mouse_refused(mouse: &Mouse) -> ExpectationFailure {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "IosDriver::mouse: `{}` moves a mouse pointer, which is Android-only; \
                 XCUITest on iOS has no pointer to hover with.",
                mouse.kind()
            ),
            ..FailureInit::caused_by(smix_error::Cause::Flow)
        })
    }

    /// `set_window_size` on iOS: refused by name.
    pub(crate) fn set_window_size_refused(size: WindowSize) -> ExpectationFailure {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: format!(
                "IosDriver::set_window_size: resizing an app's window to {size} is Android-only \
                 (a desktop window); XCUITest on iOS has no call that sizes an app's window."
            ),
            ..FailureInit::caused_by(smix_error::Cause::Flow)
        })
    }

    /// `window_bounds` on iOS: refused by name.
    pub(crate) fn window_bounds_refused() -> ExpectationFailure {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message:
                "IosDriver::window_bounds: a screenshot of an app's own window is Android-only \
                      (a desktop window); an iOS app fills the screen and has no window of its own."
                    .into(),
            ..FailureInit::caused_by(smix_error::Cause::Flow)
        })
    }
}
