//! A key or a form in a verb's row is one the parser reads.
//!
//! The rows refuse what they do not list; this is the other direction. A
//! key listed and read by nobody passes every refusal test, and so does a
//! form the row claims and the verb's parser rejects. So each listed key
//! is taken out of a step that carries it, and the step has to stop
//! parsing or mean something else; each listed form is parsed.

use serde_norway::{Mapping, Value};
use smix_adapter_maestro::{Flow, parse_flow_yaml, set_ai_assertions_override};
use smix_verbs::{Keys, NESTED, SELECTOR_KEYS, VERB_KEYS};

/// Per verb, mappings that between them carry every key of its row, each
/// with a value that is not the default.
const SAMPLES: &[(&str, &[&str])] = &[
    (
        "tapOn",
        &[
            "{ id: a, optional: true, dispatch: xcui, timeout: 900 }",
            "{ point: \"50%,50%\" }",
            "{ id: a, repeat: 3, delay: 250 }",
            "{ id: a, until: { visible: b }, within: 900, retries: 2 }",
        ],
    ),
    (
        "longPressOn",
        &[
            "{ id: a, duration: 900, captureDuring: true, optional: true, timeout: 700 }",
            "{ point: \"50%,50%\" }",
        ],
    ),
    (
        "repeatTap",
        &["{ id: a, times: 3, intervalMs: 70, holdMs: 30, timeout: 900 }"],
    ),
    ("doubleTapOn", &["{ id: a, optional: true, timeout: 900 }"]),
    (
        "inputText",
        &[
            "{ id: a, secret: E2E_PASSWORD }",
            "{ id: a, text: x, method: setText, reads: X }",
            "{ id: a, secret: E2E_PASSWORD, readsSecret: E2E_READ }",
            "{ id: a, text: x, forceKeyEvents: true }",
        ],
    ),
    (
        "pasteText",
        &["{ text: x, reads: X }", "{ text: x, forceKeyEvents: true }"],
    ),
    ("assertVisible", &["{ id: a, optional: true }"]),
    ("assertNotVisible", &["{ id: a, optional: true }"]),
    (
        "extendedWaitUntil",
        &[
            "{ visible: a, timeout: 7, optional: true }",
            "{ notVisible: a, timeout: 7 }",
            "{ shown: { id: a, atLeast: 0.5 }, timeout: 7 }",
        ],
    ),
    (
        "assertScreenshot",
        &[
            "{ path: a.png, threshold: 5, mask: [{ x: 1, y: 2, width: 3, height: 4 }], cropOn: b }",
            "{ path: a.png, thresholdPercentage: 90 }",
        ],
    ),
    ("assertVideoPlaying", &["{ id: a, within: 900 }"]),
    ("assertVideoFrozen", &["{ id: a, within: 900 }"]),
    ("rememberBounds", &["{ id: a, as: b }"]),
    ("assertBoundsUnchanged", &["{ id: a, was: b, within: 3 }"]),
    (
        "neverVisible",
        &["{ id: a, during: [{ tapOn: b }], optional: true }"],
    ),
    (
        "stays",
        &[
            "{ visible: a, for: 900, optional: true, label: l }",
            "{ notVisible: a, during: [{ tapOn: b }] }",
            "{ shown: { id: a, below: 0.5 }, for: 900 }",
        ],
    ),
    ("extractTextWithAI", &["{ into: a, fields: [b] }"]),
    (
        "runFlow",
        &[
            "{ file: a.yaml, as: other, when: { visible: b }, env: { K: v }, label: l, optional: true }",
            "{ commands: [{ tapOn: b }] }",
        ],
    ),
    ("retry", &["{ maxRetries: 3, commands: [{ tapOn: b }] }"]),
    (
        "repeat",
        &[
            "{ times: 3, commands: [{ tapOn: b }], label: l, optional: true }",
            "{ while: { visible: a }, commands: [{ tapOn: b }] }",
        ],
    ),
    (
        "pressKey",
        &["{ key: enter, until: { visible: b }, within: 900, retries: 2 }"],
    ),
    ("back", &["{ label: l, optional: true }"]),
    (
        "launchApp",
        &[
            "{ appId: com.o, clearState: true, clearKeychain: true, stopApp: false, arguments: { a: b }, permissions: { camera: allow }, waitForInteractiveMs: 900, front: com.f }",
        ],
    ),
    ("stopApp", &["{ appId: com.o }"]),
    ("killApp", &["{ appId: com.o }"]),
    ("clearState", &["{ appId: com.o }"]),
    (
        "takeScreenshot",
        &[
            "{ name: s, annotate: [{ circle: { at: { x: 1, y: 2 } } }], cropOn: a }",
            "{ path: s, window: true }",
        ],
    ),
    (
        "scrollUntilVisible",
        &[
            "{ element: a, direction: up, timeout: 900, visibilityPercentage: 50, centerElement: true, label: l, optional: true }",
        ],
    ),
    (
        "swipe",
        &[
            "{ direction: left }",
            "{ over: a, from: 0.2, to: 0.8 }",
            "{ start: \"10%,10%\", end: \"20%,20%\" }",
        ],
    ),
    (
        "pinch",
        &[
            "{ over: a, from: 1, to: 2, duration: 900, pan: { x: 0.1, y: 0.2 }, panDuration: 777, runUp: none }",
            "{ at: \"50%,50%\", fromSpan: 0.2, toSpan: 0.6 }",
        ],
    ),
    (
        "drag",
        &["{ from: \"10%,10%\", to: \"20%,20%\", hold: 987, duration: 1234, release: 456 }"],
    ),
    (
        "mouseWheel",
        &["{ on: a, direction: up, notches: 3, ctrl: true }"],
    ),
    (
        "mouseDrag",
        &["{ from: a, to: b }", "{ from: a, by: { x: 10, y: 20 } }"],
    ),
    ("openLink", &["{ link: \"a://b\" }"]),
    (
        "sendPush",
        &[
            "{ title: t, body: b, data: { k: v } }",
            "{ payload: a.json }",
        ],
    ),
    ("setLocation", &["{ latitude: 1.5, longitude: 2.5 }"]),
    (
        "travel",
        &[
            "{ points: [{ latitude: 1, longitude: 2 }, { latitude: 3, longitude: 4 }], speedMps: 7 }",
            "{ points: [{ latitude: 1, longitude: 2 }, { latitude: 3, longitude: 4 }], speed_mps: 7 }",
        ],
    ),
    ("rotateCrown", &["{ rotations: 2, velocity: 3 }"]),
    ("setWindowSize", &["{ width: 800, height: 600 }"]),
    ("webview_eval", &["{ js: \"1\", assert_eq: \"1\" }"]),
    ("webViewEval", &["{ js: \"1\", assert_eq: \"1\" }"]),
    ("webviewEval", &["{ js: \"1\", assert_eq: \"1\" }"]),
    ("fixture", &["{ id: a, timeoutMs: 900 }"]),
    (
        "expect",
        &[
            "{ signal: a, timeoutMs: 900, window: { lastMs: 500 }, optional: true }",
            "{ signals: [a, b], order: strict }",
            "{ logClean: true }",
            "{ visible: a, timeoutMs: 900 }",
            "{ notVisible: a }",
            "{ shown: { id: a, atLeast: 0.5 }, timeoutMs: 900 }",
        ],
    ),
    ("waitForAnimationToEnd", &["{ timeout: 900 }"]),
    (
        "clearAppData",
        &[
            "{ launchArgs: [a], launchEnv: { K: v } }",
            "{ args: [a], env: { K: v } }",
        ],
    ),
    (
        "resetAppData",
        &["{ url: \"a://b\", waitFor: { sleepMs: 300 }, timeoutMs: 900 }"],
    ),
    ("clearUserDefaults", &["{ keys: [a], bundleId: com.o }"]),
    (
        "runScript",
        &["{ file: a.js, env: { K: v }, when: { visible: b }, label: l, optional: true }"],
    ),
];

/// Selector mappings that between them carry every selector key.
const SELECTORS: &[&str] = &[
    "{ id: a, label: b, text: c, role: button, name: d }",
    "{ id: a, near: b, below: c, above: d, leftOf: e, rightOf: f, inside: g, ancestor: h }",
    "{ id: a, nth: 2, enabled: false, selected: true, checked: true }",
    "{ id: a, index: 2 }",
    "{ id: a, first: true }",
    "{ id: a, last: true }",
    "{ ocrText: a, locales: [ja] }",
    "{ localizedText: { en: a } }",
    "{ localized_text: { en: a } }",
    "{ anchored: { anchor: a, dx: 1, dy: 2 } }",
    "{ anchorRelative: { anchor: a, dx: 1, dy: 2 } }",
    "{ fallback: [{ id: a }, { text: b }] }",
];

/// The keys of its own a selector verb cannot parse without.
const BESIDE: &[(&str, &str)] = &[
    ("inputText", "{ text: x }"),
    ("repeatTap", "{ times: 3 }"),
    ("rememberBounds", "{ as: b }"),
    ("assertBoundsUnchanged", "{ was: b }"),
    ("neverVisible", "{ during: [{ tapOn: b }] }"),
];

/// Mappings in which each nested mapping's keys are read, by the row's
/// name: the step, and the path down to the nested mapping.
const NESTED_SAMPLES: &[(&str, &str, &[&str])] = &[
    (
        "condition",
        "runFlow: { file: a.yaml, when: { platform: ios, visible: a, notVisible: b, \"true\": \"${X}\", label: l } }",
        &["runFlow", "when"],
    ),
    (
        "until",
        "tapOn: { id: a, until: { visible: b } }",
        &["tapOn", "until"],
    ),
    (
        "until",
        "tapOn: { id: a, until: { notVisible: b } }",
        &["tapOn", "until"],
    ),
    (
        "shown",
        "stays: { shown: { id: a, atLeast: 0.5 }, for: 900 }",
        &["stays", "shown"],
    ),
    (
        "shown",
        "stays: { shown: { id: a, below: 0.5 }, for: 900 }",
        &["stays", "shown"],
    ),
    (
        "anchored",
        "tapOn: { anchored: { anchor: a, dx: 1, dy: 2 } }",
        &["tapOn", "anchored"],
    ),
    (
        "ocrText",
        "tapOn: { ocrText: { text: a, locales: [ja] } }",
        &["tapOn", "ocrText"],
    ),
    (
        "text",
        "tapOn: { text: { regex: a, flags: m } }",
        &["tapOn", "text"],
    ),
    (
        "xy",
        "pinch: { over: a, from: 1, to: 2, pan: { x: 0.1, y: 0.2 } }",
        &["pinch", "pan"],
    ),
    (
        "mouseDrag.by",
        "mouseDrag: { from: a, by: { x: 10, y: 20 } }",
        &["mouseDrag", "by"],
    ),
    (
        "expect.signal",
        "expect: { signal: { regex: a, level: error, timeoutMs: 900, window: { lastMs: 5 } } }",
        &["expect", "signal"],
    ),
    (
        "expect.signals[]",
        "expect: { signals: [{ regex: a, level: error }] }",
        &["expect", "signals", "0"],
    ),
    (
        "expect.window",
        "expect: { signal: a, window: { sinceRun: } }",
        &["expect", "window"],
    ),
    (
        "expect.window",
        "expect: { signal: a, window: { sinceStep: 2 } }",
        &["expect", "window"],
    ),
    (
        "expect.window",
        "expect: { signal: a, window: { lastMs: 5 } }",
        &["expect", "window"],
    ),
    (
        "resetAppData.waitFor",
        "resetAppData: { url: \"a://b\", waitFor: { logLinePattern: a } }",
        &["resetAppData", "waitFor"],
    ),
    (
        "resetAppData.waitFor",
        "resetAppData: { url: \"a://b\", waitFor: { sleepMs: 5 } }",
        &["resetAppData", "waitFor"],
    ),
    (
        "travel.points[]",
        "travel: { points: [{ latitude: 1, longitude: 2 }, { latitude: 3, longitude: 4 }] }",
        &["travel", "points", "0"],
    ),
    (
        "assertScreenshot.mask[]",
        "assertScreenshot: { path: a.png, mask: [{ x: 1, y: 2, width: 3, height: 4 }] }",
        &["assertScreenshot", "mask", "0"],
    ),
    (
        "annotate[]",
        "takeScreenshot: { name: s, annotate: [{ circle: { at: { x: 1, y: 2 } } }] }",
        &["takeScreenshot", "annotate", "0"],
    ),
    (
        "annotate[]",
        "takeScreenshot: { name: s, annotate: [{ arrow: { from: { x: 1, y: 2 }, to: { x: 3, y: 4 } } }] }",
        &["takeScreenshot", "annotate", "0"],
    ),
    (
        "annotate[]",
        "takeScreenshot: { name: s, annotate: [{ line: { from: { x: 1, y: 2 }, to: { x: 3, y: 4 } } }] }",
        &["takeScreenshot", "annotate", "0"],
    ),
    (
        "annotate[]",
        "takeScreenshot: { name: s, annotate: [{ text: { at: { x: 1, y: 2 }, content: c } }] }",
        &["takeScreenshot", "annotate", "0"],
    ),
    (
        "annotate[]",
        "takeScreenshot: { name: s, annotate: [{ box: { at: { x: 1, y: 2 } } }] }",
        &["takeScreenshot", "annotate", "0"],
    ),
    (
        "annotate.circle",
        "takeScreenshot: { name: s, annotate: [{ circle: { at: { x: 1, y: 2 }, color: blue, radius: 7, stroke: 9 } }] }",
        &["takeScreenshot", "annotate", "0", "circle"],
    ),
    (
        "annotate.arrow",
        "takeScreenshot: { name: s, annotate: [{ arrow: { from: { x: 1, y: 2 }, to: { x: 3, y: 4 }, color: blue, stroke: 9 } }] }",
        &["takeScreenshot", "annotate", "0", "arrow"],
    ),
    (
        "annotate.line",
        "takeScreenshot: { name: s, annotate: [{ line: { from: { x: 1, y: 2 }, to: { x: 3, y: 4 }, color: blue, stroke: 9 } }] }",
        &["takeScreenshot", "annotate", "0", "line"],
    ),
    (
        "annotate.text",
        "takeScreenshot: { name: s, annotate: [{ text: { at: { x: 1, y: 2 }, content: c, color: blue, size: 9 } }] }",
        &["takeScreenshot", "annotate", "0", "text"],
    ),
    (
        "annotate.box",
        "takeScreenshot: { name: s, annotate: [{ box: { at: { x: 1, y: 2 }, width: 7, height: 8, color: blue, stroke: 9 } }] }",
        &["takeScreenshot", "annotate", "0", "box"],
    ),
    (
        "annotate.position",
        "takeScreenshot: { name: s, annotate: [{ circle: { at: { x: 1, y: 2 } } }] }",
        &["takeScreenshot", "annotate", "0", "circle", "at"],
    ),
    (
        "annotate.position",
        "takeScreenshot: { name: s, annotate: [{ circle: { at: { nx: 0.1, ny: 0.2 } } }] }",
        &["takeScreenshot", "annotate", "0", "circle", "at"],
    ),
];

/// A scalar each verb that takes one reads.
const SCALARS: &[(&str, &str)] = &[
    ("eraseText", "5"),
    ("assertTrue", "\"${A} > 0\""),
    ("assertScreenshot", "a.png"),
    ("pressKey", "enter"),
    ("startRecording", "out.mp4"),
    ("addMedia", "a.png"),
    ("openLink", "\"a://b\""),
    ("setOrientation", "landscape"),
    ("setPosture", "halfOpen"),
    ("rotateCrown", "2"),
    ("setWindowSize", "800x600"),
    ("waitForAnimationToEnd", "900"),
    ("resetAppData", "\"a://b\""),
    ("runFlow", "a.yaml"),
    ("runScript", "a.js"),
];

fn parse(yaml: &str) -> Result<Flow, String> {
    // the AI tier refuses at parse time unless it is on, before any key is read
    set_ai_assertions_override(Some(true));
    let parsed = parse_flow_yaml(&format!("appId: com.t\n---\n{yaml}"));
    set_ai_assertions_override(None);
    parsed.map_err(|e| e.to_string())
}

fn step(verb: &str, body: &Value) -> String {
    let mut step = Mapping::new();
    step.insert(Value::String(verb.into()), body.clone());
    serde_norway::to_string(&vec![Value::Mapping(step)]).expect("a step serializes")
}

/// `None` when taking `key` out of `body` changes what `verb` parses to;
/// otherwise what went wrong.
fn dropped(verb: &str, body: &Mapping, key: &str) -> Option<String> {
    let with = match parse(&step(verb, &Value::Mapping(body.clone()))) {
        Ok(flow) => flow,
        Err(said) => return Some(format!("`{verb}: {body:?}` does not parse: {said}")),
    };
    let mut without = body.clone();
    without.remove(Value::String(key.into()));
    match parse(&step(verb, &Value::Mapping(without))) {
        Ok(flow) if flow == with => Some(format!("`{verb}.{key}` is listed and changes nothing")),
        Ok(_) | Err(_) => None,
    }
}

fn mapping(yaml: &str) -> Mapping {
    match serde_norway::from_str(yaml).expect("a sample is yaml") {
        Value::Mapping(map) => map,
        other => panic!("a sample is a mapping, got {other:?}"),
    }
}

fn has(map: &Mapping, key: &str) -> bool {
    map.contains_key(Value::String(key.into()))
}

#[test]
fn a_key_a_verb_lists_changes_what_the_step_means() {
    let mut bad = Vec::new();
    let mut cells = 0;
    for row in VERB_KEYS {
        let bodies: Vec<Mapping> = SAMPLES
            .iter()
            .filter(|(verb, _)| *verb == row.verb)
            .flat_map(|(_, bodies)| bodies.iter().map(|b| mapping(b)))
            .collect();
        for key in row.own() {
            match bodies.iter().find(|body| has(body, key)) {
                Some(body) => bad.extend(dropped(row.verb, body, key)),
                None => bad.push(format!("`{}.{key}` has no sample", row.verb)),
            }
            cells += 1;
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {cells}: {}",
        bad.len(),
        bad.join("; ")
    );
    let listed: usize = VERB_KEYS.iter().map(|row| row.own().len()).sum();
    assert_eq!(cells, listed);
    assert!(cells > 150, "walked {cells} cells");
}

#[test]
fn a_selector_key_changes_what_the_step_means_on_every_verb_that_takes_one() {
    let bodies: Vec<Mapping> = SELECTORS.iter().map(|b| mapping(b)).collect();
    let mut bad = Vec::new();
    let mut verbs = 0;
    for row in VERB_KEYS {
        if !matches!(row.keys, Keys::Selector(_)) || row.verb == "expect" {
            continue;
        }
        let beside = BESIDE
            .iter()
            .find(|(verb, _)| *verb == row.verb)
            .map(|(_, body)| mapping(body))
            .unwrap_or_default();
        for key in SELECTOR_KEYS {
            let Some(body) = bodies.iter().find(|body| has(body, key)) else {
                bad.push(format!("selector key `{key}` has no sample"));
                continue;
            };
            let mut body = body.clone();
            body.extend(beside.clone());
            bad.extend(dropped(row.verb, &body, key));
        }
        verbs += 1;
    }
    assert!(bad.is_empty(), "{}: {}", bad.len(), bad.join("; "));
    // tapOn, doubleTapOn, longPressOn, repeatTap, inputText, copyTextFrom,
    // assertVisible, assertNotVisible, assertVideoPlaying,
    // assertVideoFrozen, rememberBounds, assertBoundsUnchanged,
    // neverVisible, hoverOn, rightClickOn
    assert_eq!(verbs, 15);
}

/// Follow `path` (keys, or an index into a list) down from a step.
fn at<'a>(value: &'a mut Value, path: &[&str]) -> &'a mut Mapping {
    let mut here = value;
    for part in path {
        here = match here {
            Value::Sequence(list) => &mut list[part.parse::<usize>().expect("an index")],
            other => other.get_mut(*part).expect("the path is in the sample"),
        };
    }
    here.as_mapping_mut().expect("the path ends at a mapping")
}

#[test]
fn a_key_a_nested_mapping_lists_changes_what_the_step_means() {
    let mut bad = Vec::new();
    let mut cells = 0;
    for nested in NESTED {
        for key in nested.keys {
            let found = NESTED_SAMPLES.iter().find_map(|(name, yaml, path)| {
                let mut step: Value = serde_norway::from_str(yaml).expect("a sample is yaml");
                (*name == nested.name && has(at(&mut step, path), key)).then_some((step, path))
            });
            let Some((with, path)) = found else {
                bad.push(format!("`{}.{key}` has no sample", nested.name));
                cells += 1;
                continue;
            };
            let mut without = with.clone();
            at(&mut without, path).remove(Value::String((*key).into()));
            let yaml = |step: &Value| serde_norway::to_string(&vec![step]).expect("serializes");
            match (parse(&yaml(&with)), parse(&yaml(&without))) {
                (Err(said), _) => bad.push(format!("{}.{key}: {said}", nested.name)),
                (Ok(a), Ok(b)) if a == b => {
                    bad.push(format!(
                        "`{}.{key}` is listed and changes nothing",
                        nested.name
                    ));
                }
                (Ok(_), _) => {}
            }
            cells += 1;
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {cells}: {}",
        bad.len(),
        bad.join("; ")
    );
    let listed: usize = NESTED.iter().map(|n| n.keys.len()).sum();
    assert_eq!(cells, listed);
    assert!(cells > 60, "walked {cells} cells");
}

#[test]
fn a_form_a_verb_lists_parses() {
    let mut bad = Vec::new();
    let mut cells = 0;
    for row in VERB_KEYS {
        let scalar = SCALARS
            .iter()
            .find(|(verb, _)| *verb == row.verb)
            .map_or("zz", |(_, value)| *value);
        let forms = [
            (row.bare, format!("- {}\n", row.verb)),
            (row.scalar, format!("- {}: {scalar}\n", row.verb)),
            (row.list, format!("- {}: [a.png, b.png]\n", row.verb)),
        ];
        for (_, yaml) in forms.iter().filter(|(listed, _)| *listed) {
            if let Err(said) = parse(yaml) {
                bad.push(format!("`{}` is a listed form: {said}", yaml.trim()));
            }
            cells += 1;
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {cells}: {}",
        bad.len(),
        bad.join("; ")
    );
    let listed: usize = VERB_KEYS
        .iter()
        .map(|r| usize::from(r.bare) + usize::from(r.scalar) + usize::from(r.list))
        .sum();
    assert_eq!(cells, listed);
    assert!(cells > 50, "walked {cells} cells");
}

/// Every sample step, written on one line and as a block, means after
/// `smix migrate` what it meant before.
#[test]
fn a_step_with_any_listed_key_means_the_same_after_the_codemod() {
    let migrator = smix_migrate::Migrator::default();
    let mut bad = Vec::new();
    let mut steps = 0;
    for (verb, bodies) in SAMPLES {
        for body in *bodies {
            let inline = format!("- {verb}: {body}\n");
            let block = step(verb, &Value::Mapping(mapping(body)));
            for yaml in [inline, block] {
                let before = format!("appId: com.t\n---\n{yaml}");
                let (after, _) = migrator.migrate(&before).expect("codemod ran");
                set_ai_assertions_override(Some(true));
                let pair = (parse_flow_yaml(&before), parse_flow_yaml(&after));
                set_ai_assertions_override(None);
                match pair {
                    (Ok(meant), Ok(means)) if meant == means => {}
                    (Ok(_), Ok(_)) => bad.push(format!("`{}` means something else", yaml.trim())),
                    (Err(e), _) => bad.push(format!("`{}` before: {e}", yaml.trim())),
                    (_, Err(e)) => bad.push(format!("`{}` after: {e}", yaml.trim())),
                }
                steps += 1;
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {steps}: {}",
        bad.len(),
        bad.join("; ")
    );
    let samples: usize = SAMPLES.iter().map(|(_, bodies)| bodies.len()).sum();
    assert_eq!(steps, 2 * samples);
    assert!(steps > 120, "walked {steps} steps");
}
