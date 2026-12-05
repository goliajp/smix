//! Every CLI command that accepts an OCR selector dispatches past the tree.
//!
//! `OcrText` never matches in the tree: the resolver returns false for it
//! by design, because OCR is a live look at the screen and not a
//! predicate over a dump. A command that takes one and calls `find` or
//! `tap` with it does not fail — it reports that text plainly on screen
//! is not there. Silence is the failure mode, which is why this is a
//! source-level assertion rather than a behavioural one: there is nothing
//! to observe when it goes wrong.

use std::fs;
use std::path::{Path, PathBuf};

const ACT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/act.rs");

/// `act.rs` and every `.rs` under `src/act/`: a command moved into a
/// submodule is still read.
fn act_tree() -> String {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = vec![PathBuf::from(ACT)];
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/act"),
        &mut files,
    );
    files[1..].sort();
    let text: String = files
        .iter()
        .map(|f| fs::read_to_string(f).expect("a file of the act module"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !files.is_empty() && !text.trim().is_empty(),
        "the act module read as nothing"
    );
    text
}

/// Every command that reaches `parse_selector` either dispatches an OCR
/// needle or refuses one by name. Neither is optional; passing it to the
/// resolver is the third option and the wrong one.
#[test]
fn every_selector_command_answers_for_ocr() {
    let src = act_tree();
    let bodies: Vec<&str> = src.split("pub async fn cmd_").skip(1).collect();
    let takers: Vec<&&str> = bodies
        .iter()
        .filter(|b| b.contains("parse_selector(&selector_str)"))
        .collect();

    // A split that finds nothing agrees with any file at all.
    assert!(
        takers.len() >= 5,
        "only {} command(s) parse a selector — this test is reading air",
        takers.len()
    );

    for body in takers {
        let name = body.split('(').next().unwrap_or("?");
        // Two ways to answer. Either the command splits the needle out
        // itself (`ocr_needle`), or it hands the whole selector to
        // `smix_driver::scroll_until`, whose look is the tree and then
        // every `ocrText` the selector names — an OCR needle reaching
        // THAT is dispatched, not dropped.
        assert!(
            body.contains("ocr_needle") || body.contains("scroll_until("),
            "cmd_{name} takes a selector and never asks whether it is an OCR \
             needle. It will hand one to the resolver, which answers 'not \
             found' for text that is on the screen"
        );
    }
}

/// And the shared reading is shared: the recognition level and the
/// default locale live in one place, so the CLI cannot drift from the SDK
/// by a string literal.
#[test]
fn the_ocr_constants_are_not_copied() {
    let src = fs::read_to_string(ACT).expect("act.rs");
    assert!(
        src.contains("OCR_RECOGNITION_LEVEL"),
        "the CLI names the shared constant"
    );
    assert!(
        !src.contains("\"accurate\""),
        "a second copy of the recognition level is a literal that will differ"
    );
}
