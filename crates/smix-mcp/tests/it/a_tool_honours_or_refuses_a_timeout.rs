use super::{a_bound_reaches_the_device::app_seeing, server::Server, source_tree};
use serde_json::{Value, json};
use smix_mcp::{
    SelectorParams, UNBOUND_HINT, bounded,
    timeout::{FIND, Row, TABLE},
};
use std::collections::BTreeMap;
use std::path::Path;

fn selector_properties<'a>(
    root: &'a Value,
    schema: &'a Value,
) -> Option<&'a serde_json::Map<String, Value>> {
    if let Some(ptr) = schema["$ref"].as_str().and_then(|p| p.strip_prefix('#')) {
        return root.pointer(ptr).and_then(|s| selector_properties(root, s));
    }
    if let Some(props) = schema["properties"]
        .as_object()
        .filter(|p| p.contains_key("ocrText"))
    {
        return Some(props);
    }
    for alternatives in ["anyOf", "oneOf"] {
        if let Some(props) = schema[alternatives]
            .as_array()
            .and_then(|alts| alts.iter().find_map(|s| selector_properties(root, s)))
        {
            return Some(props);
        }
    }
    schema
        .get("items")
        .and_then(|s| selector_properties(root, s))
}

#[test]
fn every_tool_that_takes_a_selector_is_in_the_table() {
    let tools = Server::initialized().listed();
    assert_eq!(tools.len(), 25);
    let mut advertised = BTreeMap::new();
    for tool in &tools {
        let name = tool["name"].as_str().expect("name");
        let schema = &tool["inputSchema"];
        let root_selector = selector_properties(schema, schema);
        let mut selectors = Vec::new();
        if let Some(props) = root_selector {
            selectors.push(("", props));
        }
        for (slot, field) in schema["properties"].as_object().into_iter().flatten() {
            if slot == "fallback" && root_selector.is_some() {
                continue;
            }
            if let Some(props) = selector_properties(schema, field) {
                selectors.push((slot.as_str(), props));
            }
        }
        selectors.sort_unstable_by_key(|(slot, _)| *slot);
        if !selectors.is_empty() {
            for (slot, props) in &selectors {
                let nested = selector_properties(schema, &props["fallback"]).unwrap_or_else(|| {
                    panic!("{name} {slot}: no selector for a fallback item in {schema}")
                });
                assert_eq!(
                    nested, *props,
                    "{name} {slot}: root and fallback item fields"
                );
                assert!(props.contains_key("timeoutMs"), "{name} {slot}");
            }
            advertised.insert(
                name,
                selectors
                    .into_iter()
                    .map(|(slot, _)| slot)
                    .collect::<Vec<_>>(),
            );
        }
    }
    assert_eq!(advertised.len(), 10);
    assert_eq!(advertised.values().map(Vec::len).sum::<usize>(), 11);
    let table = TABLE
        .iter()
        .map(|row| match row {
            Row::Honours(row) => (row.tool, row.slots.to_vec()),
            Row::Refuses(row) => (row.tool, row.slots.to_vec()),
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(advertised, table);
}

#[test]
fn selector_slots_in_the_source_account_for_the_advertised_slots() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = source_tree::files(&dir, "rs");
    assert!(files.len() >= 7);
    let source: String = files.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(source.matches("Parameters<SelectorParams>").count(), 6);
    assert_eq!(source.matches(": SelectorParams,").count(), 5);
    assert_eq!(source.matches("Option<SelectorParams>").count(), 0);
    assert_eq!(source.matches("Vec<SelectorParams>").count(), 1);
    let counts: BTreeMap<_, _> = files
        .iter()
        .filter_map(|(path, text)| {
            let mentions = text
                .lines()
                .filter(|l| l.contains("SelectorParams"))
                .count();
            (mentions > 0).then(|| (path.file_name().unwrap().to_str().unwrap(), mentions))
        })
        .collect();
    assert_eq!(
        counts,
        BTreeMap::from([
            ("act_tools.rs", 1),
            ("frames.rs", 2),
            ("gestures.rs", 5),
            ("lib.rs", 1),
            ("main.rs", 2),
            ("more_tools.rs", 1),
            ("read_tools.rs", 3),
            ("selector_params.rs", 4),
        ])
    );
    assert_eq!(counts.values().sum::<usize>(), 19);
}

fn arguments(name: &str, slots: &[&str], timeout_ms: Option<u64>) -> Value {
    let selector = |i| {
        let mut v = json!({"id": format!("target-{i}")});
        if let Some(ms) = timeout_ms {
            v["timeoutMs"] = json!(ms);
        }
        v
    };
    if slots == [""] {
        return selector(0);
    }
    let mut args = json!({});
    for (i, slot) in slots.iter().enumerate() {
        args[slot] = selector(i);
    }
    if name == smix_mcp::timeout::FILL.tool {
        args["text"] = json!("hello");
    }
    args
}

fn assert_error(err: &Value, message: &str) {
    assert_eq!(err["code"], -32602, "{err}");
    assert_eq!(err["message"], message, "{err}");
}

#[test]
fn the_one_refusal_is_said_before_binding() {
    let mut server = Server::initialized();
    let mut accepted = 0;
    let mut refused = 0;
    for row in TABLE {
        match row {
            Row::Honours(row) => {
                accepted += 1;
                let with = server.tool_error(row.tool, arguments(row.tool, row.slots, Some(1)));
                let without = server.tool_error(row.tool, arguments(row.tool, row.slots, None));
                assert_error(&without, UNBOUND_HINT);
                assert_eq!(with, without, "{}", row.tool);
            }
            Row::Refuses(row) => {
                refused += 1;
                let reply = server.tool_error(row.tool, arguments(row.tool, row.slots, Some(1)));
                assert_error(&reply, row.sentence);
            }
        }
    }
    assert_eq!((accepted, refused), (9, 1));
}

#[test]
fn points_and_drag_ends_refuse_bounds_that_have_no_single_lookup() {
    let mut server = Server::initialized();
    let point = "a point is touched where it is, so there is nothing to look for; timeoutMs takes a selector that names an element";
    let conflict = "a drag has one bound for finding both ends; give timeoutMs on from or on to, or the same value on both";
    for (tool, args, message) in [
        ("smix_tap", json!({"point":"50%,50%","timeoutMs":0}), point),
        (
            "smix_double_tap",
            json!({"point":"50%,50%","timeoutMs":0}),
            point,
        ),
        (
            "smix_long_press",
            json!({"target":{"point":"50%,50%","timeoutMs":0}}),
            point,
        ),
        (
            "smix_drag",
            json!({"from":{"point":"10%,10%","timeoutMs":0},"to":{"point":"90%,90%"}}),
            point,
        ),
        (
            "smix_drag",
            json!({"from":{"id":"a","timeoutMs":0},"to":{"id":"b","timeoutMs":1}}),
            conflict,
        ),
    ] {
        assert_error(&server.tool_error(tool, args), message);
    }
    for (tool, args) in [
        (
            "smix_tap",
            json!({"fallback":[{"id":"a"},{"point":"50%,50%"}],"timeoutMs":0}),
        ),
        (
            "smix_drag",
            json!({"from":{"point":"10%,10%","timeoutMs":0},"to":{"id":"b"}}),
        ),
    ] {
        assert_error(&server.tool_error(tool, args), UNBOUND_HINT);
    }
}

#[tokio::test]
async fn the_refusals_destination_takes_every_shape_that_was_refused() {
    let mut server = Server::initialized();
    let destination = FIND.instead;
    assert_eq!(
        TABLE
            .iter()
            .filter(|row| matches!(row, Row::Refuses(_)))
            .count(),
        1
    );
    let shapes = [
        json!({"id":"x"}),
        json!({"text":"x"}),
        json!({"label":"x"}),
        json!({"role":"button","name":"never shown"}),
        json!({"ocrText":"x"}),
        json!({"fallback":[{"id":"x"},{"id":"y"}]}),
    ];
    let mut looked = 0;
    for mut args in shapes {
        args["timeoutMs"] = json!(1);
        let refusal = server.tool_error(FIND.tool, args.clone());
        assert_error(&refusal, FIND.sentence);
        let accepted = server.tool_error(destination.tool, args.clone());
        // both are invalid-params on the wire; only the accepted call reached the binding check
        assert_error(&accepted, UNBOUND_HINT);
        assert_ne!(accepted, refusal);

        let params: SelectorParams = serde_json::from_value(args).expect("selector");
        let sel = params.to_selector().expect("valid shape");
        let look = destination.bound(params.timeout_ms, &sel).expect("bound");
        let (asked, app) = app_seeing(&[false]);
        let miss = bounded::assert_visible(&app, &sel, look)
            .await
            .expect_err("target absent");
        assert!(
            miss.said.contains("not visible") || miss.said.contains("fallback layers missed"),
            "{}",
            miss.said
        );
        assert!(!asked.methods().is_empty());
        assert!(miss.looked.is_some(), "{miss:?}");
        looked += 1;
    }
    assert_eq!(looked, 6);
}
