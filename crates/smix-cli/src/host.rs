//! This command's one look at the host.
//!
//! Every place the CLI asks what a device name means, what simctl or adb
//! lists, or which port a runner is on asks this one `Host`, so the
//! registry is read once and each tool asked at most once per command.
//! A command that writes the registry calls [`forget`] after the write,
//! and the next question opens a fresh look.

use std::sync::RwLock;

use smix_target::Host;

static HOST: RwLock<Option<&'static Host>> = RwLock::new(None);

/// The host as this command sees it, opened the first time it is asked.
pub(crate) fn host() -> &'static Host {
    if let Some(h) = *HOST
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
    {
        return h;
    }
    let mut slot = HOST
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(h) = *slot {
        return h;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    // lives as long as the command; a registry write replaces it, and a
    // command writes the registry a handful of times at most
    let h: &'static Host = Box::leak(Box::new(Host::open(&cwd)));
    *slot = Some(h);
    h
}

/// Drop this command's look at the host, after it changed the registry.
pub(crate) fn forget() {
    *HOST
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}
