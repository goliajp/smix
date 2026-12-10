//! A device command that fails with a sentence says whose failure it is.
//!
//! The `smix sim` commands printed `cause: "unknown"` for an identifier
//! that is none, an alias nobody registered and a directory that could not
//! be written alike: the sentence was there and nobody had read where it
//! was built. A row is one place a sentence is built, driven to with the
//! real binary; the rows of each command group are in a file of their own.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Output;

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;

/// A physical iPhone's identifier, made up.
pub(super) const PHONE: &str = "00008999-000A11C0FFEE007E";
/// A simulator's identifier, made up.
pub(super) const SIMULATOR: &str = "00000000-0000-4000-8000-0000000D0A11";

/// What a command printed, and the sentence it is held to.
pub(super) struct Driven {
    pub(super) out: Output,
    pub(super) said: String,
}

/// One place a sentence is built: where, whose failure it is, and how to
/// get there.
pub(super) struct Row {
    pub(super) origin: &'static str,
    pub(super) cause: &'static str,
    pub(super) drive: fn() -> Driven,
}

/// Drive every row and hold each to its cause and its sentence; the
/// number driven.
pub(super) fn drive(rows: &[Row]) -> usize {
    let mut driven = 0;
    // every row is driven before any is judged, so one run names them all
    let mut wrong = Vec::new();
    for row in rows {
        let Driven { out, said } = (row.drive)();
        let what = row.origin;
        if out.status.code() != Some(1) {
            wrong.push(format!("{what}: {:?}: {}", out.status, text(&out)));
            continue;
        }
        let printed = object(&out, what);
        assert_eq!(printed["ok"], false, "{what}: {printed}");
        if printed["message"] != said.as_str() {
            wrong.push(format!("{what}: said {} for {said:?}", printed["message"]));
        }
        if printed["cause"] != row.cause {
            let cause = &printed["cause"];
            wrong.push(format!("{what}: cause {cause} for {:?}", row.cause));
        }
        driven += 1;
    }
    assert_eq!(wrong, Vec::<String>::new(), "{}", wrong.join("\n"));
    driven
}

pub(super) fn set(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}
