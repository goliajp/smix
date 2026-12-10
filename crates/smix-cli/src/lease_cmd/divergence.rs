use super::*;

/// What the tree underfoot still holds that this machine's ledgers record
/// differently. Read only to say so: a tree's book is written by whatever
/// smix it last ran, and it decides nothing.
pub(crate) struct Divergences {
    pub(super) checkout: Option<CheckoutLedgers>,
    pub(super) rows: Vec<LedgerDivergence>,
}

impl Divergences {
    pub(crate) fn read(leases: &LeaseDir) -> Self {
        let checkout = std::env::current_dir()
            .ok()
            .and_then(|cwd| CheckoutLedgers::discover(&cwd));
        let rows = match &checkout {
            // a comparison that could not be made is said, and does not stop
            // the verb asked for: some of them are how a broken ledger is fixed
            Some(c) => store::survey(leases, c).unwrap_or_else(|e| {
                eprintln!("warning: {c} could not be compared with {leases}: {e}");
                Vec::new()
            }),
            None => Vec::new(),
        };
        Self { checkout, rows }
    }

    /// Say each disagreement on stderr, for one device or for all.
    pub(crate) fn say(&self, leases: &LeaseDir, only: Option<&str>) {
        let Some(c) = &self.checkout else { return };
        let rows: Vec<&LedgerDivergence> = self
            .rows
            .iter()
            .filter(|d| only.is_none_or(|id| d.device_id() == id))
            .collect();
        if rows.is_empty() {
            return;
        }
        let tree = c
            .path()
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap_or(c.path());
        eprintln!();
        for d in rows {
            let written = c
                .ledger_path(d.device_id())
                .ok()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
                .map(|t| {
                    chrono::DateTime::<chrono::Local>::from(t)
                        .format("%Y-%m-%d %H:%M:%S %:z")
                        .to_string()
                });
            eprintln!(
                "{}",
                divergence_note(
                    d,
                    &c.to_string(),
                    tree,
                    &leases.to_string(),
                    written.as_deref()
                )
            );
        }
    }
}
