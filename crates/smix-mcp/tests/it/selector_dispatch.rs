//! Every tool that takes a selector answers for the forms that cannot be
//! resolved, and the schema does not promise anything it does not do.
//!
//! `Point` and `Fallback` are dispatched by the caller and never reach a
//! match in the tree — the resolver returns false for both by design. A
//! tool that takes one and calls `App::find` or `App::tap` does not fail:
//! it reports that a place the touch could plainly reach is not there.
//! Silence is the failure mode, so this is a source-level assertion.
//!
//! The other half matters more here than anywhere else in the codebase.
//! The doc comments on `SelectorParams` are serialized into the tool
//! schema and are the *only* documentation the calling agent ever sees.
//! A sentence there that the code does not honour is not a stale comment
//! — it is an instruction to an agent that will act on it.

use std::fs;

const PARAMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/selector_params.rs");

use super::tool_bodies::{code_only, tools};

fn action(source: &str, name: &str) -> String {
    let start = source.find(&format!("async fn {name}")).expect("action");
    let end = source[start..].find("\n}").expect("end of action");
    code_only(&source[start..start + end])
}

#[derive(Clone, Copy)]
enum Form {
    Point,
    Chain,
}

fn drag_dispatch(form: Form, drag: &str) -> String {
    assert!(drag.contains("app.drag_between("));
    let sdk = include_str!("../../../smix-sdk/src/drag.rs");
    assert!(action(sdk, "drag_between(").contains("smix_driver::locate_all_for("));
    let locate = include_str!("../../../smix-driver/src/locate.rs");
    assert!(action(locate, "locate_all_for<").contains("locate_all(p, targets,"));
    let both = action(locate, "locate_all<");
    assert!(both.contains("one(p, target,"));
    match form {
        Form::Point => action(locate, "one<"),
        Form::Chain => both,
    }
}

// Inspect the function that dispatches the form, excluding the handler's
// description of the result and checks on individual layers of a chain.
fn tool_bodies(form: Form) -> Vec<(String, String)> {
    let bounded = include_str!("../../src/bounded.rs");
    let mut out = Vec::new();
    for (tool, handler) in tools() {
        if !handler.contains("to_selector()") {
            continue;
        }
        let name = tool.strip_prefix("smix_").unwrap();
        let body = match (name, form) {
            ("find" | "fill" | "scroll", _)
            | ("assert_visible" | "assert_not_visible", Form::Point)
            | ("long_press" | "double_tap", Form::Chain) => handler,
            _ => {
                assert!(handler.contains(&format!("bounded::{name}(")));
                let bounded_action = action(bounded, &format!("{name}("));
                if name == "drag" {
                    drag_dispatch(form, &bounded_action)
                } else {
                    bounded_action
                }
            }
        };
        out.push((name.to_owned(), body));
    }
    assert_eq!(out.len(), 10);
    out
}

/// Every tool that takes a selector says what it does with a point:
/// dispatches it, or refuses it. Handing it to the resolver is the third
/// option and the wrong one.
#[test]
fn every_selector_tool_answers_for_a_point() {
    let tools = tool_bodies(Form::Point);
    for (name, body) in &tools {
        assert!(
            body.contains("point_of(&sel)")
                || body.contains("point_of(sel)")
                || body.contains("Selector::Point {"),
            "smix_{name} takes a selector and never asks whether it is a point. \
             It will hand one to the resolver, which answers 'not found' about a \
             place the touch could have reached"
        );
    }
}

/// The schema's promises are kept. `point`'s doc tells the agent that
/// find, assert and fill refuse a point; three of those four did.
#[test]
fn the_schema_promises_only_what_the_tools_do() {
    let params = fs::read_to_string(PARAMS).expect("selector_params.rs");
    let doc: String = params
        .lines()
        .filter(|l| l.trim_start().starts_with("///"))
        .collect::<Vec<_>>()
        .join(" ");
    let promised: Vec<&str> = ["found", "asserted", "filled"]
        .into_iter()
        .filter(|verb| doc.contains(verb))
        .collect();
    assert!(
        !promised.is_empty(),
        "the point doc names no refusing tool — this test is reading air"
    );

    let tools = tool_bodies(Form::Point);
    for (verb, tool) in [
        ("found", "find"),
        ("asserted", "assert_visible"),
        ("filled", "fill"),
    ] {
        if !promised.contains(&verb) {
            continue;
        }
        let (_, body) = tools
            .iter()
            .find(|(n, _)| n == tool)
            .unwrap_or_else(|| panic!("smix_{tool} exists"));
        assert!(
            body.contains("point_of(&sel)")
                || body.contains("point_of(sel)")
                || body.contains("Selector::Point {"),
            "the schema tells the agent a point cannot be {verb}, and smix_{tool} \
             never checks. That doc is the agent's only documentation; a promise \
             in it that the code does not keep is an instruction to act wrongly"
        );
    }
}

/// Same rule, same reason, for chains. `Fallback` is dispatched by the
/// caller too — the resolver returns false for it — so a tool that hands
/// one to `App::find` gets a single no where the caller asked for several
/// tries, and cannot tell that from the thing being absent.
#[test]
fn every_selector_tool_answers_for_a_chain() {
    let tools = tool_bodies(Form::Chain);
    for (name, body) in &tools {
        if name == "assert_not_visible" {
            let (before_ocr, _) = body
                .split_once("if ocr_text_of(sel)")
                .expect("single OCR branch");
            let branch = before_ocr
                .split_once("if let Some(layers) = chain_of(sel)")
                .expect("chain branch")
                .1;
            let branch = branch.split_once('}').unwrap().0;
            assert!(branch.contains("chain_actions::wait_for_absence(app, sel, &layers, bound)"));
        }
        assert!(
            body.contains("chain_of(&sel)")
                || body.contains("chain_of(sel)")
                || body.contains("Selector::Fallback {"),
            "smix_{name} takes a selector and never asks whether it is a chain.              It will hand one to the resolver, which says no once instead of              trying each layer"
        );
    }
}

/// A chain is only worth having if some tool walks it. If every tool
/// refused, the field would be documentation for a capability nobody has.
#[test]
fn at_least_one_tool_walks_the_chain() {
    let walkers: Vec<String> = tool_bodies(Form::Chain)
        .into_iter()
        .filter(|(_, b)| {
            [
                "first_visible_layer",
                "for (i, layer)",
                "chain::walked(",
                "_chain(",
            ]
            .iter()
            .any(|walk| b.contains(walk))
        })
        .map(|(n, _)| n)
        .collect();
    assert!(
        walkers.len() >= 3,
        "only {walkers:?} walk a chain — a field every tool refuses is a          promise in the schema with nothing behind it"
    );
}
