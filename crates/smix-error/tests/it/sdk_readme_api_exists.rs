//! Every symbol the Swift and Kotlin READMEs name must exist in that
//! SDK's source.
//!
//! Both pages documented a pre-2.0 architecture the SDKs no longer
//! have — `MockSimRuntime`, `MockSelectorResolver`, `SmixSimRuntime`, a
//! `runtime:` argument to `launchApp`, and methods (`launchFresh`,
//! `screenshot`, `openUrl`) that were never written. The quick start,
//! the first code a reader copies, could not compile in either
//! language. Nothing connected the prose to the sources, so the two
//! READMEs agreed with each other and with a version of the SDK that
//! never shipped.
//!
//! This lives in smix-error next to `sdk_failure_code_parity` because
//! it is the same job: the SDKs' user-visible contract, checked against
//! what the code actually declares.

use std::collections::BTreeSet;

const SWIFT_README: &str = include_str!("../../../../swift-bridge/README.md");
const KOTLIN_README: &str = include_str!("../../../../android-runner/sdk/README.md");

/// The sessions guide names SDK API in both languages, and carried the
/// same fiction the READMEs did: `HttpSmixSimRuntime` in four places, a
/// `Session.open(runtime, activate:)` neither language offers, and
/// `stateStream` / `stateFlow` for a state machine that exists only in
/// Rust. Checked against both source sets, since it speaks for both.
const SESSIONS_GUIDE: &str = include_str!("../../../../docs/ai-guide/09-sessions.md");

const SWIFT_SOURCES: &[(&str, &str)] = &[
    (
        "App.swift",
        include_str!("../../../../swift-bridge/Sources/SmixSDK/App.swift"),
    ),
    (
        "Smix.swift",
        include_str!("../../../../swift-bridge/Sources/SmixSDK/Smix.swift"),
    ),
    (
        "Locator.swift",
        include_str!("../../../../swift-bridge/Sources/SmixSDK/Locator.swift"),
    ),
    (
        "Selector.swift",
        include_str!("../../../../swift-bridge/Sources/SmixSDK/Selector.swift"),
    ),
    (
        "ExpectationFailure.swift",
        include_str!("../../../../swift-bridge/Sources/SmixSDK/ExpectationFailure.swift"),
    ),
    // The UniFFI-generated transport the SDK is built on. `SmixDriver`
    // lives here, not in the hand-written facade — a README naming it
    // is naming something real.
    (
        "smix.swift",
        include_str!("../../../../swift-bridge/Sources/SmixCoreFFIBindings/Generated/smix.swift"),
    ),
];

const KOTLIN_SOURCES: &[(&str, &str)] = &[
    (
        "App.kt",
        include_str!("../../../../android-runner/sdk/src/main/kotlin/dev/smix/sdk/App.kt"),
    ),
    (
        "Smix.kt",
        include_str!("../../../../android-runner/sdk/src/main/kotlin/dev/smix/sdk/Smix.kt"),
    ),
    (
        "Locator.kt",
        include_str!("../../../../android-runner/sdk/src/main/kotlin/dev/smix/sdk/Locator.kt"),
    ),
    (
        "Selector.kt",
        include_str!("../../../../android-runner/sdk/src/main/kotlin/dev/smix/sdk/Selector.kt"),
    ),
    (
        "ExpectationFailure.kt",
        include_str!(
            "../../../../android-runner/sdk/src/main/kotlin/dev/smix/sdk/ExpectationFailure.kt"
        ),
    ),
    (
        "smix.kt",
        include_str!("../../../../android-runner/sdk/src/main/kotlin/uniffi/smix/smix.kt"),
    ),
];

/// The receivers whose calls a README is held to.
const RECEIVERS: [&str; 4] = ["app", "loc", "session", "welcome"];

/// Method names a README calls on `app.` / `loc.` / a bare receiver.
fn methods_called(readme: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in readme.lines() {
        for receiver in RECEIVERS.map(|r| format!("{r}.")) {
            let mut rest = line;
            while let Some(at) = rest.find(&receiver) {
                rest = &rest[at + receiver.len()..];
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                // Only method calls — a bare property read is not a
                // claim this test can check against a `func` line.
                let is_call = rest[name.len()..].starts_with('(');
                if !name.is_empty() && is_call {
                    out.insert(name);
                }
            }
        }
    }
    out
}

/// The same question asked a second way: the text cut into identifier
/// tokens, a call being `<receiver> . <name> (` with nothing between.
/// It shares nothing with [`methods_called`] but [`RECEIVERS`], so a
/// change that makes one of them stop reading shows up as a difference.
fn calls_by_token(readme: &str) -> BTreeSet<String> {
    // byte ranges of the identifier tokens, in order
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (i, c) in readme.char_indices().chain([(readme.len(), ' ')]) {
        let word = c.is_ascii_alphanumeric() || c == '_';
        match (word, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                tokens.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    tokens
        .windows(2)
        .filter(|w| {
            let ((r0, r1), (n0, n1)) = (w[0], w[1]);
            RECEIVERS.contains(&&readme[r0..r1])
                && n0 == r1 + 1
                && readme[r1..n0] == *"."
                && readme[n1..].starts_with('(')
        })
        .map(|w| readme[w[1].0..w[1].1].to_string())
        .collect()
}

/// Why the two readers cannot be trusted, if they cannot: they found
/// different calls, or both found none.
fn disagreement(first: &BTreeSet<String>, second: &BTreeSet<String>) -> Option<String> {
    if first.is_empty() && second.is_empty() {
        return Some("neither reader found a method call — this check is reading air".into());
    }
    let only_first: Vec<_> = first.difference(second).collect();
    let only_second: Vec<_> = second.difference(first).collect();
    (!only_first.is_empty() || !only_second.is_empty()).then(|| {
        format!(
            "the two readers of method calls disagree: only the line reader found \
             {only_first:?}, only the token reader found {only_second:?}"
        )
    })
}

/// Type names a README presents as SDK types: capitalised identifiers
/// used as a constructor or a declared type.
fn types_named(readme: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in readme.lines() {
        // `import SmixSDK` / `package: "smix"` name a MODULE, which no
        // source declares as a type. Checking them turned this into a
        // false alarm about the module the SDK ships as.
        if line.trim_start().starts_with("import") || line.contains("package:") {
            continue;
        }
        for token in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let starts_upper = token.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            // `Smix*`-prefixed and `Mock*` types are the ones the rotted
            // pages invented; generic words like `Duration` belong to
            // the language, not this SDK.
            if starts_upper && (token.starts_with("Mock") || token.starts_with("Smix")) {
                out.insert(token.to_string());
            }
        }
    }
    out
}

/// Module names are not types. They are derivable rather than listed:
/// Package.swift's products and targets ARE the Swift module names, so
/// `import SmixSDK` and `.product(name: "SmixSDK")` name a module the
/// compiler knows and no source declares.
fn swift_module_names() -> BTreeSet<String> {
    const PACKAGE_SWIFT: &str = include_str!("../../../../Package.swift");
    let mut out = BTreeSet::new();
    for marker in [
        ".library(name: \"",
        ".target(name: \"",
        ".testTarget(name: \"",
    ] {
        let mut rest = PACKAGE_SWIFT;
        while let Some(at) = rest.find(marker) {
            rest = &rest[at + marker.len()..];
            let name: String = rest.chars().take_while(|c| *c != '"').collect();
            if !name.is_empty() {
                out.insert(name);
            }
        }
    }
    out
}

fn declared_anywhere(sources: &[(&str, &str)], symbol: &str) -> bool {
    // Kotlin synthesizes a `<Name>Kt` JVM class for each file's
    // top-level declarations, so `SmixKt` is a real class produced by
    // smix.kt even though no line declares it. The README names it
    // where it explains JNA class loading, correctly.
    if let Some(stem) = symbol.strip_suffix("Kt") {
        let file = format!("{}.kt", stem.to_lowercase());
        if sources
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(&file))
        {
            return true;
        }
    }
    sources.iter().any(|(_, src)| {
        src.contains(&format!("func {symbol}"))
            || src.contains(&format!("fun {symbol}"))
            // Rust. Absent until the sessions guide — whose Rust
            // examples are most of its code — was brought in, and its
            // absence read as "the guide names API no SDK has".
            || src.contains(&format!("fn {symbol}"))
            || src.contains(&format!("class {symbol}"))
            || src.contains(&format!("struct {symbol}"))
            || src.contains(&format!("enum {symbol}"))
            || src.contains(&format!("interface {symbol}"))
            || src.contains(&format!("protocol {symbol}"))
            || src.contains(&format!("object {symbol}"))
            || src.contains(&format!("typealias {symbol}"))
    })
}

fn check(lang: &str, readme: &str, sources: &[(&str, &str)]) -> Vec<String> {
    let modules = swift_module_names();
    let mut missing = Vec::new();
    let methods = methods_called(readme);
    if let Some(why) = disagreement(&methods, &calls_by_token(readme)) {
        panic!("{lang}: {why}");
    }
    for m in methods {
        if !declared_anywhere(sources, &m) {
            missing.push(format!("{lang}: `{m}(…)` is called but never declared"));
        }
    }
    for t in types_named(readme) {
        if modules.contains(&t) {
            continue;
        }
        if !declared_anywhere(sources, &t) {
            missing.push(format!("{lang}: type `{t}` does not exist"));
        }
    }
    missing
}

#[test]
fn the_sessions_guide_only_names_api_that_exists() {
    // A symbol the guide names must exist in the SDK it is talking
    // about; checked against each in turn, and reported only when it is
    // in neither, so a Swift-only symbol is not flagged as missing from
    // Kotlin.
    // The guide speaks for all four SDKs in one page, so a symbol is
    // fine if ANY of them declares it: `open_session` is Rust's,
    // `on('state', …)` is TypeScript's. Reporting per-language here
    // would flag every example for the three languages it is not about.
    // The Rust and TypeScript SDKs read whole: a method moved to another
    // file of the same SDK is still declared.
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut read = crate::source_tree::files(&crates.join("smix-sdk/src"), "rs");
    // the TypeScript tests declare mocks, which are not SDK
    read.extend(
        crate::source_tree::files(&crates.join("../npm/smix-rn/src"), "ts")
            .into_iter()
            .filter(|(p, _)| !p.components().any(|c| c.as_os_str() == "__tests__")),
    );
    let named: Vec<(String, &str)> = read
        .iter()
        .map(|(p, t)| {
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                t.as_str(),
            )
        })
        .collect();
    let everywhere: Vec<(&str, &str)> = SWIFT_SOURCES
        .iter()
        .chain(KOTLIN_SOURCES)
        .copied()
        .chain(named.iter().map(|(n, t)| (n.as_str(), *t)))
        .collect();
    let missing = check("sdks", SESSIONS_GUIDE, &everywhere);
    assert!(
        missing.is_empty(),
        "the sessions guide names API no SDK has:\n  {}",
        missing.join("\n  ")
    );
}

#[test]
fn the_swift_readme_only_names_api_the_swift_sdk_has() {
    let missing = check("swift", SWIFT_README, SWIFT_SOURCES);
    assert!(
        missing.is_empty(),
        "the Swift README documents API that is not there:\n  {}",
        missing.join("\n  ")
    );
}

#[test]
fn the_kotlin_readme_only_names_api_the_kotlin_sdk_has() {
    let missing = check("kotlin", KOTLIN_README, KOTLIN_SOURCES);
    assert!(
        missing.is_empty(),
        "the Kotlin README documents API that is not there:\n  {}",
        missing.join("\n  ")
    );
}

#[test]
fn the_two_readers_of_calls_agree_on_a_sample() {
    let sample = "```swift\nlet app = try await smix.launchApp(\"x\")\n\
                  try await app.tap(.id(\"a\")).wait()\nsession.close()\n```\n";
    let first = methods_called(sample);
    assert_eq!(
        first,
        BTreeSet::from(["tap".to_string(), "close".to_string()])
    );
    assert_eq!(disagreement(&first, &calls_by_token(sample)), None);
    let mut short = calls_by_token(sample);
    short.remove("close");
    let why = disagreement(&first, &short).expect("a missing call is a disagreement");
    assert!(why.contains("\"close\""), "{why}");
    let air = disagreement(&BTreeSet::new(), &BTreeSet::new()).expect("empty is not agreement");
    assert!(air.contains("reading air"), "{air}");
}
