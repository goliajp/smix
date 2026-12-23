use crate::*;

impl IosDriver {
    /// `set_text` on iOS: refused by name. XCUITest gives a field its text
    /// only by typing it; the one way around the keyboard on a simulator is
    /// the pasteboard, which is shared with the user's Mac and their other
    /// devices.
    pub(crate) fn set_text_refused() -> ExpectationFailure {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "IosDriver::set_text: setting a field's text without the keyboard is \
                      Android-only; XCUITest enters text by typing it. Use inputText without \
                      `method: setText` on iOS."
                .into(),
            ..FailureInit::caused_by(smix_error::Cause::Flow)
        })
    }
}
