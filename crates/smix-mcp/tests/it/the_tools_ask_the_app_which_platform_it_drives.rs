//! No tool decides by itself that its device is an iOS one: each asks the
//! `App` it drives through, and says what it does on either platform. Here
//! no call reaches an Android device, so the source and the listed
//! descriptions show it.

use super::{
    server::Server,
    source_tree,
    tool_bodies::{code_only, tools},
};
use serde_json::Value;
use std::path::Path;

#[test]
fn a_tool_s_platform_is_its_app_s() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = source_tree::files(&src, "rs");
    assert_eq!(files.len(), 29, "source files read");
    let mut naming = Vec::new();
    for (path, text) in &files {
        let shipping = text.split("#[cfg(test)]").next().expect("the first part");
        let code = code_only(shipping);
        let file = path.strip_prefix(&src).expect("under src/").display();
        for one in ["Platform::Ios", "Platform::Android"] {
            if code.contains(one) {
                naming.push(format!("{file}: {one}"));
            }
        }
        assert!(
            !code.contains("open_session_in_place"),
            "{file} opens an iOS session whatever it drives; attach_in_place asks"
        );
    }
    assert_eq!(
        naming,
        [
            "data_tools.rs: Platform::Ios",
            "data_tools.rs: Platform::Android",
            "devices.rs: Platform::Ios",
            "devices.rs: Platform::Android",
            "session.rs: Platform::Ios",
            "session.rs: Platform::Android",
            "use_tools.rs: Platform::Ios",
            "use_tools.rs: Platform::Android",
        ],
        "the files that name a platform themselves"
    );

    let mut asking = 0;
    for (tool, call) in [
        ("smix_use", "next.attach_in_place(bundle,true)"),
        ("smix_use", "Platform::Ios=>ios::bring_up(&target,app)"),
        (
            "smix_use",
            "Platform::Android=>android::bring_up(&target,app)",
        ),
        ("smix_use", "Platform::Ios=>ios::already_driving("),
        (
            "smix_launch_app",
            "app.attach_in_place(&params.bundle_id,false)",
        ),
        (
            "smix_launch_app",
            "ReadOnceAt::McpLaunchApp,app.driver().platform()",
        ),
        (
            "smix_stop_app",
            "ReadOnceAt::SimTerminate,app.driver().platform()",
        ),
        (
            "smix_diagnostic_dump",
            "diagnostic_refused(app.driver().platform())",
        ),
        (
            "smix_hide_keyboard",
            "ReadOnceAt::HideKeyboard,app.driver().platform()",
        ),
    ] {
        let body: String = tools()[tool].split_whitespace().collect();
        assert_eq!(body.matches(call).count(), 1, "{tool}: {call}");
        asking += 1;
    }
    assert_eq!(asking, 9);
}

/// What only iOS has, and what only Android has. A sentence that names one
/// says whose it is, and the text it is in says the other platform's too.
const ONE_PLATFORM: [(&str, &[&str]); 2] = [
    (
        "iOS",
        &[
            "XCUITest",
            "launchd",
            "simctl",
            "Apple Vision",
            "iPhone",
            "forceKeyEvents",
            "Send the keys",
            "send the keys",
            "session smix_launch_app opens",
            "works out the language",
        ],
    ),
    ("Android", &["adb", "ML Kit"]),
];

fn names(said: &str, platform: &str) -> bool {
    said.contains(platform) || (platform == "iOS" && said.contains("iPhone"))
}

fn texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            if let Some(Value::String(said)) = map.get("description") {
                out.push(said.clone());
            }
            map.values().for_each(|v| texts(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| texts(v, out)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

#[test]
fn a_description_that_names_one_platform_s_way_names_the_other_s() {
    let listed = Server::initialized().listed();
    assert_eq!(listed.len(), 25);
    let (mut naming, mut one_sided) = (0, Vec::new());
    for tool in &listed {
        let name = tool["name"].as_str().expect("a name");
        let mut said = Vec::new();
        texts(tool, &mut said);
        for said in said {
            let text = said.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut one = false;
            for sentence in text.split_inclusive(". ") {
                for (platform, words) in ONE_PLATFORM {
                    let Some(word) = words.iter().find(|w| sentence.contains(**w)) else {
                        continue;
                    };
                    one = true;
                    if !names(sentence, platform) {
                        one_sided.push(format!("{name}, {word}: {sentence}"));
                    }
                }
            }
            if one {
                naming += 1;
                if !(names(&text, "iOS") && names(&text, "Android")) {
                    one_sided.push(format!("{name}, one platform only: {text}"));
                }
            }
        }
    }
    let launch = listed.iter().find(|t| t["name"] == "smix_launch_app");
    let launch = launch.expect("listed")["description"].as_str();
    assert!(
        launch.is_some_and(|said| said.contains("(running, front, readThrough, over)")),
        "what the launch's answer may carry"
    );
    assert!(one_sided.is_empty(), "{one_sided:#?}");
    assert_eq!(naming, 10, "descriptions that name a platform's way");
}
