//! Whatever order the registry's commands are run in, a phone is open after
//! a grant and nothing else: not after a migration from a book that allows,
//! not after a registration, not after the `sims.json` beside the registry
//! is folded in.

use super::phone_books::{NAME, PHONE, allowed, file, inside, outside, phone, register};
use smix_simctl::registry::SimRegistry;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Grant,
    Revoke,
    Unregister,
    Register,
    RegisterSecond,
    Migrate,
}

const STEPS: [Step; 6] = [
    Step::Grant,
    Step::Revoke,
    Step::Unregister,
    Step::Register,
    Step::RegisterSecond,
    Step::Migrate,
];

#[derive(Clone, Copy, Debug)]
struct Start {
    /// A `sims.json` that allows lies beside this machine's registry.
    file_beside: bool,
    /// The alias the checkout's book has for the phone.
    book_alias: &'static str,
    book_allows: bool,
    registered: bool,
    /// How many steps an order has at most.
    longest: usize,
}

/// This machine's aliases of the phone.
fn aliases(machine: &Path) -> Vec<String> {
    let own = SimRegistry::load(machine).expect("loads");
    own.all()
        .filter(|(_, row)| row.udid == PHONE)
        .map(|(alias, _)| alias.to_string())
        .collect()
}

/// Run `step`; whether the phone is open after it, when it was `open`.
fn run(step: Step, machine: &Path, book: &Path, open: bool) -> bool {
    match step {
        Step::Grant => SimRegistry::allow_destructive(machine, PHONE).is_ok() || open,
        Step::Revoke => SimRegistry::revoke_destructive(machine, PHONE).is_err() && open,
        Step::Unregister => {
            let held = aliases(machine);
            let Some(first) = held.first() else {
                return open;
            };
            SimRegistry::unregister(machine, first).expect("forgets");
            // with its last name the machine holds the phone no more
            held.len() > 1 && open
        }
        Step::Register => {
            register(machine, "phone", PHONE);
            open
        }
        Step::RegisterSecond => {
            register(machine, "second", PHONE);
            open
        }
        Step::Migrate => {
            SimRegistry::migrate(machine, &[book.to_path_buf()]).expect("migrates");
            open
        }
    }
}

fn check(machine: &Path, book: &Path, open: bool, order: &[Step], start: Start) {
    let held = aliases(machine);
    let open = open && !held.is_empty();
    let names = held.iter().map(String::as_str).chain([NAME, PHONE]);
    let names: Vec<&str> = names.collect();
    let here = outside(machine);
    let there = inside(machine, book);
    let withheld = !start.book_allows && held.iter().any(|name| name == start.book_alias);
    for name in &names {
        assert_eq!(allowed(&here, name), open, "{name}: {order:?}, {start:?}");
    }
    for name in names.into_iter().chain([start.book_alias]) {
        let said = allowed(&there, name);
        assert_eq!(
            said,
            open && !withheld,
            "{name} in the checkout: {order:?}, {start:?}"
        );
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the temp dir is writable");
    for entry in std::fs::read_dir(from).expect("reads") {
        let entry = entry.expect("reads");
        let into = to.join(entry.file_name());
        if entry.file_type().expect("a type").is_dir() {
            copy(&entry.path(), &into);
        } else {
            std::fs::copy(entry.path(), into).expect("copies");
        }
    }
}

/// Run every order that begins with `order`, from the registry it left at
/// `machine`; how many were run.
fn longer(machine: &Path, book: &Path, open: bool, order: &mut Vec<Step>, start: Start) -> usize {
    let mut ran = 0;
    for (i, step) in STEPS.into_iter().enumerate() {
        let next = machine.with_file_name(format!("after-{}-{i}", order.len() + 1));
        let _ = std::fs::remove_dir_all(&next);
        copy(machine, &next);
        order.push(step);
        let open = run(step, &next, book, open);
        check(&next, book, open, order, start);
        ran += 1;
        if order.len() < start.longest {
            ran += longer(&next, book, open, order, start);
        }
        order.pop();
    }
    ran
}

fn every_order(start: Start) -> usize {
    let root = tempfile::tempdir().expect("temp root");
    let book = root.path().join("checkout");
    file(&book, &[(start.book_alias, phone(start.book_allows))]);
    let machine = root.path().join("machine");
    std::fs::create_dir_all(&machine).expect("the temp dir is writable");
    if start.registered {
        register(&machine, "phone", PHONE);
    }
    if start.file_beside {
        file(&machine, &[("in-the-file", phone(true))]);
    }
    longer(&machine, &book, false, &mut Vec::new(), start)
}

#[test]
fn a_phone_is_open_exactly_after_a_grant_nothing_took_back() {
    let mut starts = Vec::new();
    for file_beside in [false, true] {
        for book_alias in ["phone", "old"] {
            for registered in [false, true] {
                // one start with the file and one without run the longest
                // orders; each order costs a store opened and synced a few times
                let full = if file_beside {
                    book_alias == "old" && !registered
                } else {
                    book_alias == "phone" && registered
                };
                starts.push(Start {
                    file_beside,
                    book_alias,
                    book_allows: true,
                    registered,
                    longest: if full { 4 } else { 3 },
                });
            }
        }
    }
    starts.extend([
        Start {
            file_beside: false,
            book_alias: "phone",
            book_allows: false,
            registered: true,
            longest: 3,
        },
        Start {
            file_beside: true,
            book_alias: "old",
            book_allows: false,
            registered: false,
            longest: 3,
        },
    ]);
    let ran: Vec<usize> = std::thread::scope(|s| {
        let each = starts.iter().map(|start| s.spawn(|| every_order(*start)));
        let each: Vec<_> = each.collect();
        each.into_iter()
            .map(|t| t.join().expect("every order holds"))
            .collect()
    });
    // 6 + 36 + 216 orders, and 1296 more where they have four steps
    let want: Vec<usize> = starts
        .iter()
        .map(|start| if start.longest == 4 { 1554 } else { 258 })
        .collect();
    assert_eq!(ran, want);
    assert_eq!(ran.iter().sum::<usize>(), 2 * 1554 + 8 * 258);
}
