use super::*;

/// Enumerate candidate selectors matching a partial spec.
pub fn suggest_selectors(tree: &A11yNode, partial: &str) -> Vec<SelectorCandidate> {
    let mut out = Vec::new();
    let (field, pattern) = parse_partial(partial);
    walk_tree(tree, &mut |node| {
        if matches_partial(node, field, pattern) {
            let role_name = node
                .role
                .as_ref()
                .map(|r| format!("{r:?}"))
                .unwrap_or_else(|| node.raw_type.clone());
            if let Some(id) = &node.identifier {
                out.push(SelectorCandidate {
                    spec: format!("id: {id}"),
                    role: role_name.clone(),
                    bounds: bounds_tuple(node),
                });
            }
            if let Some(text) = node.text.as_deref().or(node.value.as_deref()) {
                out.push(SelectorCandidate {
                    spec: format!("text: \"{text}\""),
                    role: role_name.clone(),
                    bounds: bounds_tuple(node),
                });
            }
            if let Some(label) = &node.label {
                out.push(SelectorCandidate {
                    spec: format!("label: \"{label}\""),
                    role: role_name,
                    bounds: bounds_tuple(node),
                });
            }
        }
    });
    out
}

fn bounds_tuple(n: &A11yNode) -> (f64, f64, f64, f64) {
    (n.bounds.x, n.bounds.y, n.bounds.w, n.bounds.h)
}

/// Parse `partial` as `field: pattern` (e.g. `id: qa-*`), or fall back
/// to searching every readable string on the node.
///
/// The fallback used to mean the `text` field alone. On a real iOS tree
/// that is nearly always empty: a capture of Settings has 33 nodes
/// carrying a label, two carrying a value, and zero carrying text or
/// title. So the bare form the help prints — `smix authoring suggest
/// 'Sign In'` — structurally could not match anything, which is what
/// "verify the example against a live runner" turned out to mean.
fn parse_partial(partial: &str) -> (&'static str, &str) {
    if let Some((k, v)) = partial.split_once(':') {
        let k = k.trim();
        let v = v.trim();
        match k {
            "id" => ("id", v),
            "text" => ("text", v),
            "label" => ("label", v),
            _ => ("any", partial),
        }
    } else {
        ("any", partial)
    }
}

fn matches_partial(node: &A11yNode, field: &str, pattern: &str) -> bool {
    // `any` is the bare form: every readable string, label included.
    // Restricting it to `text` made the documented example impossible
    // to satisfy on iOS, where the readable string is the label.
    let candidates: [Option<&str>; 5] = match field {
        "id" => [node.identifier.as_deref(), None, None, None, None],
        "text" => [
            node.text.as_deref(),
            node.value.as_deref(),
            node.title.as_deref(),
            None,
            None,
        ],
        "label" => [node.label.as_deref(), None, None, None, None],
        _ => [
            node.label.as_deref(),
            node.text.as_deref(),
            node.value.as_deref(),
            node.title.as_deref(),
            node.identifier.as_deref(),
        ],
    };
    candidates
        .iter()
        .flatten()
        .any(|hay| matches_one(hay, pattern))
}

fn matches_one(hay: &str, pattern: &str) -> bool {
    // Support `*` wildcard + case-insensitive substring.
    if pattern == "*" {
        return true;
    }
    if let Some(stripped) = pattern.strip_suffix('*') {
        return hay.to_lowercase().starts_with(&stripped.to_lowercase());
    }
    if let Some(stripped) = pattern.strip_prefix('*') {
        return hay.to_lowercase().ends_with(&stripped.to_lowercase());
    }
    hay.to_lowercase().contains(&pattern.to_lowercase())
}

pub(super) fn walk_tree<F: FnMut(&A11yNode)>(node: &A11yNode, visit: &mut F) {
    visit(node);
    for c in &node.children {
        walk_tree(c, visit);
    }
}
