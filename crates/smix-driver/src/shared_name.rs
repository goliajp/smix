//! Whether what names the field a fill tapped names another field too, or
//! names no field and another element.
//!
//! The runner then goes by the place of the tap, and the place a driver
//! aimed at is from before the keyboard came up, so the field is looked for
//! once more. A field that shares its name with a caption alone keeps it. Nothing here accepts, refuses or words anything.

use smix_runner_wire::typed::{Tapped, words_of};
use smix_screen::{A11yNode, Role, field_value};

/// Who on a screen goes by the name of the element a fill matched.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Count {
    /// the fields that carry the name or lie under an element that does, a
    /// field over another field not counted
    fields: usize,
    carriers: usize,
    field_carries: bool,
    matched_holds_field: bool,
}

/// Why a name is not sent: it is another element's too, and what the fill
/// matched neither is a field nor holds one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameWithheld {
    /// the one field that goes by it carries it itself, so it finds that field
    FieldHasIt,
    /// no field goes by it, or one that only lies under an element with it
    NoFieldHasIt,
}

impl Count {
    pub(crate) const NONE: Self = Self {
        fields: 0,
        carriers: 0,
        field_carries: false,
        matched_holds_field: false,
    };

    /// Of the elements of `tree` against `matched`, named `name` there.
    pub(crate) fn of(tree: &A11yNode, matched: &A11yNode, name: Option<&Tapped>) -> Self {
        let mut count = Self {
            matched_holds_field: holds_field(matched),
            ..Self::default()
        };
        if let Some(name) = name {
            count.visit(tree, name, false);
        }
        count
    }

    /// Whether the runner may have to tell the matched element from another
    /// by place: two or more fields go by the name; or two or more elements
    /// carry it and the matched one neither is a field nor holds one, as a
    /// frame drawn around an input that lies beside it.
    pub(crate) fn name_is_shared(self) -> bool {
        self.fields >= 2 || (self.carriers >= 2 && !self.matched_holds_field)
    }

    /// Whether the name says nothing of the field that was meant, and can
    /// say it of another: the place of the tap alone is sent then. With two
    /// fields under the name the runner goes by place itself.
    pub(crate) fn names_no_field(self) -> Option<NameWithheld> {
        if self.carriers < 2 || self.matched_holds_field || self.fields >= 2 {
            return None;
        }
        Some(match self.field_carries {
            true => NameWithheld::FieldHasIt,
            false => NameWithheld::NoFieldHasIt,
        })
    }

    /// Whether a field was found at `n` or below it.
    fn visit(&mut self, n: &A11yNode, name: &Tapped, under: bool) -> bool {
        let carries = carries(n, name);
        self.carriers += usize::from(carries);
        let named = under || carries;
        let mut below = false;
        for child in &n.children {
            below |= self.visit(child, name, named);
        }
        let field = takes_text(n);
        self.field_carries |= field && carries;
        self.fields += usize::from(field && !below && named);
        field || below
    }
}

/// As the runners compare: by identifier when one was sent, and a node with
/// an identifier of its own is never compared by its label or words.
fn carries(n: &A11yNode, name: &Tapped) -> bool {
    let said = |s: &'_ Option<String>| s.clone().filter(|s| !s.is_empty());
    let identifier = said(&n.identifier);
    if name.identifier.is_some() {
        return identifier == name.identifier;
    }
    if identifier.is_some() {
        return false;
    }
    if let Some(label) = said(&n.label) {
        return name.label.as_ref() == Some(&label);
    }
    let words = words_of(
        n.text.as_deref(),
        n.role,
        field_value(n),
        n.placeholder_value.as_deref(),
    );
    words.is_some() && words == name.text.as_deref()
}

fn takes_text(n: &A11yNode) -> bool {
    n.role.is_some_and(Role::takes_text)
}

fn holds_field(n: &A11yNode) -> bool {
    takes_text(n) || n.children.iter().any(holds_field)
}

/// The middle of what shows of the one field below `wrapper`, normalised to
/// the screen. `None` when `wrapper` is a field itself, holds none or more
/// than one, or the field does not show on the screen.
pub(crate) fn sole_field_centre(tree: &A11yNode, wrapper: &A11yNode) -> Option<[f64; 2]> {
    if takes_text(wrapper) {
        return None;
    }
    let mut fields = Vec::new();
    innermost_fields(wrapper, &mut fields);
    let [field] = fields[..] else {
        return None;
    };
    let shown = field.visible_bounds.unwrap_or(field.bounds);
    let point = [
        (shown.x + shown.w / 2.0) / tree.bounds.w,
        (shown.y + shown.h / 2.0) / tree.bounds.h,
    ];
    point.iter().all(|n| *n > 0.0 && *n < 1.0).then_some(point)
}

fn innermost_fields<'a>(n: &'a A11yNode, found: &mut Vec<&'a A11yNode>) {
    if takes_text(n) && !n.children.iter().any(holds_field) {
        found.push(n);
    }
    for child in &n.children {
        innermost_fields(child, found);
    }
}

#[cfg(test)]
#[path = "shared_name_tests.rs"]
pub(crate) mod tests;
