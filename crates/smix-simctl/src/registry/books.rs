//! This machine's registry and the old books of checkouts, as one view.

use super::*;

impl SimRegistry {
    /// Fold this machine's registry and the checkout books named here.
    ///
    /// The machine is the authority (§9 #9). Checkout books are merged
    /// among themselves the way they always were — they have no order —
    /// and then may add only aliases the machine does not hold. An alias
    /// both hold for the same device keeps the machine's row; a checkout
    /// that refuses a phone there is kept beside the rows as a stop, which
    /// is a power a checkout keeps. An alias both hold for different
    /// devices goes into [`MergedRegistry::diverged`] and is refused at
    /// resolution, and the checkout's row enters under no name. An alias
    /// only a checkout has for a phone of this machine's is another name
    /// for that phone, whatever kind the checkout calls it.
    ///
    /// A book that will not open is skipped and said; one corrupt file strands no other.
    pub fn open_books(machine: Option<&Path>, checkouts: &[PathBuf]) -> MergedRegistry {
        let mut books: Vec<(PathBuf, Self)> = checkouts
            .iter()
            .flat_map(|c| Self::checkout_books(c))
            .collect();
        books.sort_by(|a, b| a.0.cmp(&b.0));
        let own = match machine {
            Some(path) => MergedRegistry::of_book(path, Source::Machine),
            None => MergedRegistry::default(),
        };
        own.beside_books(machine, books)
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
        let legacy = import::file_beside(&dir);
        if let Ok(bytes) = std::fs::read(&legacy)
            && let Ok(doc) = serde_json::from_slice::<LegacyBook>(&bytes)
        {
            out.push((legacy, Self { sims: doc.sims }));
        }
        out
    }
}

impl MergedRegistry {
    /// The view of the registry at `path` alone, as `source` names it. One
    /// that does not load is empty, and said to be unread.
    pub(super) fn of_book(path: &Path, source: impl Fn(PathBuf) -> Source) -> Self {
        match SimRegistry::load_or_say(path) {
            Ok(own) => Self::of_rows(own, path, source),
            Err(why) => Self {
                unread: Some((path.to_path_buf(), why)),
                ..Self::default()
            },
        }
    }

    /// This machine's registry at `path` and nothing else: no checkout's
    /// book, no environment, no working directory.
    ///
    /// # Errors
    ///
    /// As [`SimRegistry::load`].
    pub fn of_machine(path: &Path) -> Result<Self, RegistryError> {
        SimRegistry::load(path).map(|own| Self::of_rows(own, path, Source::Machine))
    }

    fn of_rows(own: SimRegistry, path: &Path, source: impl Fn(PathBuf) -> Source) -> Self {
        let sources = own.sims.keys().map(|a| (a.clone(), source(path.into())));
        Self {
            sources: sources.collect(),
            machine: own.clone(),
            registry: own,
            beside: said_allowed_beside(path),
            ..Self::default()
        }
    }

    /// This view of the machine's registry at `path` with the checkout
    /// `books` folded in.
    fn beside_books(mut self, path: Option<&Path>, books: Vec<(PathBuf, SimRegistry)>) -> Self {
        let mut rest: Vec<(PathBuf, SimRegistry)> = Vec::new();
        for (book, rows) in books {
            let kept = rows
                .sims
                .into_iter()
                .filter_map(|(alias, sim)| self.set_beside(path, &book, alias, sim))
                .collect();
            rest.push((book, SimRegistry { sims: kept }));
        }
        let whose = |id: &str| {
            let holder = rest.iter().find(|(_, b)| b.rows_of(id).next().is_some());
            holder.map(|(p, _)| p.clone()).unwrap_or_default()
        };
        for (alias, sim) in SimRegistry::merge(rest.iter().map(|(_, b)| b.clone())).sims {
            let from = whose(&sim.udid);
            if path.is_some() && self.unread.is_none() && self.machine.held(&sim.udid).is_none() {
                self.unmigrated.insert(alias.clone(), from.clone());
            }
            self.sources.insert(alias.clone(), Source::Checkout(from));
            self.registry.sims.insert(alias, self.machine.arriving(sim));
        }
        self
    }

    /// Set one row of a checkout's `book` beside the machine's: given back
    /// when this machine does not have the alias, noted when it does.
    fn set_beside(
        &mut self,
        path: Option<&Path>,
        book: &Path,
        alias: String,
        sim: RegisteredSim,
    ) -> Option<(String, RegisteredSim)> {
        let Some(own) = self.machine.sims.get(&alias) else {
            return Some((alias, sim));
        };
        if !own.matches_id(&sim.udid) {
            let machine = (path.unwrap_or(Path::new("")).into(), own.udid.clone());
            let divergence = self.diverged.entry(alias).or_insert_with(|| Divergence {
                machine,
                checkouts: Vec::new(),
            });
            divergence.checkouts.push((book.to_path_buf(), sim.udid));
        } else if !sim.destructive_opt_in.is_on() {
            self.withheld.push(Withheld {
                udid: sim.udid,
                alias,
                book: book.to_path_buf(),
            });
        }
        None
    }
}
