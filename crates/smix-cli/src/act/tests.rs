/// No surface that takes a caller-supplied value may echo it.
///
/// Source-level, and that is deliberate: the leak is a `println!`
/// argument, so the thing to pin is that the argument is not there.
/// A behavioural test would have to capture stdout of a command that
/// needs a device, and would not run where this must hold — on every
/// build, on every machine.
///
/// Found in production: `smix fill` printed a staging account's
/// password into a session transcript on 2026-08-09, defeating a
/// caller who had deliberately kept it in a shell variable.
///
/// The act module is read as a whole tree at run time, so a command
/// moved into a submodule file stays under the check; each surface must
/// still show a `filled` line, or the check would be reading nothing.
#[test]
fn no_surface_echoes_a_value_the_caller_supplied() {
    fn rs_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_under(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut cli = vec![crates.join("smix-cli/src/act.rs")];
    rs_under(&crates.join("smix-cli/src/act"), &mut cli);
    let mut mcp = Vec::new();
    rs_under(&crates.join("smix-mcp/src"), &mut mcp);
    assert!(!mcp.is_empty(), "smix-mcp/src read as no files");
    let surfaces = [("smix-cli/act", cli), ("smix-mcp/src", mcp)];
    for (name, files) in surfaces {
        let mut seen = 0;
        for f in files {
            let src =
                std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            for line in src.lines() {
                let l = line.trim();
                if !l.starts_with("//") && l.contains("filled") {
                    seen += 1;
                    assert!(
                        !l.contains("{text}")
                            && !l.contains("params.text\"")
                            && !l.contains("`{text}`"),
                        "{name} echoes the filled value: {l}"
                    );
                }
            }
        }
        assert!(
            seen > 0,
            "{name}: no `filled` line read — the check is reading nothing"
        );
    }
}

use super::*;

fn node_with(id: Option<&str>, label: Option<&str>, text: Option<&str>) -> smix_screen::A11yNode {
    smix_screen::A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        drawing_order: None,
        takes_touches: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        unreadable_application_windows: None,
        window_frame: None,
        raw_type: "other".into(),
        element_type_raw: 1,
        role: None,
        identifier: id.map(String::from),
        label: label.map(String::from),
        title: None,
        placeholder_value: None,
        value: None,
        text: text.map(String::from),
        bounds: smix_screen::Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

// ⑤: the Android human tree showed only id + label, so `SUBMIT` (which
// lives in `text` on Android, with label empty) was invisible while
// present in --json. text has to print in its own position — not folded
// into id/label — and an empty text must not leave a `text=` ghost.
#[test]
fn an_element_a_touch_does_not_reach_says_so() {
    let mut row = node_with(Some("device-row"), None, None);
    assert!(!outline_line(&row, 0).contains("covered"));
    row.hittable = Some(false);
    assert!(outline_line(&row, 0).contains("(covered — a touch does not reach it)"));
}

#[test]
fn outline_line_shows_text_in_its_own_position() {
    let submit = node_with(Some("fixture_submit"), None, Some("SUBMIT"));
    let line = outline_line(&submit, 0);
    assert!(
        line.contains(r#"id="fixture_submit""#),
        "id in its place: {line}"
    );
    assert!(
        line.contains(r#"text="SUBMIT""#),
        "text in its place: {line}"
    );
    assert!(line.contains(r#"label="""#), "label still printed: {line}");
    assert!(
        !line.contains(r#"id="SUBMIT""#),
        "text must not bleed into id: {line}"
    );

    // A node with no text must not grow a `text=` field.
    let bare = node_with(Some("statusBarBackground"), None, None);
    assert!(
        !outline_line(&bare, 0).contains("text="),
        "empty text prints nothing: {}",
        outline_line(&bare, 0)
    );
}

use std::sync::Mutex;

/// Serialize env-touching tests. SMIX_RUNNER_PORT is a
/// process-global, so the three `runner_port_from_env_*` tests must
/// not race when cargo runs the test binary multi-threaded (default).
/// A test that parses a whole command line goes through
/// `crate::args::parsed`, which holds it too: clap reads the variable for
/// every `--runner-port`.
pub(crate) static ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn parse_selector_id() {
    let s = parse_selector("id:btn-take-photo").expect("parse id");
    assert!(matches!(s, Selector::Id { id, .. } if id == "btn-take-photo"));
}

#[test]
fn parse_selector_text_plain() {
    let s = parse_selector("text:Welcome to smix").expect("parse text");
    match s {
        Selector::Text { text, .. } => {
            assert!(matches!(text, Pattern::Text(t) if t == "Welcome to smix"));
        }
        _ => panic!("expected Selector::Text"),
    }
}

#[test]
fn parse_selector_label() {
    let s = parse_selector("label:Settings").expect("parse label");
    assert!(matches!(s, Selector::Label { label, .. } if label == "Settings"));
}

#[test]
fn parse_selector_role_button() {
    let s = parse_selector("role:button").expect("parse role");
    assert!(matches!(
        s,
        Selector::Role {
            role: smix_screen::Role::Button,
            ..
        }
    ));
}

/// One word, one meaning, on every surface a person types it into.
///
/// The CLI read roles through `role_from_raw_type` — the wire's own
/// `rawType` strings — while yaml and MCP read the same word through
/// `role_from_name`, which is what a person writes. So `role:Button`
/// worked in a flow and was refused here, and the refusal did not
/// even list what was on offer. Every word the wire form accepted then,
/// the written form accepts too and maps to the same Role; the one later
/// exception is the wire's `textView`, read as `TextField`, which a
/// person writes as `textField`. Widening loses nothing.
#[test]
fn the_cli_reads_the_same_role_vocabulary_as_yaml_and_mcp() {
    for (written, expected) in [
        ("role:Button", smix_screen::Role::Button),
        ("role:BUTTON", smix_screen::Role::Button),
        ("role:text_field", smix_screen::Role::TextField),
        ("role:heading", smix_screen::Role::StaticText),
        ("role:tab", smix_screen::Role::Tab),
    ] {
        let s = parse_selector(written)
            .unwrap_or_else(|e| panic!("{written} is accepted in yaml and MCP: {e}"));
        assert!(
            matches!(&s, Selector::Role { role, .. } if *role == expected),
            "{written} resolved to something else"
        );
    }
}

/// The words that already worked keep working — widening is not the
/// same as replacing.
#[test]
fn the_wire_spellings_still_parse() {
    for w in ["role:button", "role:textField", "role:staticText"] {
        assert!(parse_selector(w).is_ok(), "{w}");
    }
}

/// A word in neither vocabulary is refused with the vocabulary shown.
/// The old refusal said "unknown role `x`" and stopped there.
#[test]
fn an_unknown_role_shows_what_is_on_offer() {
    let e = parse_selector("role:widget").expect_err("not a role");
    assert!(e.contains("widget"), "{e}");
    assert!(
        e.contains("button"),
        "the accepted list has to be in it: {e}"
    );
}

/// Was `returns_none`. It returns the reason now — the same refusal,
/// with the half a reader needs added to it.
#[test]
fn parse_selector_unknown_kind_says_why() {
    assert!(parse_selector("xpath://*[1]").is_err());
    assert!(parse_selector("nope").is_err()); // no colon
}

/// An unset variable is `None`, not the default.
///
/// The distinction is the whole point: `None` lets the registry
/// answer next, and 22087 would not.
#[test]
fn runner_port_from_env_is_none_when_unset() {
    let _g = ENV_LOCK.lock().unwrap();
    // SAFETY: ENV_LOCK serializes env churn across the 3 tests in this
    // module that touch SMIX_RUNNER_PORT.
    unsafe { std::env::remove_var("SMIX_RUNNER_PORT") };
    assert_eq!(runner_port_from_env_opt().ok(), Some(None));
}

#[test]
fn runner_port_from_env_reads_override() {
    let _g = ENV_LOCK.lock().unwrap();
    // SAFETY: as above.
    unsafe { std::env::set_var("SMIX_RUNNER_PORT", "22099") };
    assert_eq!(runner_port_from_env_opt().ok(), Some(Some(22099)));
    unsafe { std::env::remove_var("SMIX_RUNNER_PORT") };
}

/// A value that is set and is not a port is an error, not "unset": read
/// as `None` it would hand the port to the registry or 22087, and the
/// run would dial a runner the caller did not name.
#[test]
fn runner_port_from_env_refuses_a_value_that_is_not_a_port() {
    let _g = ENV_LOCK.lock().unwrap();
    // SAFETY: as above.
    unsafe { std::env::set_var("SMIX_RUNNER_PORT", "not-a-port") };
    let got = runner_port_from_env_opt();
    unsafe { std::env::remove_var("SMIX_RUNNER_PORT") };
    assert!(
        got.is_err(),
        "a bad SMIX_RUNNER_PORT read as {:?}",
        got.ok()
    );
}

#[test]
fn parse_direction_four_compass_dirs() {
    assert_eq!(parse_direction("up"), Some(SwipeDirection::Up));
    assert_eq!(parse_direction("down"), Some(SwipeDirection::Down));
    assert_eq!(parse_direction("left"), Some(SwipeDirection::Left));
    assert_eq!(parse_direction("right"), Some(SwipeDirection::Right));
    assert_eq!(parse_direction("nope"), None);
    assert_eq!(parse_direction("UP"), None); // case-sensitive
}

#[test]
fn the_popups_are_a_field_of_one_object_with_every_field_the_runner_gave() {
    let wire = serde_json::json!({
        "id": "popup-0", "type": "alert", "source": "com.apple.springboard",
        "title": "\u{201c}App\u{201d} Would Like to Send You Notifications", "body": "",
        "buttons": [{
            "id": "b-0", "label": "Allow", "role": "default",
            "dangerous": false, "outcomeHint": null,
        }],
    });
    let popup: smix_runner_wire::SystemPopup =
        serde_json::from_value(wire.clone()).expect("the runner's shape");
    let said = crate::outcome::read_object(true, &popups_fields(&[popup]));
    assert_eq!(said, serde_json::json!({ "ok": true, "popups": [wire] }));
    let none: [smix_runner_wire::SystemPopup; 0] = [];
    assert_eq!(popups_fields(&none)["popups"], serde_json::json!([]));
}

#[test]
fn find_says_whether_it_exists_and_which_selector_it_was_asked() {
    assert_eq!(
        serde_json::Value::Object(find_fields("id:login", false, None)),
        serde_json::json!({ "exists": false, "selector": "id:login", "reachable": null })
    );
    let covered = find_fields("id:login", true, Some(false));
    assert_eq!(covered["exists"], true);
    assert_eq!(covered["reachable"], false);
    assert_eq!(find_fields("id:login", true, Some(true))["reachable"], true);
}

#[test]
fn a_wait_says_what_it_found_and_how_long_it_took() {
    assert_eq!(
        serde_json::Value::Object(wait_fields(true, 250)),
        serde_json::json!({ "found": true, "waitedMs": 250 })
    );
}
