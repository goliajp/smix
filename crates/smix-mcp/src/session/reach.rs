//! Whether a session may still reach the device it is bound to, asked before
//! every tool: what let it bind the device can be taken back meanwhile.

use smix_lease::NotAddressable;
use smix_simctl::registry::{DeviceKind, SimRegistry};
use smix_target::TargetError;

use super::target::unaddressed;

/// What keeps a session off the device it is bound to, with what a tool is
/// refused with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptOff {
    /// A scope (`smix lease acquire`) covers the device.
    Scope(String),
    /// The registry does not say that this phone is registered.
    Registration(String),
}

impl KeptOff {
    /// What a tool is refused with.
    #[must_use]
    pub fn why(&self) -> &str {
        match self {
            KeptOff::Scope(why) | KeptOff::Registration(why) => why,
        }
    }

    /// What is said of a device that was unbound without being touched, when
    /// `lease` is what became of the lease.
    #[must_use]
    pub fn left(&self, lease: &str) -> String {
        let (keeps, answer) = match self {
            KeptOff::Scope(why) => (
                "A scope keeps this session off it",
                format!("The scope's answer: {why}"),
            ),
            KeptOff::Registration(why) => (
                "The registry does not let this session reach it any more",
                why.clone(),
            ),
        };
        format!("{keeps}, so its runner was left as it is, and {lease}. {answer}")
    }
}

/// Whether this session may reach `udid`, a device of `kind`, now.
///
/// # Errors
///
/// What keeps it off.
pub fn may_reach(kind: DeviceKind, udid: &str) -> Result<(), KeptOff> {
    in_nobody_s_scope(udid).map_err(KeptOff::Scope)?;
    if kind.is_physical() {
        still_registered(udid).map_err(KeptOff::Registration)?;
    }
    Ok(())
}

/// Whether the registry, read by this call, has the phone `udid`. One that
/// could not be read does not say so.
fn still_registered(udid: &str) -> Result<(), String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let view = SimRegistry::open_all(&cwd);
    if let Some((book, why)) = view.unread() {
        return Err(smix_sdk::consent::unread_registry(book, udid, why));
    }
    if view
        .registry
        .lookup(udid)
        .is_some_and(|row| row.kind.is_physical())
    {
        return Ok(());
    }
    let device = udid.to_string();
    let refusal = unaddressed(TargetError::NotAddressable(NotAddressable { device }));
    Err(format!(
        "{udid} was registered when this session was bound to it and is not any more; nothing \
         was sent to it. {refusal}"
    ))
}

/// Whether `udid` is outside every scope somebody else holds
/// (`smix lease acquire`), the refusal naming the holder where it is not.
pub fn in_nobody_s_scope(udid: &str) -> Result<(), String> {
    let Some(dir) = smix_lease::scope::ScopeDir::machine() else {
        return Ok(());
    };
    // a directory that cannot be listed is refused by the check below
    if dir.names().is_ok_and(|n| n.is_empty()) {
        return Ok(());
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let host = smix_target::Host::open(&cwd);
    let names = host.scope_names([udid]);
    let ids = |name: &str| names.of(name);
    let me = std::env::var(smix_lease::scope::HOLDER_ENV)
        .ok()
        .filter(|s| !s.is_empty());
    let alive = smix_lease::scope::holder_alive;
    match smix_lease::scope::refusal(&dir, &names.targets, &ids, me.as_deref(), &alive) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}
