//! The inputs of a container that a fill named. The app decides which of
//! several the tap focuses, so a refusal names each of them and a fill that
//! went in says which one took the text, as far as that was seen.

use smix_runner_wire::typed::{FocusJudged, FocusedSaid, TypedRead};
use smix_screen::{A11yNode, Rect, Role};
use smix_selector::{Modifiers, Pattern, Selector, describe_selector};
use smix_selector_resolver::failure::ExpectationFailure;
use smix_selector_resolver::resolve_selector_all;

/// Whether `n` is a field a container can lead to: by its role, or a Compose
/// field that has another role, which alone has this class beside one. A
/// native drop-down is not, since its class does not say whether text can be
/// typed into it or it only opens a list.
pub(crate) fn counts_as_field(n: &A11yNode) -> bool {
    n.role.is_some_and(Role::takes_text) || n.raw_type == "android.widget.EditText"
}

/// The inputs of a container, from the tree the tap was aimed from; none for
/// a target that is an input itself or holds fewer than two.
#[derive(Clone)]
pub(crate) struct ContainerInputs {
    inputs: Vec<Input>,
    /// identifiers that name one other element of the container each
    others: Vec<String>,
    screen: Rect,
    /// where the tap went, a share of the screen
    tapped: Option<(f64, f64)>,
}

#[derive(Clone)]
struct Input {
    identifier: Option<String>,
    /// no other element of the container has its identifier
    only_of_its_id: bool,
    bounds: Rect,
    name: Name,
    /// for a secret: no label or words of the screen
    unsaid: Name,
}

/// What a selector can call an input.
#[derive(Clone)]
struct Name {
    said: String,
    /// it matches this element alone
    alone: bool,
}

impl ContainerInputs {
    pub(crate) const NONE: Self = Self {
        inputs: Vec::new(),
        others: Vec::new(),
        screen: Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        },
        tapped: None,
    };

    pub(crate) fn of(tree: &A11yNode, named: &A11yNode) -> Self {
        let mut fields = Vec::new();
        if !counts_as_field(named) {
            innermost(named, &mut fields);
        }
        if fields.len() < 2 {
            return Self::NONE;
        }
        let inputs: Vec<Input> = fields.iter().map(|n| input(tree, named, n)).collect();
        let mut others = Vec::new();
        identifiers(named, &mut others);
        others.retain(|id| {
            with_id(named, &Some(id.clone())) == 1
                && inputs.iter().all(|i| i.identifier.as_ref() != Some(id))
        });
        Self {
            inputs,
            others,
            screen: tree.bounds,
            tapped: None,
        }
    }

    /// The same, once the tap went to `point`.
    pub(crate) fn tapped_at(self, point: (f64, f64)) -> Self {
        Self {
            tapped: Some(point),
            ..self
        }
    }

    /// `e`, a refusal for want of the focus in any of them, with their names.
    pub(crate) fn told_in(
        &self,
        asked: &Selector,
        secret: bool,
        mut e: ExpectationFailure,
    ) -> ExpectationFailure {
        if !self.inputs.is_empty() {
            let end = if e.message.ends_with('.') { "" } else { "." };
            e.message = format!(
                "{}{end} {}, {}: {}",
                e.message,
                self.held_by(asked),
                self.names(secret),
                self.advice(secret)
            );
        }
        e
    }

    /// `read`, of text that went into one of them, with a warning that says
    /// which. `focused` is the field the runner says it typed into.
    pub(crate) fn warned_in(
        &self,
        asked: &Selector,
        secret: bool,
        focused: Option<&FocusedSaid>,
        read: TypedRead,
    ) -> TypedRead {
        if self.inputs.is_empty() {
            return read;
        }
        let judged = read.focus_judged().is_some_and(FocusJudged::judged);
        let focused = focused.filter(|_| judged);
        let took = focused.and_then(|f| self.which(f));
        let other = focused
            .and_then(|f| f.identifier.as_ref())
            .filter(|id| self.others.contains(id));
        let holds = self.held_by(asked);
        let said = match took {
            Some(input) => {
                let name = input.name(secret);
                let went = format!("{holds}, and the text went into {}", name.said);
                if name.alone {
                    format!("{went}: name that one to fill it")
                } else {
                    let Rect { x, y, w, h } = input.bounds;
                    format!(
                        "{went} at ({x}, {y}, {w}, {h}), which has no name of its own: give it \
                         an identifier and name that"
                    )
                }
            }
            None => {
                let holds = format!("{holds}, {}", self.names(secret));
                match other {
                    Some(id) => format!(
                        "{holds}, and the text went into {}, which is none of them: name the one \
                         you mean",
                        describe_selector(&by_id(id.clone()))
                    ),
                    None => format!(
                        "{holds}, and smix did not see which field took the text: {}",
                        self.advice(secret)
                    ),
                }
            }
        };
        read.with_warning_beside(said)
    }

    fn held_by(&self, asked: &Selector) -> String {
        let count = self.inputs.len();
        format!("{} holds {count} inputs", describe_selector(asked))
    }

    fn names(&self, secret: bool) -> String {
        let names: Vec<&str> = self
            .inputs
            .iter()
            .map(|i| i.name(secret).said.as_str())
            .collect();
        let (last, rest) = names.split_last().expect("two or more");
        format!("{} and {last}", rest.join(", "))
    }

    fn advice(&self, secret: bool) -> &'static str {
        if self.inputs.iter().all(|i| i.name(secret).alone) {
            "name one of them"
        } else {
            "name one of them, once each that has no name of its own has an identifier"
        }
    }

    /// The input `focused` is: by its identifier when one input has it, else
    /// by its place. The keyboard can move one input to where another was
    /// when the tap was aimed, so the place tells only when the tap went to
    /// that input too.
    fn which(&self, focused: &FocusedSaid) -> Option<&Input> {
        let id = focused.identifier.as_deref().filter(|id| !id.is_empty());
        let named = |i: &&Input| id.is_none() || i.identifier.as_deref() == id;
        let mut same = self.inputs.iter().filter(named);
        if let (Some(_), Some(first), None) = (id, same.next(), same.next())
            && first.only_of_its_id
        {
            return Some(first);
        }
        let frame = focused.frame?;
        let (nx, ny) = self.tapped?;
        let Rect { x, y, w, h } = self.screen;
        let tapped = (x + nx * w, y + ny * h);
        self.inputs
            .iter()
            .filter(named)
            .find(|i| at(&i.bounds, frame) && holds(&i.bounds, tapped))
    }
}

impl Input {
    fn name(&self, secret: bool) -> &Name {
        if secret { &self.unsaid } else { &self.name }
    }
}

/// The inputs below `n`, top first; one around another is not counted.
fn innermost<'a>(n: &'a A11yNode, found: &mut Vec<&'a A11yNode>) {
    for child in &n.children {
        let before = found.len();
        innermost(child, found);
        if found.len() == before && counts_as_field(child) {
            found.push(child);
        }
    }
}

fn input(tree: &A11yNode, container: &A11yNode, n: &A11yNode) -> Input {
    let identifier = n.identifier.clone().filter(|id| !id.is_empty());
    let by_id = identifier.clone().map(by_id);
    let by_role = Selector::Role {
        role: n.role.unwrap_or(Role::TextField),
        name: None,
        modifiers: Modifiers::default(),
    };
    let name = |s: Selector| Name {
        alone: matches!(resolve_selector_all(tree, &s)[..], [only] if std::ptr::eq(only, n)),
        said: describe_selector(&s),
    };
    Input {
        only_of_its_id: identifier.is_some() && with_id(container, &identifier) == 1,
        bounds: n.bounds,
        unsaid: name(by_id.clone().unwrap_or_else(|| by_role.clone())),
        name: name(by_id.or_else(|| by_words(n)).unwrap_or(by_role)),
        identifier,
    }
}

/// Its label or its placeholder; `text` and `value` are what it holds.
fn by_words(n: &A11yNode) -> Option<Selector> {
    let said = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
    if let Some(label) = said(&n.label) {
        return Some(Selector::Label {
            label,
            modifiers: Modifiers::default(),
        });
    }
    said(&n.placeholder_value).map(|text| Selector::Text {
        text: Pattern::text(text),
        modifiers: Modifiers::default(),
    })
}

fn by_id(id: String) -> Selector {
    Selector::Id {
        id,
        modifiers: Modifiers::default(),
    }
}

/// Every identifier below `n`.
fn identifiers(n: &A11yNode, found: &mut Vec<String>) {
    for child in &n.children {
        found.extend(child.identifier.clone().filter(|id| !id.is_empty()));
        identifiers(child, found);
    }
}

fn with_id(n: &A11yNode, id: &Option<String>) -> usize {
    let below: usize = n.children.iter().map(|c| with_id(c, id)).sum();
    below + usize::from(&n.identifier == id)
}

/// Whether `frame` is where `b` is, a unit apart at most.
fn at(b: &Rect, frame: [f64; 4]) -> bool {
    let near = |(a, b): (f64, f64)| (a - b).abs() <= 1.0;
    [b.x, b.y, b.w, b.h].into_iter().zip(frame).all(near)
}

fn holds(b: &Rect, (x, y): (f64, f64)) -> bool {
    (b.x..=b.x + b.w).contains(&x) && (b.y..=b.y + b.h).contains(&y)
}
