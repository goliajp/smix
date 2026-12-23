//! Whether a physical device a command already drives may still be reached.
//!
//! A registration can be removed while a command is under way, and a phone
//! that is not registered is never reached. So whatever goes on for longer
//! than one request asks here again.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use smix_error::Cause;
use smix_lease::NotAddressable;
use smix_simctl::registry::{MergedRegistry, SimRegistry};

/// How often something that stays connected to a phone asks again.
pub const ASKED_EVERY: Duration = Duration::from_secs(1);

/// A physical device, by its identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    id: String,
}

/// Why a phone may not be reached now.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unregistered {
    /// The registry was read and has no such phone.
    #[error(
        "{device} is not registered on this machine now, so nothing more was sent to it. \
         {}\n{}",
        owner_decides(.device),
        not_addressable(.device)
    )]
    Absent {
        /// The phone's identifier.
        device: String,
    },
    /// The registry could not be read, so whether it has the phone is not
    /// known.
    #[error(
        "the device registry {} could not be read, so whether {device} is still registered is \
         not known, and nothing more was sent to it: {why}",
        .book.display()
    )]
    Unread {
        /// The phone's identifier.
        device: String,
        /// The registry that could not be read.
        book: PathBuf,
        /// Why.
        why: String,
    },
}

impl Unregistered {
    /// Whose failure it is: the registry is this machine's, and a phone
    /// nobody registered is the caller's to name.
    #[must_use]
    pub fn cause(&self) -> Cause {
        match self {
            Self::Absent { .. } => Cause::Flow,
            Self::Unread { .. } => Cause::Host,
        }
    }
}

/// Whose failure a refusal of a tool to reach a device is.
#[must_use]
pub fn refusal_cause(refused: &smix_lease::reach::Refused) -> Cause {
    refused
        .why()
        .downcast_ref::<Unregistered>()
        .map_or(Cause::Host, Unregistered::cause)
}

fn not_addressable(device: &str) -> NotAddressable {
    NotAddressable {
        device: device.to_string(),
    }
}

/// Whose decision a registration is, said before any command that makes one.
#[must_use]
pub fn owner_decides(device: &str) -> String {
    format!(
        "Whether a phone is registered is for the phone's owner to decide: ask them first, and \
         do not register {device} on your own."
    )
}

/// What a command that stops reaching `device` leaves there: its runner on
/// `port`, and `more`.
#[must_use]
pub fn left_on(device: &str, port: u16, more: &[String]) -> String {
    let more: String = more.iter().map(|m| format!(", {m}")).collect();
    format!(
        "Left there as it was: its runner on port {port}{more}. The phone's owner can end that on \
         the phone, or register it again, after which `smix runner down --device {device}` ends \
         the runner."
    )
}

/// A question asked before each request, answered with why it is not sent.
pub type ReachCheck =
    Arc<dyn Fn() -> Result<(), Arc<dyn std::error::Error + Send + Sync>> + Send + Sync>;

impl Phone {
    /// The phone `id` identifies, for a caller that knows it is one.
    #[must_use]
    pub fn of(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }

    /// `id` as a phone: the registry read now says it is one, or it has the
    /// form of an iPhone's or iPad's identifier, or the registry could not be
    /// read and `id` has no form of a simulator's or an emulator's. `None` for
    /// anything else.
    #[must_use]
    pub fn known(id: &str) -> Option<Self> {
        Self::known_in(&registry(), id)
    }

    fn known_in(view: &MergedRegistry, id: &str) -> Option<Self> {
        let unread = view.unread().is_some() && !is_virtual_id(id);
        (is_registered(view, id) || is_apple_device_id(id) || unread).then(|| Self::of(id))
    }

    /// This phone, asked about from now on before every process smix starts
    /// against it: adb's, `devicectl`'s, and a bring-up's own steps.
    #[must_use]
    pub fn guarded(self) -> Self {
        smix_lease::reach::ask_before(&self.id, self.check());
        self
    }

    /// The phone's identifier.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Whether the registry, read by this call, has this phone.
    ///
    /// # Errors
    ///
    /// Why it may not be reached.
    pub fn still_registered(&self) -> Result<(), Unregistered> {
        self.judged(&registry())
    }

    fn judged(&self, view: &MergedRegistry) -> Result<(), Unregistered> {
        let device = self.id.clone();
        if let Some((book, why)) = view.unread() {
            return Err(Unregistered::Unread {
                device,
                book: book.to_path_buf(),
                why: why.to_string(),
            });
        }
        if is_registered(view, &self.id) {
            Ok(())
        } else {
            Err(Unregistered::Absent { device })
        }
    }

    /// [`Self::still_registered`] for a transport to ask before each request.
    #[must_use]
    pub fn check(&self) -> ReachCheck {
        let phone = self.clone();
        Arc::new(move || phone.still_registered().map_err(|why| Arc::new(why) as _))
    }

    /// Returns once this phone may not be reached any more, asking every
    /// [`ASKED_EVERY`].
    pub async fn taken_back(&self) -> Unregistered {
        loop {
            if let Err(why) = self.still_registered() {
                return why;
            }
            tokio::time::sleep(ASKED_EVERY).await;
        }
    }
}

fn registry() -> MergedRegistry {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    SimRegistry::open_all(&cwd)
}

/// By identifier only: an alias can be spelled as another phone's serial.
fn is_registered(view: &MergedRegistry, id: &str) -> bool {
    view.registry
        .all()
        .any(|(_, row)| row.kind.is_physical() && row.matches_id(id))
}

/// `XXXXXXXX-XXXXXXXXXXXXXXXX`, or the forty digits older devices have. A
/// simulator's is a UUID.
fn is_apple_device_id(id: &str) -> bool {
    let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
    match id.split_once('-') {
        Some((chip, unique)) => hex(chip, 8) && hex(unique, 16),
        None => hex(id, 40),
    }
}

/// A simulator's UUID, or an emulator's serial.
fn is_virtual_id(id: &str) -> bool {
    let groups: Vec<usize> = id.split('-').map(str::len).collect();
    smix_simctl::registry::is_emulator_serial(id) || groups == [8, 4, 4, 4, 12]
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    const PHONE: &str = "R5CTFAKE0001";

    fn view(rows: &[(&str, &str, DeviceKind)]) -> MergedRegistry {
        let mut view = MergedRegistry::default();
        for (alias, id, kind) in rows {
            let row = serde_json::json!({
                "deviceName": alias, "udid": id, "kind": kind, "runtime": "", "deviceType": "",
            });
            let row = serde_json::from_value(row).expect("a registry row");
            view.registry.insert(*alias, row);
        }
        view
    }

    #[test]
    fn a_phone_is_registered_under_any_alias_and_by_its_own_identifier_only() {
        let phone = Phone::of(PHONE);
        let android = DeviceKind::PhysicalAndroid;
        assert_eq!(phone.judged(&view(&[("mine", PHONE, android)])), Ok(()));
        for rows in [
            vec![],
            vec![("mine", "R5CTFAKE0002", android)],
            // the alias is this phone's serial, and the row another device's
            vec![(PHONE, "R5CTFAKE0002", android)],
            vec![(PHONE, "emulator-5998", DeviceKind::Emulator)],
        ] {
            let said = phone.judged(&view(&rows)).expect_err("not registered");
            assert_eq!(said.cause(), Cause::Flow);
            let said = said.to_string();
            let owner = said.find("for the phone's owner to decide");
            let command = said.find("smix sim register");
            assert!(owner.is_some() && owner < command, "{said}");
        }
    }

    #[test]
    fn an_apple_device_s_identifier_is_told_from_a_simulator_s() {
        assert!(is_apple_device_id("00008999-000A11C0FFEE005E"));
        assert!(is_apple_device_id(&"0a".repeat(20)));
        assert!(!is_apple_device_id("0D0D0D0D-1111-2222-3333-00000000000B"));
        assert!(!is_apple_device_id("emulator-5998"));
        assert!(!is_apple_device_id(PHONE));
    }

    #[test]
    fn a_name_the_registry_does_not_hold_is_a_phone_by_its_form_only() {
        let known = |id| Phone::known_in(&view(&[]), id).is_some();
        assert!(known("00008999-000A11C0FFEE005E"));
        assert!(!known("0D0D0D0D-1111-2222-3333-00000000000B"));
        assert!(!known("emulator-5998"));
        // not in the registry, and nothing about its form says what it is
        assert!(!known(PHONE));
        assert!(is_virtual_id("0D0D0D0D-1111-2222-3333-00000000000B"));
        assert!(is_virtual_id("emulator-5998"));
        assert!(!is_virtual_id(PHONE));
    }
}
