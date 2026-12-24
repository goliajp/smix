//! Why destructive actions are refused on a phone.

use std::path::{Path, PathBuf};

use smix_lease::owners_decision;

/// What keeps destructive actions from a phone. Only this machine's
/// registry allows them; a checkout's old book can withhold them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// Nothing here has allowed them.
    #[error("Nothing on this machine has allowed them on the device.")]
    NotGranted,
    /// The names this machine has for the device disagree.
    #[error(
        "This machine has more than one name for the device, and they disagree: {} allowed, {} \
         not. {} The device counts as refused until `smix sim allow-destructive --device {}` records the \
         opt-in under every one.",
        allowing.join(", "), refusing.join(", "),
        owners_decision(refusing.first().map_or("the device", |a| a)),
        refusing.first().map_or("<device>", |a| a)
    )]
    Mixed {
        /// The aliases whose row carries the opt-in.
        allowing: Vec<String>,
        /// The aliases whose row does not.
        refusing: Vec<String>,
    },
    /// A checkout's books refuse the device under an alias this machine has
    /// for it too.
    #[error("{}", by_a_checkout(stops, *allowed_here))]
    ByACheckout {
        /// Each book that refuses it, with the alias it refuses it under.
        stops: Vec<(PathBuf, String)>,
        /// Whether this machine's registry allows them.
        allowed_here: bool,
    },
    /// Only a checkout's book holds the device.
    #[error(
        "An opt-in counts only in this machine's registry, and this device is recorded only in \
         {}, a checkout's old book. Record it here first, with `smix lease migrate` or `smix sim \
         register`; neither brings an opt-in along. {} Then run `smix sim allow-destructive`.",
        .0.display(), owners_decision("the device")
    )]
    OnlyInACheckout(PathBuf),
    /// The machine's registry did not load, so whether it allows is unknown.
    #[error(
        "An opt-in counts only in this machine's registry, and {} could not be read ({why}), so \
         whether it allows them is not known. The device was found in a checkout's old book, \
         whose opt-in does not count.",
        path.display()
    )]
    MachineUnread {
        /// Where this machine's registry is.
        path: PathBuf,
        /// What stopped the read.
        why: String,
    },
    /// The `sims.json` beside the registry says allowed, the registry does not.
    #[error(
        "They are not allowed in this registry. {} says allowed, which does not count: an opt-in \
         is not taken over from that file, or it was taken back since. {}\n  \
         smix sim allow-destructive --device {alias}",
        file.display(), owners_decision(alias)
    )]
    NotTakenOver {
        /// The file.
        file: PathBuf,
        /// An alias this machine has for the device.
        alias: String,
    },
}

fn by_a_checkout(stops: &[(PathBuf, String)], allowed_here: bool) -> String {
    let shown: Vec<String> = stops
        .iter()
        .map(|(book, alias)| format!("{} (as {alias})", book.display()))
        .collect();
    let shown = shown.join(" and ");
    let standing = if allowed_here {
        format!(
            "This machine's registry allows them, and a checkout's old books refuse them: \
             {shown}, which stops them inside that checkout."
        )
    } else {
        format!(
            "A checkout's old books refuse them too: {shown}. Once this machine allows them, \
             that still stops them inside that checkout."
        )
    };
    let is_file = |book: &Path| book.extension().is_some_and(|e| e == "json");
    // the file first: opening the store takes the file's rows into it again
    let mut lifts: Vec<String> = stops
        .iter()
        .filter(|(book, _)| is_file(book))
        .map(|(book, alias)| {
            format!(
                "take {alias} out of {} (smix does not edit it)",
                book.display()
            )
        })
        .collect();
    // a store directory keeps the checkout's other records as well
    lifts.extend(
        stops
            .iter()
            .filter(|(book, _)| !is_file(book))
            .map(|(book, alias)| {
                format!(
                    "make that store forget the name; this first imports any legacy registry \
             beside it:\n  SMIX_SIMS_JSON='{}' smix sim unregister {alias}",
                    book.display()
                )
            }),
    );
    format!(
        "{standing} Run the command outside that checkout, or {}",
        lifts.join(", then ")
    )
}
