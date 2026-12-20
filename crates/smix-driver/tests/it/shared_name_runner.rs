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
    /// what is on the screen once the host has read it once after the tap:
    /// the keyboard pans the rows after the host's second reading
    pub(crate) pan: Option<Vec<A11yNode>>,
    /// the runner notes the field under a fill's tap, as the Android one does
    pub(crate) notes: bool,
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
            pan: None,
            notes: false,
        }
    }

    /// The rows move to `shows` after the host's first reading after the tap.
    pub(crate) fn pans_after_the_reading(mut self, shows: Vec<A11yNode>) -> Self {
        self.pan = Some(shows);
        self
    }

    pub(crate) fn noting(mut self) -> Self {
        self.notes = true;
        self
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
    panned: bool,
    /// the number of the last note and the field it noted, if one
    note: (u64, Option<String>),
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
        panned: false,
        note: (0, None),
    });
    let runner = runner_that(move |path, body, _| stage.lock().unwrap().answer(path, body));
    (runner, values)
}

impl Stage {
    fn tree(&self) -> A11yNode {
        let shows = match (&self.scene.pan, self.panned) {
            (Some(pan), true) => pan.clone(),
            _ => self.scene.shows[self.phase].clone(),
        };
        let mut tree = screen(shows);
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
            "/tree" => {
                let tree = serde_json::to_string(&self.tree()).unwrap();
                self.panned |= self.phase >= 1;
                Answer::new("200 OK", tree)
            }
            "/display" => ok(json!({"width": 400, "height": 800, "pixelsPerPoint": 1.0})),
            "/tap-at-norm-coord" => {
                let chain = self.under(&body["nx"], &body["ny"]);
                let mut answer = json!({"ok": true, "complete": true, "chain": chain});
                if self.scene.notes && !body["noteField"].is_null() {
                    let noted = self.field_under(body);
                    self.note = (self.note.0 + 1, noted);
                    answer["fieldNote"] = self.note.0.into();
                }
                self.phase = 1;
                ok(answer)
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

    /// The innermost field under the tapped point whose bounds lie in the
    /// box the tap names, within a pixel, or none.
    fn field_under(&self, body: &Value) -> Option<String> {
        let at = [body["nx"].as_f64().unwrap(), body["ny"].as_f64().unwrap()];
        let [x, y, w, h]: [f64; 4] = serde_json::from_value(body["noteField"].clone()).unwrap();
        let tree = self.tree();
        let mut under = Vec::new();
        walk(&tree, &mut Vec::new(), &mut |n, _| {
            let inner = n.children.iter().any(|c| has_field(c) && holds(c, at));
            if n.role.is_some_and(Role::takes_text) && holds(n, at) && !inner {
                under.push(n);
            }
        });
        let [n] = under.as_slice() else { return None };
        let b = n.bounds;
        let inside = if w == 0.0 && h == 0.0 {
            true
        } else {
            b.x >= x * 400.0 - 1.0
                && b.y >= y * 800.0 - 1.0
                && b.x + b.w <= (x + w) * 400.0 + 1.0
                && b.y + b.h <= (y + h) * 800.0 + 1.0
        };
        inside.then(|| n.title.clone()).flatten()
    }

    /// The word the note gives `focus`, when the request sends the number of
    /// a note that holds it: as the Android runner keeps the noted field
    /// wherever it moved.
    fn by_note(&self, tree: &A11yNode, focus: &str, body: &Value) -> Option<&'static str> {
        let (number, noted) = &self.note;
        if body["fieldNote"].as_u64() != Some(*number) || noted.as_deref() != Some(focus) {
            return None;
        }
        let tapped = &body["tapped"];
        if tapped["identifier"].is_null() && tapped["label"].is_null() && tapped["text"].is_null() {
            return Some("inBox");
        }
        let carries = |n: &A11yNode| match tapped["identifier"].as_str() {
            Some(id) => n.identifier.as_deref() == Some(id),
            None => n.identifier.is_none() && n.label.as_deref() == tapped["label"].as_str(),
        };
        let mut carried = false;
        walk(tree, &mut Vec::new(), &mut |n, above| {
            carried |= n.title.as_deref() == Some(focus)
                && (carries(n) || above.iter().any(|a| carries(a)));
        });
        carried.then_some(if tapped["shared"] == true {
            "inBox"
        } else {
            "in"
        })
    }

    fn typed(&mut self, path: &str, body: &Value) -> Answer {
        let tree = self.tree();
        let focus = self.scene.focus[self.phase.max(1) - 1];
        let judged = match self.by_note(&tree, focus, body) {
            Some(word) => Ok(word),
            None => judge(self.scene.platform, &tree, focus, body),
        };
        let word = match judged {
            Ok(word) => word,
            Err(refused) => {
                let mut refusal = json!({"ok": false, "error": "focus_not_in_target",
                    "tappedTakesText": refused.takes_text, "waitedMs": 6000,
                    "saw": "in another field",
                    "focused": {"identifier": "", "type": "textField", "frame": [1, 2, 3, 4]}});
                if refused.shared {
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

#[derive(Debug, PartialEq)]
struct Refused {
    takes_text: bool,
    /// for a name more than one element has
    shared: bool,
}

/// The runner's word for `focus` against the request, or a refusal.
fn judge(
    platform: Platform,
    tree: &A11yNode,
    focus: &str,
    body: &Value,
) -> Result<&'static str, Refused> {
    let tapped = &body["tapped"];
    if tapped["identifier"].is_null() && tapped["label"].is_null() && tapped["text"].is_null() {
        return judge_by_place(platform, tree, focus, body);
    }
    let refused = |shared| Refused {
        takes_text: true,
        shared,
    };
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
            false => Err(refused(true)),
        };
    }
    let around = carriers.iter().any(|r| within(r, middle));
    if named || around {
        Ok("in")
    } else {
        Err(refused(false))
    }
}

/// A request with no name. iOS: the focused field holds the point, its edges
/// included. Android: the focused field shares area with the request's box,
/// and a box of no size is shared only by a field that holds it strictly
/// inside.
fn judge_by_place(
    platform: Platform,
    tree: &A11yNode,
    focus: &str,
    body: &Value,
) -> Result<&'static str, Refused> {
    let focused = titled(tree, focus);
    let (kept, takes_text) = match platform {
        Platform::Ios => {
            let at = serde_json::from_value(body["tapped"]["point"].clone()).expect("a point");
            (holds(focused, at), false)
        }
        Platform::Android => {
            let rect = serde_json::from_value(body["focusRect"].clone()).expect("a box");
            let mut under = false;
            walk(tree, &mut Vec::new(), &mut |n, _| {
                under |= n.role.is_some_and(Role::takes_text) && overlaps(&n.bounds, rect);
            });
            (overlaps(&focused.bounds, rect), under)
        }
    };
    if kept {
        return Ok("inBox");
    }
    Err(Refused {
        takes_text,
        shared: false,
    })
}

fn overlaps(b: &Rect, [x, y, w, h]: [f64; 4]) -> bool {
    let (left, right) = ((x * 400.0).round(), ((x + w) * 400.0).round());
    let (top, bottom) = ((y * 800.0).round(), ((y + h) * 800.0).round());
    b.x < right && left < b.x + b.w && b.y < bottom && top < b.y + b.h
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

#[test]
fn a_request_without_a_name_is_judged_by_its_place_alone() {
    let tree = screen(vec![
        // a group with no name, around the place of every row
        element("group", "", "", [0.0, 0.0, 400.0, 800.0], vec![]),
        input("one", "", "", [40.0, 100.0, 200.0, 40.0]),
        input("two", "", "", [40.0, 200.0, 200.0, 40.0]),
    ]);
    let elsewhere = |takes_text| {
        Err(Refused {
            takes_text,
            shared: false,
        })
    };
    let rows = [
        ("inside", [140.0, 120.0], Ok("inBox"), Ok("inBox")),
        ("on the edge", [40.0, 120.0], Ok("inBox"), elsewhere(false)),
        (
            "in the other field",
            [140.0, 220.0],
            elsewhere(false),
            elsewhere(true),
        ),
        (
            "in no field",
            [140.0, 400.0],
            elsewhere(false),
            elsewhere(false),
        ),
    ];
    for (what, [x, y], ios, android) in rows {
        let (nx, ny) = (x / 400.0, y / 800.0);
        let tapped = json!({"tapped": {"point": [nx, ny]}});
        assert_eq!(judge(Platform::Ios, &tree, "one", &tapped), ios, "{what}");
        let boxed = json!({"focusRect": [nx, ny, 0.0, 0.0]});
        let got = judge(Platform::Android, &tree, "one", &boxed);
        assert_eq!(got, android, "{what}");
    }
    let frame = json!({"focusRect": [0.05, 0.1, 0.8, 0.2]});
    let got = judge(Platform::Android, &tree, "two", &frame);
    assert_eq!(got, Ok("inBox"), "a box over both fields");
}
