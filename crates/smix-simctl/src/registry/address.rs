use super::*;

/// Whether `s` has CoreSimulator UDID form (8-4-4-4-12 hex).
///
/// Answers the shape question only. It used to answer more than that —
/// UDID-form input was treated as a deliberate instruction that skipped
/// the registry entirely, and the CLI still short-circuits alias lookup
/// on it. What changed on 2026-08-06 is that skipping the registry no
/// longer means skipping every check: a raw identifier now has to be one
/// the platform itself claims, because the shape alone stopped being
/// evidence the moment a `devicectl` path appeared that reaches phones
/// whose CoreDevice UUIDs wear exactly this form.
pub fn is_udid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, b) in bytes.iter().enumerate() {
        match i {
            8 | 13 | 18 | 23 => {
                if *b != b'-' {
                    return false;
                }
            }
            _ => {
                if !b.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

/// Where an emulator alias actually points today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmulatorAddress {
    /// The recorded AVD is running on the slot it was registered with.
    At {
        /// The serial to address it by.
        serial: String,
    },
    /// The recorded AVD is running, on a different slot than recorded.
    MovedTo {
        /// The serial it answers on today.
        serial: String,
        /// The serial the registry recorded.
        recorded: String,
    },
    /// The recorded AVD is not running anywhere.
    NotRunning {
        /// The AVD the row records.
        avd: String,
        /// Which AVD holds the recorded slot now, when one does.
        slot_now: Option<String>,
    },
    /// The recorded AVD's emulator is on this machine and adb will not
    /// carry a command to it now.
    NotAnswering {
        /// The AVD the row records.
        avd: String,
        /// What this machine shows of it.
        seen: Unanswering,
    },
    /// The row records a slot and nothing else.
    NoIdentityRecorded {
        /// The slot the row records.
        serial: String,
    },
}

impl EmulatorAddress {
    /// How many answers there are.
    pub const VARIANTS: usize = 5;
}

/// What this machine shows of an emulator that adb will not carry a
/// command to, or that would not say which AVD it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unanswering {
    /// adb lists the AVD's emulator in a state other than `device`.
    Listed {
        /// The serial adb lists it under.
        serial: String,
        /// The state adb gives it.
        state: String,
    },
    /// adb lists an emulator that did not say which AVD it runs, so it
    /// may be this one.
    Unnamed {
        /// The serial adb lists it under.
        serial: String,
        /// The state adb gives it.
        state: String,
        /// The emulator process started for this AVD whose command line
        /// took that serial's port, when there is one.
        pid: Option<u32>,
        /// Why its AVD name could not be read, when the reading said.
        unread: Option<String>,
    },
    /// An emulator process started for the AVD is alive and adb lists no
    /// device for it.
    Unlisted {
        /// The emulator process.
        pid: u32,
        /// The serial its command line says it took, when it says.
        serial: Option<String>,
    },
}

/// Which emulator an alias names today, given what was recorded and
/// what is running.
///
/// `emulator-<port>` is a slot, not a device: whoever boots first takes
/// 5554. So a row that records only a serial names whichever emulator
/// happens to be answering there — on 2026-09-23 that was a consumer's
/// `qip-consumer-36`, and every alias-driven action would have installed
/// onto their device. The AVD name is what survives a reboot and a slot
/// change, and registration has been writing it down since the start;
/// nothing read it.
///
/// The order matters. Identity is asked for first, and the running list
/// is not consulted without one: letting an empty slot stand in for an
/// unknown identity is precisely how a slot becomes an identity.
pub fn emulator_address(
    recorded_avd: Option<&str>,
    recorded_serial: &str,
    live: &[(String, String)],
) -> EmulatorAddress {
    let Some(avd) = recorded_avd.filter(|a| !a.is_empty()) else {
        return EmulatorAddress::NoIdentityRecorded {
            serial: recorded_serial.to_string(),
        };
    };
    // Byte for byte: `adb` and `emulator -avd` both match verbatim, so a
    // case fold here would hand back a device neither of them answers to.
    if let Some((serial, _)) = live.iter().find(|(_, name)| name == avd) {
        return if serial == recorded_serial {
            EmulatorAddress::At {
                serial: serial.clone(),
            }
        } else {
            EmulatorAddress::MovedTo {
                serial: serial.clone(),
                recorded: recorded_serial.to_string(),
            }
        };
    }
    EmulatorAddress::NotRunning {
        avd: avd.to_string(),
        // Only for the sentence: the reader needs to know the slot is
        // not merely empty, it belongs to someone. It takes no part in
        // choosing.
        slot_now: live
            .iter()
            .find(|(serial, _)| serial == recorded_serial)
            .map(|(_, name)| name.clone()),
    }
}

/// Why an identifier does not fit the kind it was registered under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifierMismatch {
    /// The identifier as given.
    pub given: String,
    /// What that kind's identifiers look like.
    pub expected: &'static str,
}

impl std::fmt::Display for IdentifierMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:?} is not how that kind of device is identified — {}",
            self.given, self.expected
        )
    }
}

/// Does this identifier fit the kind it is being registered as?
///
/// Shape only; whether the device exists is a separate question, asked
/// against a different catalogue per kind, and asked by the caller.
///
/// The three answers differ because the world does:
///
/// * A **simulator** is a directory on this Mac with a CoreSimulator
///   UDID, and `simctl` can list every one of them.
/// * An **emulator** is named by `adb`, which calls them `emulator-<port>`
///   and will list them too.
/// * A **phone** has no catalogue at all. Nothing on this machine can
///   enumerate the world's devices, so its identifier is taken as given —
///   which is exactly why registering one has to be a deliberate act
///   rather than a lookup. That is not a hole in the check; it is the
///   reason the check exists.
///
/// # Errors
///
/// Returns what that kind's identifiers look like, so the message can
/// say which of the three worlds the caller landed in the wrong one of.
pub fn identifier_fits(kind: DeviceKind, id: &str) -> Result<(), IdentifierMismatch> {
    let ok = match kind {
        DeviceKind::Simulator => is_udid(id),
        DeviceKind::Emulator => is_emulator_serial(id),
        // No catalogue exists to check against.
        DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => !id.trim().is_empty(),
    };
    if ok {
        return Ok(());
    }
    Err(IdentifierMismatch {
        given: id.to_string(),
        expected: match kind {
            DeviceKind::Simulator => {
                "a simulator has a CoreSimulator UDID (8-4-4-4-12 hex); find it with `smix sim list`"
            }
            DeviceKind::Emulator => {
                "adb names an emulator `emulator-<port>`, e.g. emulator-5554; find it with `adb devices`"
            }
            DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => {
                "a physical device needs a non-empty identifier: a UDID for iOS, an adb serial for Android"
            }
        },
    })
}
