//! What may be done to a device, decided before it is done.

/// Whether a registered device is physical.
///
/// Deliberately not `smix_simctl::registry::DeviceKind` — this crate sits
/// below the registry and must not depend on it. Whether destructive
/// actions are allowed on the device is not here: the registry answers that
/// for the device as a whole, and nothing in this crate means "allowed".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceClass {
    /// True for a phone or tablet somebody might be carrying.
    pub physical: bool,
}

/// Whose the decision to allow `device` is, said before every command that
/// allows it. A refusal is also read by a program that can run commands: with
/// the command alone it would give itself what only the owner gives.
#[must_use]
pub fn owners_decision(device: &str) -> String {
    format!(
        "Whether to allow it is for the person who owns {device} to decide. If you are acting \
         for them, ask them first; do not run the command below on your own."
    )
}

/// Why a destructive action was refused.
///
/// A physical device is gated until somebody says otherwise **once**,
/// recorded in the registry for the device. Not a per-command `--yes`: a
/// confirmation that has to be typed every time ends up pasted into a
/// script, which is the same as not having one.
///
/// The refusal carries the command that lifts it. A guard that only says
/// no gets worked around rather than obeyed — the same reason `adb-guard`'s
/// refusal names a way to do the thing safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestructiveRefused {
    /// The device, as the person addressed it.
    pub device: String,
    /// The command that would allow it.
    pub remedy: String,
}

impl DestructiveRefused {
    /// The refusal for `device`, a physical one not opted in.
    #[must_use]
    pub fn on(device: &str) -> Self {
        Self {
            device: device.to_string(),
            remedy: format!("smix sim allow-destructive --device {device}"),
        }
    }
}

impl std::fmt::Display for DestructiveRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} is a physical device and destructive actions are not allowed on it.\n\
             {}\n\
             Erasing an app, resetting a keychain or wiping data on a phone somebody \
             carries is not undoable the way it is on a simulator, so it is off until \
             said otherwise — once, not per command:\n  {}\n\
             It stays allowed until it is taken back:\n  \
             smix sim revoke-destructive --device {}",
            self.device,
            owners_decision(&self.device),
            self.remedy,
            self.device
        )
    }
}

/// What is known about a device reference before anything is done to it.
///
/// The caller does the looking — reads the registry, asks `simctl` or
/// `adb` — and hands over what it found. Same split as [`DeviceClass`]:
/// this crate judges, it does not go and see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// In the registry, with these properties.
    Registered(DeviceClass),
    /// Not in the registry, but the platform itself calls it virtual —
    /// a simulator `simctl` lists, or a serial `adb` named `emulator-*`.
    UnregisteredVirtual,
    /// Not in the registry, and not something the platform calls virtual.
    Unknown,
}

/// Why a device reference was refused before anything ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotAddressable {
    /// The device, as the person addressed it.
    pub device: String,
}

/// Whether `reference` has the shape of a UDID: hexadecimal digits in groups
/// joined by dashes, or forty of them in a row.
fn is_udid_shaped(reference: &str) -> bool {
    let hex = reference.chars().filter(char::is_ascii_hexdigit).count();
    let dashes = reference.chars().filter(|c| *c == '-').count();
    hex + dashes == reference.len() && matches!((hex, dashes), (32, 4) | (24, 1) | (40, 0))
}

impl std::fmt::Display for NotAddressable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if is_udid_shaped(&self.device) {
            return write!(
                f,
                "{0} is not a device smix may address: nothing here has registered it, and \
                 it was not found among the simulators of this Mac.\n\
                 A phone or tablet has to be registered before it is addressed: being \
                 plugged in is not registration, because the phone that happens to be \
                 attached is somebody's own.\n  \
                 smix sim register <name> --device {0} --kind physical-ios",
                self.device
            );
        }
        // a name with a space is one word to a shell only in quotes
        let word = if self.device.contains(char::is_whitespace) {
            format!("\"{}\"", self.device)
        } else {
            self.device.clone()
        };
        write!(
            f,
            "{0} is not a device smix may address: nothing here has registered it.\n\
             Without registration a simulator is addressed by its UDID and a running \
             emulator by its serial, emulator-<port>. The name of an AVD or of a \
             simulator works once it is registered, and so does a phone: being plugged \
             in is not registration, because the phone that happens to be attached is \
             somebody's own.\n\
             If {0} is an AVD:\n  \
             smix sim register {1} --device emulator-<port> --kind emulator --avd {1}\n\
             If it is a simulator's name:\n  \
             smix sim register {1} --device <UDID>\n\
             If it is a phone or tablet:\n  \
             smix sim register <name> --device {1} --kind physical-ios|physical-android",
            self.device, word
        )
    }
}

/// May this device reference be addressed at all?
///
/// The charter's first constraint on physical devices is that one has to
/// be registered before it can be named — "whichever phone happens to be
/// plugged in" is never a target. This is where that stops being a
/// sentence and starts being a branch.
///
/// It is deliberately upstream of the destructive-action gate. That one asks
/// whether a *known* device may be harmed; this one asks whether smix is talking
/// to a device it was invited to talk to. Conflating them is how the two
/// holes of 2026-08-06 opened: an unregistered device reached the
/// executor and was stopped only because `simctl` happened not to
/// recognise it, and the Android path never asked at all.
///
/// # Errors
///
/// Returns the refusal, which names the registration that lifts it. A
/// device nobody registered is not a typo to retry — it is a decision
/// that has not been made yet, so the message asks for the decision.
pub fn may_address(device: &str, known: Known) -> Result<(), NotAddressable> {
    match known {
        // Registration is the invitation. What may then be *done* to it
        // is the registry's to answer, not this one's.
        Known::Registered(_) => Ok(()),
        // A simulator nobody registered stays addressable. Erasing one
        // costs a minute of rebuilding, so the charter's protection was
        // never aimed here — and `smix sim boot --device <fresh-udid>` is an
        // ordinary thing to do that must keep working.
        Known::UnregisteredVirtual => Ok(()),
        Known::Unknown => Err(NotAddressable {
            device: device.to_string(),
        }),
    }
}
