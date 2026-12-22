//! What a caller is told of a driving verb its device's system has no way
//! to do: why, and what to do instead. The platform table's cells and the
//! drivers' failures say these same words.

/// The runner route a drag goes out on.
pub const DRAG_ROUTE: &str = "/drag-at-norm-coord";

/// `rotateCrown` where there is no crown.
pub const NO_CROWN: &str = "rotateCrown is refused here: only an Apple Watch or an Apple Vision Pro \
     has a Digital Crown, and this device is neither";
/// Instead of a crown's turn.
pub const SCROLL_INSTEAD: &str = "scroll with `scroll` or `scrollUntilVisible`";

/// The mouse steps off Android.
pub const NO_POINTER: &str = "a mouse pointer is moved on Android only: XCUITest on an Apple device \
     has no pointer to hover, click or drag with";
/// Instead of a mouse.
pub const TOUCH_INSTEAD: &str =
    "touch the element with `tapOn`, `longPressOn` or `drag`, or run the step on Android";

/// `setWindowSize` off Android.
pub const NO_WINDOW_TO_SIZE: &str = "an app's window is resized on Android only (a desktop window): \
     XCUITest on an Apple device has no call that sizes an app's window";
/// Instead of a resized window.
pub const ANOTHER_DEVICE_SIZE: &str =
    "run on a device of the size wanted, or on Android with desktop windows";

/// The bounds of an app's own window off Android.
pub const NO_WINDOW_OF_ITS_OWN: &str = "a screenshot of an app's own window is Android-only (a \
     desktop window): on an Apple device the runner reads no window of an app's own";
/// Instead of a picture of the window.
pub const THE_WHOLE_SCREEN: &str = "take the whole screen";

/// `method: setText` off Android.
pub const TYPED_ONLY: &str = "a field's text is set without the keyboard on Android only: XCUITest \
     on an Apple device enters text by typing it";
/// Instead of `method: setText`.
pub const TYPE_INSTEAD: &str = "use inputText without `method: setText`";

/// A key combination with no keyboard to press it on; the driver's failure
/// says which device and why around it.
pub const NO_KEYBOARD_FOR_A_COMBINATION: &str =
    "there is no hardware keyboard to press a key combination on";
/// Instead of a combination.
pub const ONE_KEY_AT_A_TIME: &str = "press the keys the device has one at a time with `pressKey`";

/// Text read from the pixels on a watch.
pub const NO_TEXT_RECOGNITION: &str = "text is not read from the pixels on an Apple Watch: watchOS \
     has no text recognition";
/// Instead of `ocrText`.
pub const NAME_THE_ELEMENT: &str = "name the element by id, text or label";

/// A drag on a television.
pub const TV_DRAG_REFUSED: &str = "drag is refused on an Apple TV (tvOS): a television has no touch \
     screen, so there is no finger to hold down and nothing was sent in its place";
