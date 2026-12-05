use crate::{ResolverContext, resolve_selector, state};
use smix_screen::A11yNode;
use smix_selector::{Selector, match_text_compiled};
use std::collections::HashMap;

pub(super) fn matches_base(node: &A11yNode, selector: &Selector, ctx: &ResolverContext) -> bool {
    if !state::matches_conjunction(node, selector, ctx) {
        return false;
    }
    match_base_form(node, selector, ctx)
}

pub(crate) fn match_base_form(node: &A11yNode, selector: &Selector, ctx: &ResolverContext) -> bool {
    match selector {
        // Anchor-only base: every node is a candidate.
        Selector::Anchor { .. } => true,
        Selector::Text { text, .. } => match ctx.pattern(text) {
            Some(cp) => match_text_compiled(node, cp),
            None => false,
        },
        Selector::Id { id, .. } => {
            if id.is_empty() {
                return false;
            }
            node.identifier.as_deref() == Some(id.as_str())
        }
        Selector::Label { label, .. } => {
            if label.is_empty() {
                return false;
            }
            node.label.as_deref() == Some(label.as_str())
        }
        Selector::Role { role, name, .. } => {
            if node.role != Some(*role) {
                return false;
            }
            match name {
                None => true,
                Some(name_pat) => match ctx.pattern(name_pat) {
                    Some(cp) => match_text_compiled(node, cp),
                    None => false,
                },
            }
        }
        Selector::Focused { .. } => node.has_focus,
        // The adapter is expected to desugar LocalizedText → Text
        // before resolving. If we somehow get here (unit-test path / direct
        // SDK use), no node matches — describe_selector still renders this
        // variant for AI-readable error output.
        Selector::LocalizedText { .. } => false,
        // The adapter dispatches OcrText directly via OCR + tap_at_coord
        // and never invokes the resolver pipeline. The variant reaches here
        // only when the adapter forgot to dispatch; no node matches.
        Selector::OcrText { .. } => false,
        // The adapter dispatches AnchorRelative directly (resolve anchor
        // sub-selector → norm coord + dx/dy → tap_at_norm_coord). Variant
        // never reaches here through the standard pipeline; if it somehow
        // does, no node matches.
        Selector::AnchorRelative { .. } => false,
        // A point is a coordinate, not a description of a node, so
        // nothing here can match it; the callers that accept one act on
        // the coordinate directly.
        //
        // A chain is resolved at the entry points above, layer by
        // layer, so it never reaches here. It used to be listed
        // alongside the point with a comment saying the adapter
        // dispatched it — an invariant three verbs kept and every other
        // one had never heard of, which is how `assertVisible` with a
        // chain came to match nothing on either platform.
        Selector::Point { .. } | Selector::Fallback { .. } => false,
    }
}

// -------------------- ancestor modifier ----------------------------------

// Ancestor-chain filter. Keep only candidates whose a11y tree parent chain
// (recursive ancestors, excluding self) contains at least one node matching
// the selector's `Modifiers::ancestor` sub-selector. Ancestor sub-selector
// resolving to empty short-circuits the whole resolve to None — same
// semantics as a null spatial anchor.
//
// Different from `inside` spatial modifier (geometric bounds-containment):
// `ancestor` walks the a11y tree parent chain — structural filter, not spatial.
// Same parent-map idiom as `topmost_modal_filter`.
//
// `Selector::Anchor` / `Selector::Focused` have no `Modifiers::ancestor`
// field on their wire shape (anchor base is already a spatial intent,
// focused is runtime-resolved without modifiers), so they passthrough.
pub(super) fn apply_ancestor_filter<'tree>(
    tree: &'tree A11yNode,
    candidates: Vec<&'tree A11yNode>,
    selector: &Selector,
) -> Option<Vec<&'tree A11yNode>> {
    let ancestor_sel = match selector {
        Selector::Text { modifiers, .. }
        | Selector::Id { modifiers, .. }
        | Selector::Label { modifiers, .. }
        | Selector::Role { modifiers, .. }
        | Selector::LocalizedText { modifiers, .. }
        | Selector::OcrText { modifiers, .. } => modifiers.ancestor.as_deref(),
        // The anchor form carries its own ancestor sub-selector.
        Selector::Anchor { anchor, .. } => anchor.ancestor.as_deref(),
        // AnchorRelative has no Modifiers (the anchor sub-selector carries
        // its own); the adapter dispatches directly, so ancestor is n/a.
        // Point + Fallback carry no Modifiers either.
        Selector::Focused { .. }
        | Selector::AnchorRelative { .. }
        | Selector::Point { .. }
        | Selector::Fallback { .. } => None,
    };
    let Some(ancestor_sel) = ancestor_sel else {
        return Some(candidates);
    };
    let anchor = resolve_selector(tree, ancestor_sel)?;

    let mut parent: HashMap<*const A11yNode, &'tree A11yNode> = HashMap::new();
    fn walk<'tree>(n: &'tree A11yNode, parent: &mut HashMap<*const A11yNode, &'tree A11yNode>) {
        for c in &n.children {
            parent.insert(c as *const A11yNode, n);
            walk(c, parent);
        }
    }
    walk(tree, &mut parent);

    let surviving: Vec<&'tree A11yNode> = candidates
        .into_iter()
        .filter(|c| {
            if std::ptr::eq(*c, anchor) {
                return false;
            }
            let mut cur: *const A11yNode = *c;
            while let Some(p) = parent.get(&cur) {
                if std::ptr::eq(*p, anchor) {
                    return true;
                }
                cur = *p as *const A11yNode;
            }
            false
        })
        .collect();
    Some(surviving)
}
