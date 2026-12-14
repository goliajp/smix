//! The reads a tool makes again: a stopped app's process leaves, and a
//! field an app keeps the value of takes the text, a moment after the
//! call that asked for it has returned. Each is read until it is what was
//! asked for or for [`smix_sdk::looked::BOUND`]; what was read last is the
//! answer. A field that has come to rest on other text than was typed is
//! answered at the second look that reads it, and so is one that reads the
//! text typed: an app can write its old value back after one look has read
//! the keys. A read that fails is not made again.

use std::future::Future;

use crate::read_back::FieldRead;
use smix_sdk::looked::{self, Ended, Looked};

/// Whether an app that was stopped is still running, read with `running`
/// until it is not, and how long that took.
pub async fn after_a_stop<Fut>(running: impl FnMut() -> Fut) -> Result<Looked<bool>, String>
where
    Fut: Future<Output = Result<bool, String>>,
{
    looked::until(running, |running| !*running).await
}

/// A field after `typed` went into it, read with `field` until it has
/// come to rest, with how the looking ended and how long it took. An empty field, its
/// placeholder and the start of the text are text still on its way in and
/// are looked at for the bound; other text is the answer once two looks in
/// a row read it, since a field that reformats what it is given goes on
/// reading so. A field with no value to read and one that shows its value
/// masked are not read again: more looks read the same.
pub async fn after_a_fill<Fut>(
    typed: &str,
    field: impl FnMut() -> Fut,
) -> Result<Looked<(FieldRead, Ended)>, String>
where
    Fut: Future<Output = Result<FieldRead, String>>,
{
    looked::until_kept_or_settled(
        field,
        |read| as_typed(read, typed),
        |read| !may_still_take(read, typed),
        |read| on_its_way(read, typed),
        |a, b| a.value == b.value,
    )
    .await
}

fn shows_its_placeholder(read: &FieldRead) -> bool {
    read.placeholder
        .as_ref()
        .is_some_and(|p| !p.is_empty() && read.value.as_ref() == Some(p))
}

/// What `ReadBack::of_fill` says is the text typed: the value, or the
/// placeholder of a field nothing was typed into.
fn as_typed(read: &FieldRead, typed: &str) -> bool {
    if shows_its_placeholder(read) {
        return typed.is_empty();
    }
    read.value.as_deref() == Some(typed)
}

fn may_still_take(read: &FieldRead, typed: &str) -> bool {
    if shows_its_placeholder(read) {
        return !typed.is_empty();
    }
    match &read.value {
        None => false,
        Some(value) if value == typed => false,
        Some(value) => value.is_empty() || !value.chars().all(|c| c == '\u{2022}'),
    }
}

fn on_its_way(read: &FieldRead, typed: &str) -> bool {
    shows_its_placeholder(read)
        || read
            .value
            .as_ref()
            .is_some_and(|v| typed.starts_with(v.as_str()))
}
