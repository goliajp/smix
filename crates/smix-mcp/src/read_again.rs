//! The reads a tool makes again: a stopped app's process leaves, and a
//! field an app keeps the value of takes the text, a moment after the
//! call that asked for it has returned. Each is read until it is what was
//! asked for or for [`smix_sdk::looked::BOUND`]; what was read last is the
//! answer. A read that fails is not made again.

use std::future::Future;

use crate::read_back::FieldRead;
use smix_sdk::looked;

/// Whether an app that was stopped is still running, read with `running`
/// until it is not.
pub async fn after_a_stop<Fut>(running: impl FnMut() -> Fut) -> Result<bool, String>
where
    Fut: Future<Output = Result<bool, String>>,
{
    looked::until(running, |running| !*running).await
}

/// A field after `typed` went into it, read with `field` while it shows
/// other text than was typed, or its placeholder after text was typed. A
/// field with no value to read and one that shows its value masked are
/// not read again: more looks read the same.
pub async fn after_a_fill<Fut>(typed: &str, field: impl FnMut() -> Fut) -> Result<FieldRead, String>
where
    Fut: Future<Output = Result<FieldRead, String>>,
{
    looked::until(field, |read| !may_still_take(read, typed)).await
}

fn may_still_take(read: &FieldRead, typed: &str) -> bool {
    let empty = read
        .placeholder
        .as_ref()
        .is_some_and(|p| !p.is_empty() && read.value.as_ref() == Some(p));
    if empty {
        return !typed.is_empty();
    }
    match &read.value {
        None => false,
        Some(value) if value == typed => false,
        Some(value) => value.is_empty() || !value.chars().all(|c| c == '\u{2022}'),
    }
}
