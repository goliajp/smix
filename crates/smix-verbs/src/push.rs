//! `sendPush`'s keys, and the one it refuses by name.

use crate::keys::{Keys, Refusal};

pub(crate) const KEYS: Keys = Keys::Only(&["title", "body", "data", "payload"]);

/// `via` would name another delivery, and every delivery it could name is
/// one smix cannot make, so the key is refused whatever its value.
pub(crate) const REFUSED: &[Refusal] = &[(
    "via",
    "the one delivery it names is `fcm`, and smix has no way to send through Firebase Cloud \
     Messaging; left out, a simulator is sent the payload through `simctl push` and an \
     emulator's app is handed it as a broadcast",
)];
