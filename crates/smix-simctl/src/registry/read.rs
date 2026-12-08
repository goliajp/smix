use super::*;

impl SimRegistry {
    /// Read every registered sim.
    ///
    /// `path` may be the `.smix` directory or a legacy `sims.json`
    /// inside it; both land on the same store.
    pub fn load(path: &Path) -> Result<Self, RegistryError> {
        let Some(store) = read_store(path)? else {
            return Ok(Self::default());
        };
        let mut sims = BTreeMap::new();
        for alias in store.sims().list() {
            let sim: RegisteredSim = store
                .sims()
                .get_json(&alias)
                .map_err(|e| RegistryError::Malformed {
                    path: path.display().to_string(),
                    detail: e.to_string(),
                })?
                .ok_or_else(|| RegistryError::Malformed {
                    path: path.display().to_string(),
                    detail: format!("`{alias}` vanished between listing and reading"),
                })?;
            sims.insert(alias, sim);
        }
        Ok(Self { sims })
    }

    /// Where device facts live: this machine, not this checkout.
    ///
    /// A simulator is an operating-system object. Its UDID, its runtime
    /// version, whether it is booted and who booted it do not change
    /// when you `cd` — so storing them per checkout means four trees on
    /// one machine each hold their own answer, which is what they do
    /// today. On 2026-08-11 two of them held a lease on the same
    /// simulators, and a runner on port 22087 was simultaneously on the
    /// books and invisible: the rule says check the owner before
    /// touching a runner, and the checkout doing the checking was not
    /// the one holding the record.
    ///
    /// `$XDG_DATA_HOME/smix` or `~/.local/share/smix`, which is where
    /// the runner tree and its version stamp already live — machine
    /// scope is not a new idea here, it was just not used for this.
    ///
    /// `None` when neither variable is set, which is the same condition
    /// under which the runner tree has no home either; the caller falls
    /// back to the checkout and says so.
    pub fn machine_dir() -> Option<PathBuf> {
        smix_lease::store::machine_root().map(|r| r.join("devices"))
    }

    /// Every registry a read may draw on, in precedence order.
    ///
    /// `SMIX_SIMS_JSON` names one registry and means exactly that one:
    /// it is how a test works against a book of its own, and a
    /// machine-level fallback under it would let the real one leak in.
    ///
    /// Otherwise the machine registry first, then whatever checkout is
    /// underfoot. The checkout entry keeps books written before this
    /// move working until `smix lease migrate` folds them in; nothing is
    /// ever written back to it.
    pub fn read_paths(start: &Path) -> Vec<PathBuf> {
        if let Some(p) = std::env::var_os("SMIX_SIMS_JSON") {
            return vec![PathBuf::from(p)];
        }
        let mut paths = Vec::new();
        if let Some(m) = Self::machine_dir() {
            paths.push(m);
        }
        if let Some(c) = Self::discover(start) {
            paths.push(c);
        }
        paths
    }

    /// Read every registry that applies and fold them into one.
    ///
    /// A source that will not open is skipped rather than fatal: one
    /// corrupt book must not strand the devices recorded in the others.
    /// Which is why this returns a value and not a `Result` — there is
    /// no failure here other than "nothing was readable anywhere", and
    /// that is an empty registry, which reads the same as a machine
    /// where nothing has been registered yet.
    pub fn open_all(start: &Path) -> MergedRegistry {
        // `SMIX_SIMS_JSON` names one registry and means exactly that one:
        // there is no machine/checkout split to report, and calling the
        // caller's own choice "unmigrated" would be advice to move a book
        // they put where they wanted it.
        if let Some(p) = std::env::var_os("SMIX_SIMS_JSON") {
            let path = PathBuf::from(p);
            let registry = Self::load(&path).unwrap_or_default();
            let sources = registry
                .sims
                .keys()
                .map(|a| (a.clone(), Source::Named(path.clone())))
                .collect();
            return MergedRegistry {
                registry,
                unmigrated: BTreeMap::new(),
                sources,
                diverged: BTreeMap::new(),
            };
        }
        let machine = Self::machine_dir();
        let checkouts: Vec<PathBuf> = Self::discover(start).into_iter().collect();
        Self::open_books(machine.as_deref(), &checkouts)
    }

    /// Fold this machine's registry and the checkout books named here.
    ///
    /// The machine is the authority (§9 #9). Checkout books are merged
    /// among themselves the way they always were — they have no order —
    /// and then may add only aliases the machine does not hold. An alias
    /// both hold for the same device keeps the machine's row, with
    /// destructive consent narrowed if the checkout withheld it (a stop,
    /// which is a power a checkout keeps). An alias both hold for
    /// different devices goes into [`MergedRegistry::diverged`] and is
    /// refused at resolution; the checkout's row does not enter the view
    /// under any name, because a suffixed alias is a name nobody gave.
    ///
    /// A book that will not open is skipped and said; one corrupt file strands no other.
    pub fn open_books(machine: Option<&Path>, checkouts: &[PathBuf]) -> MergedRegistry {
        let machine = machine.and_then(|m| Self::load_or_say(m).map(|r| (m.to_path_buf(), r)));
        let mut books: Vec<(PathBuf, Self)> = checkouts
            .iter()
            .flat_map(|c| Self::checkout_books(c))
            .collect();
        books.sort_by(|a, b| a.0.cmp(&b.0));
        Self::combine(machine, books)
    }

    /// The books a checkout's `.smix` holds, read without writing.
    ///
    /// A pre-store `sims.json` and a store written by an older smix are
    /// two books, read separately so a disagreement can name the file.
    /// Neither is opened for writing: reading one used to create a store
    /// in the checkout and import the JSON into it, which put device
    /// facts back into a checkout on every read.
    fn checkout_books(path: &Path) -> Vec<(PathBuf, Self)> {
        let dir = smix_dir(path);
        let mut out = Vec::new();
        if dir.join("kv").is_dir()
            && let Ok(store) = smix_store::Store::open(&dir)
        {
            let mut sims = BTreeMap::new();
            for alias in store.sims().list() {
                if let Ok(Some(sim)) = store.sims().get_json::<RegisteredSim>(&alias) {
                    sims.insert(alias, sim);
                }
            }
            out.push((dir.clone(), Self { sims }));
        }
        let legacy = dir.join("sims.json");
        if let Ok(bytes) = std::fs::read(&legacy)
            && let Ok(doc) = serde_json::from_slice::<LegacyBook>(&bytes)
        {
            out.push((legacy, Self { sims: doc.sims }));
        }
        out
    }

    /// The pure half of [`Self::open_books`]: already-read books in,
    /// one view out.
    fn combine(machine: Option<(PathBuf, Self)>, books: Vec<(PathBuf, Self)>) -> MergedRegistry {
        let (mpath, mut mreg) = match machine {
            Some((p, r)) => (Some(p), r),
            None => (None, Self::default()),
        };
        let mut sources: BTreeMap<String, Source> = BTreeMap::new();
        if let Some(p) = &mpath {
            for alias in mreg.sims.keys() {
                sources.insert(alias.clone(), Source::Machine(p.clone()));
            }
        }
        let mut diverged: BTreeMap<String, Divergence> = BTreeMap::new();
        let mut rest: Vec<Self> = Vec::new();
        let mut rest_paths: Vec<(PathBuf, Self)> = Vec::new();
        for (path, book) in books {
            let mut kept = BTreeMap::new();
            for (alias, sim) in book.sims {
                match (mreg.sims.get_mut(&alias), &mpath) {
                    (Some(own), _) if own.udid.eq_ignore_ascii_case(&sim.udid) => {
                        own.destructive_opt_in = own.destructive_opt_in && sim.destructive_opt_in;
                    }
                    (Some(own), Some(mp)) => {
                        diverged
                            .entry(alias)
                            .or_insert_with(|| Divergence {
                                machine: (mp.clone(), own.udid.clone()),
                                checkouts: Vec::new(),
                            })
                            .checkouts
                            .push((path.clone(), sim.udid));
                    }
                    _ => {
                        kept.insert(alias, sim);
                    }
                }
            }
            rest_paths.push((path.clone(), Self { sims: kept.clone() }));
            rest.push(Self { sims: kept });
        }
        let checkout_only = Self::merge(rest);
        let on_machine: std::collections::BTreeSet<String> = mreg
            .sims
            .values()
            .map(|s| s.udid.to_ascii_uppercase())
            .collect();
        let mut unmigrated = BTreeMap::new();
        for (alias, sim) in checkout_only.sims {
            let from = rest_paths
                .iter()
                .find(|(_, b)| {
                    b.sims
                        .values()
                        .any(|s| s.udid.eq_ignore_ascii_case(&sim.udid))
                })
                .map(|(p, _)| p.clone())
                .unwrap_or_default();
            if mpath.is_some() && !on_machine.contains(&sim.udid.to_ascii_uppercase()) {
                unmigrated.insert(alias.clone(), from.clone());
            }
            sources.insert(alias.clone(), Source::Checkout(from));
            mreg.sims.insert(alias, sim);
        }
        MergedRegistry {
            registry: mreg,
            unmigrated,
            sources,
            diverged,
        }
    }

    /// Walk up from `start` looking for a `.smix` that holds a
    /// registry — either the store or a legacy `sims.json`.
    pub fn discover(start: &Path) -> Option<PathBuf> {
        let mut dir = Some(start);
        while let Some(d) = dir {
            let smix = d.join(".smix");
            if smix.join("sims.json").is_file() || smix.join("kv").is_dir() {
                return Some(smix);
            }
            dir = d.parent();
        }
        None
    }

    /// Resolve a device ref to the identifier its platform is addressed by.
    ///
    /// CoreSimulator-form input passes through whether or not it is
    /// registered. Otherwise the ref must match an alias key, a
    /// `deviceName`, or the registered identifier itself.
    ///
    /// That last one was missing until 2026-08-06, and [`Self::lookup`]
    /// had it — so the two disagreed about whether a device's own
    /// identifier names it. A real phone found the disagreement: an iOS
    /// device UDID is 25 characters, not CoreSimulator's 36, so it fell
    /// past the short-circuit into a search that never looked at the one
    /// field it matched. `smix runner forward --device 00008120-…` answered
    /// "unknown device ref" about a device that was registered right
    /// there in the file it was reading.
    pub fn resolve(&self, device_ref: &str) -> Result<String, RegistryError> {
        if is_udid(device_ref) {
            return Ok(device_ref.to_ascii_uppercase());
        }
        // Stored verbatim, returned verbatim. The value was already put
        // in its platform's form at registration by
        // [`canonical_identifier`]; upper-casing it a second time here is
        // what turned a registered `emulator-5554` into the
        // `EMULATOR-5554` that adb does not answer to.
        if let Some(sim) = self.sims.get(device_ref) {
            return Ok(sim.udid.clone());
        }
        if let Some(sim) = self
            .sims
            .values()
            .find(|s| s.device_name == device_ref || s.udid.eq_ignore_ascii_case(device_ref))
        {
            return Ok(sim.udid.clone());
        }
        // Deduplicated: an alias and a device name are commonly the same
        // word, and "one of the recorded aliases: phone, phone" reads as
        // a bug in the tool rather than a list of choices.
        let mut known: Vec<String> = Vec::with_capacity(self.sims.len() * 2);
        for (alias, sim) in &self.sims {
            for name in [alias, &sim.device_name] {
                if !known.iter().any(|k| k == name) {
                    known.push(name.clone());
                }
            }
        }
        Err(RegistryError::UnknownDevice {
            device_ref: device_ref.to_string(),
            known,
        })
    }

    /// Every alias and what it points at.
    pub fn all(&self) -> impl Iterator<Item = (&str, &RegisteredSim)> {
        self.sims.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Add or replace one entry. For merging and for tests; the
    /// registering path goes through `register`, which also writes.
    pub fn insert(&mut self, alias: impl Into<String>, sim: RegisteredSim) {
        self.sims.insert(alias.into(), sim);
    }

    /// Every registered sim, keyed by alias.
    pub fn sims(&self) -> &BTreeMap<String, RegisteredSim> {
        &self.sims
    }

    /// Look up a [`RegisteredSim`] by alias key, device name, or UDID.
    /// Returns `None` if no entry matches any of the three. Mirrors
    /// [`Self::resolve`]'s match precedence so cli callers can fetch
    /// the full spec (e.g. `locale` field) after they already resolved
    /// the UDID.
    pub fn lookup(&self, device_ref: &str) -> Option<&RegisteredSim> {
        if let Some(sim) = self.sims.get(device_ref) {
            return Some(sim);
        }
        self.sims
            .values()
            .find(|sim| sim.device_name == device_ref || sim.udid.eq_ignore_ascii_case(device_ref))
    }
}
