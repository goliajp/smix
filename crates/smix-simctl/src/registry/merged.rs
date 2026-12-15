//! Every registry folded into one view, and which book each answer is from.

use super::*;

/// One alias, two devices: this machine's answer and each checkout book
/// that disagrees with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    /// The machine registry's path and the identifier it holds.
    pub machine: (PathBuf, String),
    /// Each checkout book that disagrees, and the identifier it holds.
    pub checkouts: Vec<(PathBuf, String)>,
}

/// Which book an answer came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// This machine's registry — where device facts live (§9 #9).
    Machine(PathBuf),
    /// A checkout's book that the machine registry does not also hold.
    Checkout(PathBuf),
    /// The one registry `SMIX_SIMS_JSON` names.
    Named(PathBuf),
    /// No book: the reference was the identifier itself.
    Literal,
}

/// A device reference answered, with the book the answer came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The identifier the platform addresses the device by.
    pub id: String,
    /// The alias the reference matched (the reference itself for a raw id).
    pub alias: String,
    /// Which book answered.
    pub source: Source,
}

/// Every registry this machine can read, folded into one.
#[derive(Debug, Default, Clone)]
pub struct MergedRegistry {
    /// The merged view, with this machine's registry as the authority.
    ///
    /// This used to say that which book a device came from was not
    /// visible here, deliberately, because a device is a device. Two
    /// things came of that on 2026-09-24: a checkout's legacy book that
    /// gave an alias to another device won whenever its UDID sorted
    /// first, and a consumer lost an hour to a harness reading a book
    /// smix no longer answered from, with nothing saying which book
    /// smix did answer from. [`Self::sources`] and [`Self::diverged`]
    /// are the answer to both.
    pub registry: SimRegistry,
    /// Aliases a checkout is the only holder of, and which checkout.
    ///
    /// Not an error — those devices work. It is the one thing a caller
    /// has to be able to say out loud, because a record only one tree
    /// holds is a record the next tree cannot act on, and the whole
    /// point of moving these was that "check who owns this runner" can
    /// be carried out from anywhere.
    pub unmigrated: BTreeMap<String, PathBuf>,
    /// Which book each alias in [`Self::registry`] came from.
    pub sources: BTreeMap<String, Source>,
    /// Aliases the machine and a checkout give to different devices.
    pub diverged: BTreeMap<String, Divergence>,
    /// This machine's own rows, as they are recorded.
    pub(super) machine: SimRegistry,
    /// This machine's registry, when it did not load, and why.
    pub(super) unread: Option<(PathBuf, String)>,
    /// Devices a checkout's book refuses under an alias of the machine's.
    pub(super) withheld: Vec<Withheld>,
    /// The `sims.json` beside the machine's registry, and the identifiers it
    /// says are allowed.
    pub(super) beside: Option<(PathBuf, Vec<String>)>,
}

/// One device a checkout's book refuses, and where it says so.
#[derive(Debug, Clone)]
pub(super) struct Withheld {
    pub(super) udid: String,
    pub(super) alias: String,
    pub(super) book: PathBuf,
}

impl MergedRegistry {
    /// Resolve a device reference, naming the book that answered.
    ///
    /// An alias the machine and a checkout give to different devices is
    /// refused rather than answered: the checkout's book may stop a
    /// decision and be named as evidence, and nothing more (§9 #9).
    pub fn resolve_ref(&self, device_ref: &str) -> Result<Resolved, RegistryError> {
        let alias = self.matched_alias(device_ref);
        if let Some(a) = alias.as_deref().or(Some(device_ref))
            && let Some(d) = self.diverged.get(a)
        {
            return Err(RegistryError::Diverged {
                alias: a.to_string(),
                machine: d.machine.clone(),
                checkouts: d.checkouts.clone(),
            });
        }
        let id = self.registry.resolve(device_ref)?;
        let (alias, source) = match alias {
            Some(a) => {
                let src = self.sources.get(&a).cloned().unwrap_or(Source::Literal);
                (a, src)
            }
            None => (device_ref.to_string(), Source::Literal),
        };
        Ok(Resolved { id, alias, source })
    }

    /// The alias a reference names: the key itself, or the entry whose
    /// device name or identifier it is.
    fn matched_alias(&self, device_ref: &str) -> Option<String> {
        let sims = self.registry.sims();
        if sims.contains_key(device_ref) {
            return Some(device_ref.to_string());
        }
        sims.iter()
            .find(|(_, s)| s.device_name == device_ref || s.matches_id(device_ref))
            .map(|(a, _)| a.clone())
    }
}
