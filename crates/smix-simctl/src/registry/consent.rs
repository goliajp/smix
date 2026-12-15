//! Whether destructive actions may run on a device: one answer for the
//! device, whatever name it is asked by.

use super::*;

/// One row's own record of the opt-in.
///
/// Not the device's answer: that is [`MergedRegistry::consent`], and a row
/// cannot be read for it outside this module. `Default` is a row with no
/// opt-in, the only one a caller can write down.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RowOptIn(bool);

impl RowOptIn {
    pub(super) const fn of(on: bool) -> Self {
        Self(on)
    }

    pub(super) const fn is_on(self) -> bool {
        self.0
    }

    pub(super) const fn and(self, other: Self) -> Self {
        Self(self.0 && other.0)
    }
}

/// What lets a destructive action run. Only [`MergedRegistry::consent`]
/// makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allowed {
    physical_grant: bool,
}

impl Allowed {
    /// Whether an opt-in was recorded for a physical device.
    #[must_use]
    pub const fn is_physical_grant(self) -> bool {
        self.physical_grant
    }
}

/// The answer for a device, from [`MergedRegistry::consent`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "a destructive action runs only on `Allowed`"]
pub enum Consent {
    /// Destructive actions may run: a simulator or an emulator this machine
    /// holds, or a phone under every one of whose names they are allowed.
    Allowed(Allowed),
    /// They may not, and why.
    Refused(Refusal),
    /// This machine's registry does not hold the device and no book calls
    /// it a phone. Neither allowed nor refused: go on only when the platform
    /// itself lists the device as a simulator or an emulator.
    Unregistered,
}

/// The aliases a device has, by whether each one's row carries the opt-in:
/// what is written down, for saying it. What may be done is
/// [`MergedRegistry::consent`]'s to answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordedOptIn {
    /// Aliases whose row carries it.
    pub on: Vec<String>,
    /// Aliases whose row does not.
    pub off: Vec<String>,
}

/// What a registry holds about one device.
pub(super) struct Held {
    /// The kind of the first row that calls it a phone: one is enough.
    pub(super) physical: Option<DeviceKind>,
    pub(super) recorded: RecordedOptIn,
}

impl Held {
    /// Whether the rows, every one, allow destruction on a phone.
    fn opens(&self) -> bool {
        self.physical.is_some() && self.recorded.off.is_empty()
    }
}

impl SimRegistry {
    /// The rows of the device `udid` identifies.
    pub(super) fn rows_of(&self, udid: &str) -> impl Iterator<Item = (&str, &RegisteredSim)> {
        self.all().filter(move |(_, row)| row.matches_id(udid))
    }

    /// What these rows hold about the device `udid` identifies.
    pub(super) fn held(&self, udid: &str) -> Option<Held> {
        let mut held: Option<Held> = None;
        for (alias, row) in self.rows_of(udid) {
            let held = held.get_or_insert_with(|| Held {
                physical: None,
                recorded: RecordedOptIn::default(),
            });
            let physical = row.kind.is_physical().then_some(row.kind);
            held.physical = held.physical.or(physical);
            match row.destructive_opt_in.is_on() {
                true => held.recorded.on.push(alias.to_string()),
                false => held.recorded.off.push(alias.to_string()),
            }
        }
        held
    }

    /// What a new row of the device `udid` identifies records: the answer
    /// the phone has here, and a refusal when these rows hold no such phone.
    pub(super) fn answer_for(&self, udid: &str) -> RowOptIn {
        RowOptIn(self.held(udid).is_some_and(|h| h.opens()))
    }

    /// `sim`, read from another book, as a row of this registry: a phone
    /// held here is a phone whatever that book calls it, and a phone's row
    /// takes the answer the phone has here.
    pub(super) fn arriving(&self, mut sim: RegisteredSim) -> RegisteredSim {
        if let Some(phone) = self.held(&sim.udid).and_then(|h| h.physical)
            && !sim.kind.is_physical()
        {
            sim.kind = phone;
        }
        if sim.kind.is_physical() {
            sim.destructive_opt_in = self.answer_for(&sim.udid);
        }
        sim
    }
}

impl MergedRegistry {
    /// Whether destructive actions may run on the device `device_ref`
    /// names, by an alias, a device name or an identifier.
    ///
    /// The answer is the device's. An opt-in counts in this machine's
    /// registry alone, and only when every name it has for the device
    /// carries it. The old book of a checkout gives none; it stops one when
    /// it refuses the device under a name this machine has for it too.
    pub fn consent(&self, device_ref: &str) -> Consent {
        let Some(named) = self.registry.lookup(device_ref) else {
            return Consent::Unregistered;
        };
        self.consent_for_id(&named.udid)
    }

    /// The same device consent for an already resolved platform identifier.
    pub fn consent_for_id(&self, udid: &str) -> Consent {
        let Some(held) = self.machine.held(udid) else {
            return self.not_held(udid);
        };
        let Some(kind) = held.physical else {
            return Consent::Allowed(Allowed {
                physical_grant: false,
            });
        };
        match self.refusal(udid, kind, held.recorded) {
            Some(why) => Consent::Refused(why),
            None => Consent::Allowed(Allowed {
                physical_grant: true,
            }),
        }
    }

    fn refusal(&self, udid: &str, kind: DeviceKind, recorded: RecordedOptIn) -> Option<Refusal> {
        let RecordedOptIn { on, off } = recorded;
        let allowed_here = off.is_empty();
        if !on.is_empty() && !allowed_here {
            return Some(Refusal::Mixed {
                allowing: on,
                refusing: off,
            });
        }
        let same = |id: &str| same_identifier(kind, id, udid);
        let stops: Vec<(PathBuf, String)> = self
            .withheld
            .iter()
            .filter(|w| same(&w.udid))
            .map(|w| (w.book.clone(), w.alias.clone()))
            .collect();
        if !stops.is_empty() {
            return Some(Refusal::ByACheckout {
                stops,
                allowed_here,
            });
        }
        if allowed_here {
            return None;
        }
        let beside = self.beside.as_ref();
        Some(
            match beside.filter(|(_, ids)| ids.iter().any(|id| same(id))) {
                Some((file, _)) => Refusal::NotTakenOver {
                    file: file.clone(),
                    alias: off.into_iter().next().unwrap_or_default(),
                },
                None => Refusal::NotGranted,
            },
        )
    }

    /// The answer for a device only a checkout's book has.
    fn not_held(&self, udid: &str) -> Consent {
        let phone = self
            .registry
            .rows_of(udid)
            .find(|(_, row)| row.kind.is_physical());
        let Some((alias, _)) = phone else {
            return Consent::Unregistered;
        };
        Consent::Refused(match (&self.unread, self.sources.get(alias)) {
            (Some((path, why)), _) => Refusal::MachineUnread {
                path: path.clone(),
                why: why.clone(),
            },
            (None, Some(Source::Checkout(book))) => Refusal::OnlyInACheckout(book.clone()),
            (None, Some(Source::Machine(_) | Source::Named(_) | Source::Literal) | None) => {
                Refusal::NotGranted
            }
        })
    }

    /// What is written down about the device `device_ref` names: in this
    /// machine's registry when it holds the device, in a checkout's book
    /// when only that does.
    #[must_use]
    pub fn recorded_opt_in(&self, device_ref: &str) -> Option<RecordedOptIn> {
        let udid = &self.registry.lookup(device_ref)?.udid;
        let held = self.machine.held(udid).or_else(|| self.registry.held(udid));
        held.map(|h| h.recorded)
    }

    /// The registry of this machine that could not be read, and why: a
    /// device it may hold is then answered as unregistered.
    #[must_use]
    pub fn unread(&self) -> Option<(&Path, &str)> {
        self.unread
            .as_ref()
            .map(|(path, why)| (path.as_path(), why.as_str()))
    }
}
