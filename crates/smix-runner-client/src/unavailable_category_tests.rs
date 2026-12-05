use super::KNOWN_UNAVAILABLE_CATEGORIES;

/// The list this client matches on must be the runner's list.
///
/// A category the runner emits and this crate does not know falls
/// through to the legacy free-form slot: the caller gets a `reason`
/// and no `category`, and every consumer keyed on `category` treats
/// a categorized failure as uncategorized. Nothing fails loudly —
/// which is why this reads the enum rather than trusting that
/// whoever adds one remembers to come here.
#[test]
fn every_reason_the_runner_emits_is_one_this_client_knows() {
    let swift = include_str!("../../../swift-bridge/Sources/SmixRunnerCore/TreeRoute.swift");
    let decl = swift
        .split_once("public enum AppUnavailableReason")
        .expect("the enum this list mirrors")
        .1;
    let body = &decl[..decl.find("\n}").expect("the enum's end")];

    let mut emitted: Vec<&str> = Vec::new();
    for line in body.lines() {
        let Some(rest) = line.trim().strip_prefix("case ") else {
            continue;
        };
        let Some((_, raw)) = rest.split_once('"') else {
            continue;
        };
        emitted.push(raw.split('"').next().expect("a closed string literal"));
    }
    assert!(
        emitted.len() >= 5,
        "parsed {} cases out of the enum — the parser broke, and a parser \
         that finds nothing agrees with any list at all: {emitted:?}",
        emitted.len()
    );
    for case in &emitted {
        assert!(
            KNOWN_UNAVAILABLE_CATEGORIES.contains(case),
            "the runner emits `{case}` and this client does not know it, \
             so it would arrive with no category at all"
        );
    }
    for known in KNOWN_UNAVAILABLE_CATEGORIES {
        assert!(
            emitted.contains(known),
            "this client expects `{known}` and the runner no longer emits it"
        );
    }
}
