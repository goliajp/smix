//! What a candidate must itself be, beside what it is called: the other
//! selectors it must also match, and the state it must be in.

use smix_screen::{A11yNode, Role};
use smix_selector::{Modifiers, Selector};

use crate::{ResolverContext, match_base_form};

/// The `and` constraints: sub-selectors the candidate itself must also
/// satisfy.
///
/// Checked against the same node rather than a neighbour, which is what
/// separates this from the spatial modifiers and from `ancestor`. Empty
/// for every selector naming one thing, so the common path pays a slice
/// check.
///
/// Without this the constraint is parsed, carried, and ignored — the
/// same wrong answer as dropping it, with a longer paper trail.
pub(crate) fn matches_conjunction(
    node: &A11yNode,
    selector: &Selector,
    ctx: &ResolverContext,
) -> bool {
    let Some(m) = selector.modifiers() else {
        return true;
    };
    in_state(node, m) && m.and.iter().all(|sub| match_base_form(node, sub, ctx))
}

/// The states the selector asks for, each only when it asks.
fn in_state(node: &A11yNode, m: &Modifiers) -> bool {
    m.enabled.is_none_or(|w| node.enabled == w)
        && m.selected.is_none_or(|w| node.selected == w)
        && m.checked.is_none_or(|w| is_checked(node) == w)
}

/// Whether the node is checked. Android's readers say so; iOS gives a
/// switch, checkbox or radio the value `1` when it is on and `0` when it
/// is off. Anything else cannot be checked, and is not.
pub fn is_checked(node: &A11yNode) -> bool {
    if let Some(c) = node.checked {
        return c;
    }
    matches!(
        node.role,
        Some(Role::Switch | Role::Toggle | Role::CheckBox | Role::Radio)
    ) && node.value.as_deref() == Some("1")
}
