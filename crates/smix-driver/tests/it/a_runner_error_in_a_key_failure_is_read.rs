//! Whoever takes a key failure apart reads the runner error it carries.

use std::fs;
use std::path::Path;

use crate::every_runner_call_is_read_for_an_absent_route::{READS, production, sources};

/// `KeyFailure::Runner` carries a runner error out of the key path, so the
/// scan above counts the key path as handing it back. That is only true
/// while everything that receives a `KeyFailure` reads the error it carried.
/// The driver and the binding both ask the runner who it is, as for any
/// other call. Every mention of the type and every call of the key path is
/// counted, so a receiver of any other shape is seen by a person first.
#[test]
fn every_runner_error_in_a_key_failure_is_read() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    files.sort();
    let (mut arms, mut dropped) = (Vec::new(), Vec::new());
    for file in &files {
        let rel = file.strip_prefix(&src).expect("under src");
        let rel = rel.to_str().expect("utf-8").to_string();
        let text = production(&fs::read_to_string(file).expect("driver source"));
        for (n, line) in text.lines().enumerate() {
            let Some((_, arm)) = line.split_once("KeyFailure::Runner(") else {
                continue;
            };
            let Some((bound, taken)) = arm.split_once("=>") else {
                // not a match arm: where the error is put in
                continue;
            };
            let name = bound.trim().trim_end_matches(')').trim();
            let read = READS.iter().any(|r| taken.contains(&format!("{r}{name})")));
            if !read {
                dropped.push(format!("{rel}:{}: {}", n + 1, line.trim()));
            }
            arms.push(rel.clone());
        }
    }
    assert_eq!(
        dropped,
        Vec::<String>::new(),
        "a runner error taken out of a key failure and not read"
    );
    assert_eq!(
        arms,
        ["binding.rs", "ios_driver/keys.rs"],
        "each place a key failure is taken apart"
    );
    let counted = |what: &str| -> Vec<(String, usize)> {
        files
            .iter()
            .filter_map(|file| {
                let text = production(&fs::read_to_string(file).expect("driver source"));
                let text: String = text.split_whitespace().collect();
                let rel = file.strip_prefix(&src).expect("under src");
                let n = text.matches(what).count();
                (n > 0).then(|| (rel.to_str().expect("utf-8").to_string(), n))
            })
            .collect()
    };
    let at = |pairs: &[(&str, usize)]| -> Vec<(String, usize)> {
        pairs.iter().map(|(f, n)| ((*f).to_string(), *n)).collect()
    };
    // keys.rs, ten: the enum; `impl From<RunnerTransportError>` and the
    // `Runner(e)` it builds; the return type of `host()` and the `NotPressed`
    // it builds, for the three reads of this machine that can fail; the
    // return types of `asks` and `press`; the `NotPressed` of a refused
    // route; the two arms where the driver takes a failure apart
    // binding.rs, three: the import and the two arms
    assert_eq!(
        counted("KeyFailure"),
        at(&[("binding.rs", 3), ("ios_driver/keys.rs", 10)]),
        "every mention of a key failure"
    );
    // `host()` builds a key failure without writing the type's name, so a
    // runner error mapped through it would be dropped unseen by the count
    // above. four: the function, and the three reads of this machine
    assert_eq!(
        counted("host("),
        at(&[("ios_driver/keys.rs", 4)]),
        "every key failure built by `host()`"
    );
    assert_eq!(
        counted("keys.press(&self.runner,"),
        at(&[("binding.rs", 1), ("ios_driver/keys.rs", 1)]),
        "every call of the key path"
    );
}
