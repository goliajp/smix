use super::fold::Folding;
use super::*;

/// A row of a checkout's book, and which book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookRow {
    /// The alias this machine has for the device.
    pub alias: String,
    /// The device's identifier.
    pub udid: String,
    /// The book.
    pub book: PathBuf,
}

/// What a migration did, per alias.
///
/// Reported rather than summarised as a count. A migration is a one-way
/// door and the thing somebody needs afterwards is the ability to look
/// up one device by name and see what happened to it.
#[derive(Debug, Default, Clone)]
pub struct MigrationReport {
    /// Aliases the destination did not have.
    pub added: Vec<String>,
    /// Aliases that were already there, pointing at the same device.
    pub unchanged: Vec<String>,
    /// Aliases of simulators and emulators that were already there and
    /// whose record of the opt-in, which gates nothing, was narrowed. Never
    /// a phone's: a migration changes no answer this machine gave.
    pub narrowed: Vec<String>,
    /// Phones recorded as refused though the book they came from allowed
    /// destructive actions: an opt-in is not carried over.
    pub opt_ins_left: Vec<BookRow>,
    /// Phones this machine allows destructive actions on and a book
    /// refuses: left as they are here.
    pub refusals_left: Vec<BookRow>,
    /// Sources that opened and held nothing.
    pub empty: Vec<PathBuf>,
    /// Sources that would not open, and why.
    pub unreadable: Vec<(PathBuf, String)>,
}

impl SimRegistry {
    /// All registered sims, keyed by alias.
    /// Fold several registries into one, losing nothing.
    ///
    /// Four checkouts on this machine each keep their own, and merging
    /// them is a one-way door: whatever this drops, the tree that was
    /// relying on it stops working, and nobody can tell which of the
    /// four to look in. So the rules are chosen to be safe, not tidy.
    ///
    /// - **Two aliases for one device: keep both.** An alias is how
    ///   somebody types a device's name. Dropping one breaks whatever
    ///   script used it; a duplicate is noise.
    /// - **Conflicting destructive consent: take the stricter.**
    ///   Consent is a per-device authorisation (§9 #1), and merging two
    ///   books is not a moment to widen it. Granting it again is one
    ///   command; un-wiping a phone is not a command at all. No book's
    ///   consent counts for a phone here in any case
    ///   ([`MergedRegistry::consent`]).
    /// - **Same alias, different devices: keep both**, the later one
    ///   under a suffixed alias. Silently overwriting means one tree's
    ///   alias stops resolving with no way to know which.
    ///
    /// Order-independent for the facts that matter: four checkouts have
    /// no natural order, and a merge that depends on read order changes
    /// when somebody renames a directory.
    pub fn merge(sources: impl IntoIterator<Item = Self>) -> Self {
        let mut out: BTreeMap<String, RegisteredSim> = BTreeMap::new();
        // Sorted, so the result cannot depend on which tree was read
        // first.
        let mut incoming: Vec<(String, RegisteredSim)> = sources
            .into_iter()
            .flat_map(|r| r.sims.into_iter())
            .collect();
        incoming.sort_by(|a, b| (&a.0, &a.1.udid).cmp(&(&b.0, &b.1.udid)));

        for (alias, sim) in incoming {
            match out.get_mut(&alias) {
                None => {
                    out.insert(alias, sim);
                }
                Some(existing) if existing.udid == sim.udid => {
                    // Same device under the same name: the only thing
                    // that can differ is consent, and it narrows.
                    existing.destructive_opt_in =
                        existing.destructive_opt_in.and(sim.destructive_opt_in);
                }
                Some(_) => {
                    // Same name, different device. Both survive; the
                    // second takes a suffix derived from its UDID so the
                    // name is stable across merges rather than depending
                    // on how many collisions came before it.
                    let short = sim.udid.chars().take(8).collect::<String>().to_lowercase();
                    out.insert(format!("{alias}-{short}"), sim);
                }
            }
        }
        Self { sims: out }
    }

    /// Fold `sources` into the registry at `into`, keeping every alias.
    ///
    /// The books merge among themselves by [`Self::merge`]'s rules. What
    /// this machine has stays as it is: its aliases, the device each names,
    /// and whether destructive actions are allowed on a phone, in both
    /// directions. A phone it does not hold is recorded as refused, whatever
    /// the book says; another name for one it holds takes the phone's answer
    /// here. A book's alias this machine gives to another device is recorded
    /// under a suffixed name.
    ///
    /// The sources are read and left alone. Somebody who has to go back to
    /// a smix from before device records became machine-scoped must still
    /// find their registry where they left it — and a migration that
    /// deletes what it has just copied has no way to be run twice by
    /// somebody who is not sure whether it worked.
    ///
    /// The registry at `into` is held from the read to the last write, and
    /// only rows this adds or narrows are written: a change somebody else
    /// makes comes wholly before or after.
    pub fn migrate(into: &Path, sources: &[PathBuf]) -> Result<MigrationReport, RegistryError> {
        Self::migrate_inner(into, sources, true)
    }

    /// What [`Self::migrate`] would do, having done nothing.
    ///
    /// The same function with the write skipped, rather than a second
    /// one that works the answer out again — a rehearsal with its own
    /// copy of the rules reports on its copy.
    ///
    /// # Errors
    ///
    /// As [`Self::migrate`], minus the ones only a write can raise.
    pub fn migrate_dry_run(
        into: &Path,
        sources: &[PathBuf],
    ) -> Result<MigrationReport, RegistryError> {
        Self::migrate_inner(into, sources, false)
    }

    fn migrate_inner(
        into: &Path,
        sources: &[PathBuf],
        commit: bool,
    ) -> Result<MigrationReport, RegistryError> {
        let mut report = MigrationReport::default();
        // before `into` is held, which a source may be waiting behind
        let books = Self::read_sources(sources, &mut report);
        let store = if commit && !books.is_empty() {
            Some(open_store(into)?)
        } else {
            read_store(into)?
        };
        let own = match &store {
            Some(store) => Self::rows_in(store, into)?,
            None => Self::default(),
        };

        let mut folding = Folding::onto(own);
        let rest = books
            .iter()
            .map(|(path, book)| Self {
                sims: folding.not_here(&book.without(store_beside(path, &books))),
            })
            .collect::<Vec<_>>();
        for (alias, sim) in Self::merge(rest).sims {
            folding.add(&alias, sim);
        }
        folding.report_books(&books, &mut report);
        if commit && let Some(store) = &store {
            for alias in report.narrowed.iter().chain(&report.added) {
                Self::put_row(store, into, alias, &folding.now.sims[alias])?;
            }
        }
        Ok(report)
    }

    /// Every book at `sources` that holds something; the sources that hold
    /// nothing or do not read are named in `report`.
    fn read_sources(sources: &[PathBuf], report: &mut MigrationReport) -> Vec<(PathBuf, Self)> {
        let mut books = Vec::new();
        for src in sources {
            match Self::books_at(src) {
                Ok(read) if read.iter().all(|(_, b)| b.sims.is_empty()) => {
                    report.empty.push(src.clone());
                }
                Ok(read) => books.extend(read),
                // Named, not fatal. One book nobody can open must not
                // strand the devices recorded in the others — and the
                // path is what somebody needs in order to go look.
                Err(e) => report.unreadable.push((src.clone(), e.to_string())),
            }
        }
        books
    }

    /// The store in a checkout's `.smix` and the `sims.json` beside it, as
    /// two books, read without writing: folding the file into the store
    /// would leave rows there that the checkout did not write.
    fn books_at(path: &Path) -> Result<Vec<(PathBuf, Self)>, RegistryError> {
        let dir = smix_dir(path);
        let mut books = Vec::new();
        if let Some(store) = smix_store::Store::open_existing(&dir).map_err(io_at(&dir))? {
            books.push((dir.clone(), Self::rows_in(&store, &dir)?));
        }
        let file = import::file_beside(&dir);
        if file.is_file() {
            let bytes = std::fs::read(&file).map_err(io_at(&file))?;
            let book = serde_json::from_slice::<LegacyBook>(&bytes);
            let book = book.map_err(|e| RegistryError::Malformed {
                path: file.display().to_string(),
                detail: e.to_string(),
            })?;
            books.push((file, Self { sims: book.sims }));
        }
        Ok(books)
    }

    /// These rows, less the aliases `newer` has.
    fn without(&self, newer: Option<&Self>) -> Self {
        let mut left = self.clone();
        left.sims
            .retain(|alias, _| newer.is_none_or(|n| !n.sims.contains_key(alias)));
        left
    }
}

/// The store among `books` that the `sims.json` at `file` lies beside: what
/// both have under one alias is the store's, which was written later.
fn store_beside<'a>(file: &Path, books: &'a [(PathBuf, SimRegistry)]) -> Option<&'a SimRegistry> {
    let store = books
        .iter()
        .find(|(p, _)| Some(p.as_path()) == file.parent());
    store.map(|(_, book)| book)
}
