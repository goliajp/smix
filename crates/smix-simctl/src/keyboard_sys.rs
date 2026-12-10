//! The macOS side of [`crate::keyboard`]: SimulatorKit's HID client for a
//! booted device, and its one-key message.

use crate::keyboard::KeyboardError;
use crate::posture_sys::{CFTypeRef, Id, booted_device, developer_dir, msg0, sel, to_string};
use std::ffi::{CString, c_char, c_void};

unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

const CLIENT: &str = "_TtC12SimulatorKit24SimDeviceLegacyHIDClient";
const MESSAGE: &str = "IndigoHIDMessageForKeyboardArbitrary";
const BUTTON: &str = "IndigoHIDMessageForButton";
/// The lock button, as Simulator.app's Device > Lock sends it.
const LOCK: u32 = 1;
const BUTTONS: u32 = 0x33;

type MessageFn = unsafe extern "C" fn(u32, u32) -> *mut c_void;
type ButtonFn = unsafe extern "C" fn(u32, u32, u32) -> *mut c_void;

/// A booted simulator's keyboard.
pub(crate) struct Keyboard {
    client: Id,
    message: MessageFn,
    button: ButtonFn,
}

fn c(s: &str) -> CString {
    CString::new(s).expect("no NUL")
}

/// Xcode 27 keeps SimulatorKit under `Contents/SharedFrameworks`, earlier
/// ones under the developer directory.
fn simulator_kit() -> Result<*mut c_void, KeyboardError> {
    let dev = developer_dir().map_err(KeyboardError::Toolchain)?;
    let contents = dev.strip_suffix("/Developer").unwrap_or(&dev);
    let tried = [
        format!("{contents}/SharedFrameworks/SimulatorKit.framework/SimulatorKit"),
        format!("{dev}/Library/PrivateFrameworks/SimulatorKit.framework/SimulatorKit"),
    ];
    for path in &tried {
        let handle = unsafe { dlopen(c(path).as_ptr(), 2) };
        if !handle.is_null() {
            return Ok(handle);
        }
    }
    Err(KeyboardError::Toolchain(format!(
        "SimulatorKit could not be loaded from {}",
        tried.join(" or ")
    )))
}

impl Keyboard {
    pub(crate) fn open(udid: &str) -> Result<Self, KeyboardError> {
        // CoreSimulator first: SimulatorKit's client takes its device
        let device = booted_device(udid)?;
        let kit = simulator_kit()?;
        let message = unsafe { dlsym(kit, c(MESSAGE).as_ptr()) };
        if message.is_null() {
            return Err(KeyboardError::Toolchain(format!(
                "SimulatorKit has no {MESSAGE}"
            )));
        }
        let button = unsafe { dlsym(kit, c(BUTTON).as_ptr()) };
        if button.is_null() {
            return Err(KeyboardError::Toolchain(format!(
                "SimulatorKit has no {BUTTON}"
            )));
        }
        let class = unsafe { objc_getClass(c(CLIENT).as_ptr()) };
        if class.is_null() {
            return Err(KeyboardError::Toolchain(format!(
                "SimulatorKit has no {CLIENT}"
            )));
        }
        let init: unsafe extern "C" fn(Id, *mut c_void, Id, *mut Id) -> Id =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let mut err: Id = std::ptr::null_mut();
        let client = unsafe {
            init(
                msg0(class, "alloc"),
                sel("initWithDevice:error:"),
                device,
                &mut err,
            )
        };
        if client.is_null() {
            return Err(KeyboardError::Refused(format!(
                "SimulatorKit gave no keyboard for {udid}"
            )));
        }
        Ok(Self {
            client,
            message: unsafe { std::mem::transmute::<*mut c_void, MessageFn>(message) },
            button: unsafe { std::mem::transmute::<*mut c_void, ButtonFn>(button) },
        })
    }

    /// The lock button going down or coming up.
    pub(crate) fn lock_button(&self, down: bool) -> Result<(), KeyboardError> {
        let message = unsafe { (self.button)(LOCK, if down { 1 } else { 2 }, BUTTONS) };
        if message.is_null() {
            return Err(KeyboardError::Refused(
                "SimulatorKit made no message for the lock button".into(),
            ));
        }
        self.hand_over(message);
        Ok(())
    }

    fn hand_over(&self, message: *mut c_void) {
        // freeWhenDone: the client frees the message it was handed
        let send: unsafe extern "C" fn(Id, *mut c_void, *mut c_void, bool, Id, Id) =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        unsafe {
            send(
                self.client,
                sel("sendWithMessage:freeWhenDone:completionQueue:completion:"),
                message,
                true,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
}

impl crate::keyboard::KeySender for Keyboard {
    fn send(&self, usage: u32, down: bool) -> Result<(), KeyboardError> {
        let message = unsafe { (self.message)(usage, if down { 1 } else { 2 }) };
        if message.is_null() {
            return Err(KeyboardError::Refused(format!(
                "SimulatorKit made no message for key {usage:#x}"
            )));
        }
        self.hand_over(message);
        Ok(())
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        msg0(self.client, "release");
    }
}

// the client is used from one task at a time and holds no thread's state
unsafe impl Send for Keyboard {}
unsafe impl Sync for Keyboard {}

const SET_KEYBOARD: &str = "setHardwareKeyboardEnabled:keyboardType:error:";

/// CoreSimulator's per-device hardware keyboard: connected or not.
pub(crate) fn set_hardware_keyboard(udid: &str, on: bool) -> Result<(), KeyboardError> {
    let device = booted_device(udid)?;
    let responds: unsafe extern "C" fn(Id, *mut c_void, *mut c_void) -> bool =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    if !unsafe { responds(device, sel("respondsToSelector:"), sel(SET_KEYBOARD)) } {
        return Err(KeyboardError::Toolchain(format!(
            "this Xcode's CoreSimulator has no -[SimDevice {SET_KEYBOARD}]"
        )));
    }
    // BOOL enabled, unsigned char keyboardType (0 is the one measured), NSError **
    let set: unsafe extern "C" fn(Id, *mut c_void, bool, u8, *mut Id) -> bool =
        unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
    let mut err: Id = std::ptr::null_mut();
    let done = unsafe { set(device, sel(SET_KEYBOARD), on, 0, &mut err) };
    // the method's answer alone: the error means something only after a NO
    if done {
        return Ok(());
    }
    let asked = if on { "connect" } else { "disconnect" };
    let said = if err.is_null() {
        String::new()
    } else {
        to_string(msg0(err, "localizedDescription") as CFTypeRef)
    };
    Err(KeyboardError::Refused(format!(
        "CoreSimulator did not {asked} the hardware keyboard of {udid}: {}",
        if said.is_empty() {
            "it gave no reason"
        } else {
            &said
        }
    )))
}
