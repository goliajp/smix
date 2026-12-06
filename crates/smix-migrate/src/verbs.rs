use crate::Rule;

/// The argument a rewrite has to supply because the maestro verb encoded it
/// in its own name.
fn arg_supplied_by_rename(maestro_name: &str) -> Option<&'static str> {
    match maestro_name {
        "back" => Some("back"),
        _ => None,
    }
}

/// Default rules derived from `smix_verbs::VERB_TABLE` — the single
/// source of truth. Adding a new verb entry in smix-verbs automatically
/// flows through here.
///
/// Ordering: same as `VERB_TABLE` (category-alphabetized).
pub(super) fn default_rules() -> Vec<Rule> {
    smix_verbs::VERB_TABLE
        .iter()
        .map(|e| Rule {
            from: e.maestro_name,
            to: e.smix_name,
            supplies_arg: arg_supplied_by_rename(e.maestro_name),
        })
        .collect()
}
