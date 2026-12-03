//! A scope's holder and queue, as `smix lease` says them.

use smix_lease::scope::{Scope, shown};

pub(crate) fn describe_holder(scope: &Scope) -> String {
    match &scope.holder {
        None => "nobody".into(),
        Some(h) => {
            let until = h
                .until
                .as_deref()
                .map(|u| format!(", until {u}"))
                .unwrap_or_default();
            format!("{} (since {}{until})", h.holder, shown(&h.since))
        }
    }
}

pub(crate) fn describe_queue(scope: &Scope) -> String {
    if scope.queue.is_empty() {
        return "nobody waiting".into();
    }
    let names: Vec<String> = scope
        .queue
        .iter()
        .enumerate()
        .map(|(i, w)| format!("{}. {} (since {})", i + 1, w.holder, shown(&w.since)))
        .collect();
    format!("waiting: {}", names.join(", "))
}
