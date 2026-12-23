//! A migration's rows, worked out against what this machine holds.

use super::*;

/// This machine's rows while books are folded onto them.
pub(super) struct Folding {
    /// The rows before the first book.
    own: SimRegistry,
    /// The rows as they will be recorded.
    pub(super) now: SimRegistry,
    added: Vec<String>,
    narrowed: Vec<String>,
}

impl Folding {
    pub(super) fn onto(own: SimRegistry) -> Self {
        Self {
            now: own.clone(),
            own,
            added: Vec::new(),
            narrowed: Vec::new(),
        }
    }

    /// The rows of `book` this machine does not have under the same alias
    /// for the same device. Of one it has, only the opt-in of a simulator
    /// or an emulator is narrowed, which gates nothing.
    pub(super) fn not_here(&mut self, book: &SimRegistry) -> BTreeMap<String, RegisteredSim> {
        let mut rest = BTreeMap::new();
        for (alias, sim) in book.sims() {
            let same = |own: &&mut RegisteredSim| own.matches_id(&sim.udid);
            let Some(own) = self.now.sims.get_mut(alias).filter(same) else {
                rest.insert(alias.clone(), sim.clone());
                continue;
            };
            let phone = self
                .own
                .held(&sim.udid)
                .is_some_and(|h| h.physical.is_some());
            if !phone && own.destructive_opt_in.is_on() && !sim.destructive_opt_in.is_on() {
                own.destructive_opt_in = RowOptIn::default();
                self.narrowed.push(alias.clone());
            }
        }
        rest
    }

    /// Record a book's row, under `alias` or, when this machine gives that
    /// to another device, under a name with the identifier's start after it.
    pub(super) fn add(&mut self, alias: &str, sim: RegisteredSim) {
        let short = sim.udid.chars().take(8).collect::<String>();
        let suffix = short.to_lowercase();
        let mut name = alias.to_string();
        while let Some(taken) = self.now.sims.get(&name) {
            if taken.matches_id(&sim.udid) {
                return;
            }
            name = format!("{name}-{suffix}");
        }
        let mut sim = self.own.arriving(sim);
        if !sim.kind.is_physical()
            && let Some(held) = self.now.held(&sim.udid)
            && held.recorded.on.is_empty()
        {
            sim.destructive_opt_in = RowOptIn::default();
        }
        self.now.sims.insert(name.clone(), sim);
        self.added.push(name);
    }

    /// Say what became of the rows of `books`.
    pub(super) fn report_books(
        &mut self,
        books: &[(PathBuf, SimRegistry)],
        report: &mut MigrationReport,
    ) {
        let says = |udid: &str, allowed: bool| {
            books.iter().find(|(_, book)| {
                book.rows_of(udid)
                    .any(|(_, row)| row.destructive_opt_in.is_on() == allowed)
            })
        };
        let left = |alias: &str, udid: &str, book: &Path| BookRow {
            alias: alias.to_string(),
            udid: udid.to_string(),
            book: book.to_path_buf(),
        };
        for alias in &self.added {
            let row = &self.now.sims[alias];
            let granting_book = || {
                books.iter().find(|(_, book)| {
                    book.sims.get(alias).is_some_and(|source| {
                        source.matches_id(&row.udid) && source.destructive_opt_in.is_on()
                    })
                })
            };
            if row.kind.is_physical()
                && !row.destructive_opt_in.is_on()
                && let Some((book, _)) = granting_book()
            {
                report.opt_ins_left.push(left(alias, &row.udid, book));
            }
        }
        let mut told = std::collections::BTreeSet::new();
        for (alias, row) in self.own.all() {
            if self.own.answer_for(&row.udid).is_on()
                && let Some((book, _)) = says(&row.udid, false)
                && told.insert(canonical_identifier(row.kind, &row.udid))
            {
                report.refusals_left.push(left(alias, &row.udid, book));
            }
        }
        report.added.append(&mut self.added);
        report.narrowed.append(&mut self.narrowed);
        let kept = self
            .own
            .sims
            .keys()
            .filter(|a| !report.narrowed.contains(a));
        report.unchanged.extend(kept.cloned());
    }
}
