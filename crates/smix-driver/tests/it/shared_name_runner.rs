//! A stand-in runner for screens where a name is on more than one element:
//! it judges the focus as the runners do, by the name and then by the place
//! the request gives, and its screen moves after the tap and after a clear.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use smix_driver::Platform;
use smix_screen::{A11yNode, Rect, Role, WindowInfo, WindowKind};

use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, node};
use crate::plain_runner::{Answer, runner_that};
use crate::text_tap_fixture::{ok, screen};

/// The fields are told apart by `title`, which no selector here asks for.
pub(crate) fn input(title: &str, identifier: &str, label: &str, at: [f64; 4]) -> A11yNode {
    let mut n = element("textField", identifier, label, at, vec![]);
    n.role = Some(Role::TextField);
    n.title = Some(title.into());
    n
}

pub(crate) fn element(
    raw: &str,
    identifier: &str,
    label: &str,
    [x, y, w, h]: [f64; 4],
    children: Vec<A11yNode>,
) -> A11yNode {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    let mut n = node(some(label).as_deref(), raw, Rect { x, y, w, h }, children);
    n.identifier = some(identifier);
    n
}

/// `children` in a window at `layer` of the stack.
pub(crate) fn window(layer: i32, at: [f64; 4], children: Vec<A11yNode>) -> A11yNode {
    let mut n = element("window", "", "", at, children);
    n.window = Some(WindowInfo {
        package: None,
        kind: WindowKind::Application,
        focused: false,
        layer: Some(layer),
        touchable: Some(n.bounds),
        touchable_rects: vec![],
    });
    n
}

#[derive(Clone)]
pub(crate) struct Scene {
    pub(crate) platform: Platform,
    /// what is on the screen before the tap, after it, and after a clear
    pub(crate) shows: [Vec<A11yNode>; 3],
    /// the field with the focus after the tap and after a clear
    pub(crate) focus: [&'static str; 2],
    pub(crate) values: Vec<(&'static str, &'static str)>,
    pub(crate) says_cleared_rect: bool,
}

impl Scene {
    /// A screen that never moves, the focus in `focus`.
    pub(crate) fn still(platform: Platform, shows: Vec<A11yNode>, focus: &'static str) -> Self {
        Scene {
            platform,
            shows: [shows.clone(), shows.clone(), shows],
            focus: [focus; 2],
            values: vec![],
            says_cleared_rect: true,
        }
    }

    pub(crate) fn after_the_tap(mut self, shows: Vec<A11yNode>) -> Self {
        self.shows[1] = shows.clone();
        self.shows[2] = shows;
        self
    }
}

pub(crate) type Values = Arc<Mutex<HashMap<String, String>>>;

struct Stage {
    scene: Scene,
    phase: usize,
    values: Values,
}

pub(crate) fn runner_of(scene: Scene) -> (Runner, Values) {
    let values = Values::default();
    for (field, value) in &scene.values {
        let mut values = values.lock().unwrap();
        values.insert(field.to_string(), value.to_string());
    }
    let stage = Mutex::new(Stage {
        scene,
        phase: 0,
        values: values.clone(),
    });
    let runner = runner_that(move |path, body, _| stage.lock().unwrap().answer(path, body));
    (runner, values)
}

impl Stage {
    fn tree(&self) -> A11yNode {
        let mut tree = screen(self.scene.shows[self.phase].clone());
        self.put_values(&mut tree);
        tree
    }

    fn put_values(&self, n: &mut A11yNode) {
        if let Some(value) = n
            .title
            .as_ref()
            .and_then(|t| self.values.lock().unwrap().get(t).cloned())
        {
            match self.scene.platform {
                Platform::Ios => n.value = Some(value),
                Platform::Android => n.text = Some(value),
            }
        }
        for child in &mut n.children {
            self.put_values(child);
        }
    }

    fn answer(&mut self, path: &str, body: &Value) -> Answer {
        match path {
            "/tree" => Answer::new("200 OK", serde_json::to_string(&self.tree()).unwrap()),
            "/display" => ok(json!({"width": 400, "height": 800, "pixelsPerPoint": 1.0})),
            "/tap-at-norm-coord" => {
                let chain = self.under(&body["nx"], &body["ny"]);
                self.phase = 1;
                ok(json!({"ok": true, "complete": true, "chain": chain}))
            }
            "/fill" | "/input-text" | "/clear" | "/clear-text" => self.typed(path, body),
            _ => Answer::new("404 Not Found", ""),
        }
    }

    /// The elements the tapped point is in, the innermost first.
    fn under(&self, nx: &Value, ny: &Value) -> Vec<Value> {
        let at = [nx.as_f64().unwrap(), ny.as_f64().unwrap()];
        let tree = self.tree();
        let mut all = Vec::new();
        walk(&tree, &mut Vec::new(), &mut |n, _| {
            if holds(n, at) {
                all.push(
                    json!({"identifier": n.identifier.clone().unwrap_or_default(),
                    "label": n.label.clone().unwrap_or_default(), "frame": n.bounds}),
                );
            }
        });
        all.reverse();
        all
    }

    fn typed(&mut self, path: &str, body: &Value) -> Answer {
        let tree = self.tree();
        let focus = self.scene.focus[self.phase.max(1) - 1];
        let word = match judge(&tree, focus, body) {
            Ok(word) => word,
            Err(shared) => {
                let mut refusal = json!({"ok": false, "error": "focus_not_in_target",
                    "tappedTakesText": true, "waitedMs": 6000, "saw": "in another field",
                    "focused": {"identifier": "", "type": "textField", "frame": [1, 2, 3, 4]}});
                if shared {
                    refusal["sharedName"] = true.into();
                }
                return ok(refusal);
            }
        };
        let mut values = self.values.lock().unwrap();
        let before = values.get(focus).map_or(0, |v| v.chars().count());
        if path.starts_with("/clear") {
            values.insert(focus.into(), String::new());
            drop(values);
            self.phase = 2;
            let mut answer = json!({"ok": true, "status": "ok", "held": 0, "heldLength": 0,
                "beforeLength": before, "focusJudged": word});
            if self.scene.platform == Platform::Android && self.scene.says_cleared_rect {
                let b = titled(&self.tree(), focus).bounds;
                answer["clearedRect"] = json!([b.x / 400.0, b.y / 800.0, b.w / 400.0, b.h / 800.0]);
            }
            return ok(answer);
        }
        let text = body["text"].as_str().expect("a text");
        values.insert(focus.into(), text.into());
        ok(
            json!({"ok": true, "readOutcome": "matched", "beforeLength": before,
            "heldLength": text.len(), "typedLength": text.len(), "focusJudged": word}),
        )
    }
}

/// The runner's word for `focus` against the request, or a refusal: whether
/// it is for a name more than one element has.
fn judge(tree: &A11yNode, focus: &str, body: &Value) -> Result<&'static str, bool> {
    let tapped = &body["tapped"];
    let carries = |n: &A11yNode| match tapped["identifier"].as_str() {
        Some(id) => n.identifier.as_deref() == Some(id),
        None => n.identifier.is_none() && n.label.as_deref() == tapped["label"].as_str(),
    };
    let (mut fields, mut carriers, mut named) = (0, Vec::new(), false);
    walk(tree, &mut Vec::new(), &mut |n, above| {
        let carried = carries(n) || above.iter().any(|a| carries(a));
        if carries(n) {
            carriers.push(n.bounds);
        }
        let inner = n.children.iter().any(has_field);
        fields += usize::from(carried && n.role.is_some_and(Role::takes_text) && !inner);
        named |= carried && n.title.as_deref() == Some(focus);
    });
    let focused = titled(tree, focus);
    let b = focused.bounds;
    let middle = [(b.x + b.w / 2.0) / 400.0, (b.y + b.h / 2.0) / 800.0];
    let place = serde_json::from_value::<[f64; 2]>(tapped["point"].clone()).ok();
    if fields >= 2 || (!named && carriers.len() >= 2) {
        return match place.is_some_and(|at| holds(focused, at)) {
            true => Ok("inBox"),
            false => Err(true),
        };
    }
    let around = carriers.iter().any(|r| within(r, middle));
    if named || around {
        Ok("in")
    } else {
        Err(false)
    }
}

fn has_field(n: &A11yNode) -> bool {
    n.role.is_some_and(Role::takes_text) || n.children.iter().any(has_field)
}

fn walk<'a>(
    n: &'a A11yNode,
    above: &mut Vec<&'a A11yNode>,
    see: &mut dyn FnMut(&'a A11yNode, &[&'a A11yNode]),
) {
    see(n, above);
    above.push(n);
    for child in &n.children {
        walk(child, above, see);
    }
    above.pop();
}

pub(crate) fn titled<'a>(n: &'a A11yNode, title: &str) -> &'a A11yNode {
    let mut found = None;
    walk(n, &mut Vec::new(), &mut |n, _| {
        if n.title.as_deref() == Some(title) {
            found = Some(n);
        }
    });
    found.expect("the field is on the screen")
}

fn holds(n: &A11yNode, at: [f64; 2]) -> bool {
    within(&n.bounds, at)
}

fn within(b: &Rect, [nx, ny]: [f64; 2]) -> bool {
    let (x, y) = (nx * 400.0, ny * 800.0);
    x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h
}
