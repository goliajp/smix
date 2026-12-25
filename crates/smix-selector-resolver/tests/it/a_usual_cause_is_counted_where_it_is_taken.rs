//! Every place production code takes a failure's cause from its code.
//!
//! `FailureCode::usual_cause` is where a code falls when nothing else is
//! known. A site that takes it has not been judged on its own: nobody has
//! asked, for that failure, whether it is the app's, the flow's or the
//! machine's. So the sites are counted file by file, exactly. One more
//! means a new failure fell back on its code and a person reads it before
//! the number moves; one fewer means a site was judged, and the number
//! moves with it.
//!
//! Run with `--nocapture` for the list: file, line, function, and the code
//! whose usual cause is taken.

use crate::workspace_sources::{Source, enclosing_fn, mentions, production};

/// Calls of `usual_cause()` in each file's production code.
const TAKEN: [(&str, usize); 55] = [
    ("smix-adapter-maestro/src/drag.rs", 1),
    ("smix-adapter-maestro/src/hover.rs", 1),
    ("smix-adapter-maestro/src/mouse.rs", 1),
    ("smix-adapter-maestro/src/placed.rs", 1),
    ("smix-adapter-maestro/src/runtime/bounds.rs", 1),
    ("smix-adapter-maestro/src/runtime/never_visible.rs", 1),
    ("smix-adapter-maestro/src/runtime/not_visible.rs", 1),
    ("smix-adapter-maestro/src/runtime/stays.rs", 2),
    ("smix-adapter-maestro/src/runtime/steps/app.rs", 1),
    ("smix-adapter-maestro/src/runtime/steps/assert.rs", 5),
    ("smix-adapter-maestro/src/runtime/steps/press_by_mode.rs", 1),
    ("smix-adapter-maestro/src/runtime/steps/signals.rs", 3),
    ("smix-adapter-maestro/src/runtime/steps/tap.rs", 2),
    ("smix-adapter-maestro/src/runtime/typed_into_mask.rs", 1),
    ("smix-adapter-maestro/src/runtime/video.rs", 1),
    ("smix-adapter-maestro/src/until_effect.rs", 2),
    ("smix-cli/src/act/read_back.rs", 1),
    ("smix-cli/src/front.rs", 1),
    ("smix-driver/src/absence.rs", 2),
    ("smix-driver/src/act_outcome.rs", 1),
    ("smix-driver/src/aim.rs", 2),
    ("smix-driver/src/android_input.rs", 2),
    ("smix-driver/src/anchored.rs", 1),
    ("smix-driver/src/android/control.rs", 1),
    ("smix-driver/src/android/wait.rs", 1),
    ("smix-driver/src/by_id_refused.rs", 4),
    ("smix-driver/src/app_away.rs", 1),
    ("smix-driver/src/cleared_first.rs", 1),
    ("smix-driver/src/focus_not_taken.rs", 3),
    ("smix-driver/src/ios_driver/input.rs", 1),
    ("smix-driver/src/ios_driver/touch.rs", 3),
    ("smix-driver/src/ios_driver/wait.rs", 1),
    ("smix-driver/src/ios_space.rs", 2),
    ("smix-driver/src/landing.rs", 1),
    ("smix-driver/src/typed_failure.rs", 2),
    ("smix-driver/src/locate.rs", 1),
    ("smix-driver/src/locate/tree.rs", 1),
    ("smix-driver/src/ocr.rs", 1),
    ("smix-driver/src/scroll_until.rs", 1),
    ("smix-driver/src/scroll_until/failure.rs", 1),
    ("smix-driver/src/settle.rs", 1),
    ("smix-driver/src/still.rs", 5),
    ("smix-driver/src/touch_aimed.rs", 1),
    ("smix-driver/src/transport_cause.rs", 5),
    ("smix-driver/src/transport_failure.rs", 1),
    ("smix-mcp/src/read_back.rs", 1),
    ("smix-sdk/src/app/device.rs", 2),
    ("smix-sdk/src/app/gesture.rs", 1),
    ("smix-sdk/src/app/lifecycle_read/android.rs", 3),
    ("smix-sdk/src/app/lifecycle_read/ios.rs", 3),
    ("smix-sdk/src/app/touch.rs", 1),
    ("smix-sdk/src/app/touch/ocr.rs", 1),
    ("smix-sdk/src/app/wait.rs", 4),
    ("smix-sdk/src/failure_of_device.rs", 5),
    ("smix-sdk/src/png_gray.rs", 2),
    ("smix-sdk/src/screenshot_assert.rs", 1),
];

/// The expression `.usual_cause()` is called on, read backwards from the dot.
fn receiver(code: &str, dot: usize) -> &str {
    let bytes = code.as_bytes();
    let mut i = dot;
    while i > 0 {
        let b = bytes[i - 1];
        if b == b')' {
            let mut depth = 0usize;
            loop {
                i -= 1;
                match bytes[i] {
                    b')' => depth += 1,
                    b'(' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
            }
        } else if b.is_ascii_alphanumeric() || b == b'_' || b == b':' || b == b'.' {
            i -= 1;
        } else {
            break;
        }
    }
    &code[i..dot]
}

/// One site as a line: `path:line: function — code`.
fn site(file: &Source, at: usize) -> String {
    let asked = receiver(&file.code, at - 1);
    let code = match asked.rsplit_once("FailureCode::") {
        Some((_, variant)) => variant.to_string(),
        None => format!("whichever `{asked}` is"),
    };
    format!(
        "{}:{}: {} — {code}",
        file.rel,
        file.line(at),
        enclosing_fn(&file.code, at)
    )
}

fn crate_of(rel: &str) -> &str {
    rel.split('/').next().expect("a crate")
}

#[test]
fn every_site_that_takes_a_codes_usual_cause_is_counted() {
    let sources = production();
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    let mut definitions = 0;
    for file in &sources {
        let mut sites = Vec::new();
        for at in mentions(&file.code, "usual_cause") {
            let after = at + "usual_cause".len();
            if file.code[..at].trim_end().ends_with("fn") {
                definitions += 1;
            } else if file.code[after..].starts_with("()") && file.code[..at].ends_with('.') {
                sites.push(site(file, at));
            } else {
                // passed as a function, or called some other way: counted,
                // and shown without its code
                sites.push(format!(
                    "{}:{}: {} — not a plain call",
                    file.rel,
                    file.line(at),
                    enclosing_fn(&file.code, at)
                ));
            }
        }
        if !sites.is_empty() {
            found.push((file.rel.clone(), sites));
        }
    }
    assert_eq!(definitions, 1, "`usual_cause` is defined once");

    let total: usize = found.iter().map(|(_, sites)| sites.len()).sum();
    let mut last_crate = "";
    for (rel, sites) in &found {
        let name = crate_of(rel);
        if name != last_crate {
            let in_crate: usize = found
                .iter()
                .filter(|(r, _)| crate_of(r) == name)
                .map(|(_, s)| s.len())
                .sum();
            println!("# {name}: {in_crate} of {total}");
            last_crate = name;
        }
        for line in sites {
            println!("{line}");
        }
    }

    let mut moved = Vec::new();
    for (rel, sites) in &found {
        let pinned = TAKEN.iter().find(|(f, _)| f == rel).map_or(0, |(_, n)| *n);
        if pinned != sites.len() {
            moved.push(format!(
                "{rel}: {} counted, {pinned} written here:\n  {}",
                sites.len(),
                sites.join("\n  ")
            ));
        }
    }
    for (rel, pinned) in TAKEN {
        if !found.iter().any(|(f, _)| f == rel) {
            moved.push(format!("{rel}: 0 counted, {pinned} written here"));
        }
    }
    assert!(
        moved.is_empty(),
        "the sites that take a code's usual cause are not the ones counted here. A new one \
         has not been judged on its own: state its cause, or count it once somebody has \
         read it. A site that is gone was judged: lower its file's number.\n{}",
        moved.join("\n")
    );
    assert_eq!(total, TAKEN.iter().map(|(_, n)| n).sum::<usize>());
}
