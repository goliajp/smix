//! A refusal that tells an SDK's caller what to write must write a call
//! that SDK compiles: the key it names is one the SDK's own `KeyName`
//! declares, read here from the SDK's source.

use smix_input::KeyName;
use smix_input::tv_swipe::SwipeEntry;

const SWIFT: &str = include_str!("../../../../swift-bridge/Sources/SmixSDK/App.swift");
const KOTLIN: &str =
    include_str!("../../../../android-runner/sdk/src/main/kotlin/dev/smix/sdk/App.kt");
const TYPESCRIPT: &str = include_str!("../../../../npm/smix-rn/src/App.ts");

/// What follows `opens` in `source`, up to `closes`.
fn declared<'a>(source: &'a str, opens: &str, closes: &str) -> &'a str {
    let (_, after) = source
        .split_once(opens)
        .unwrap_or_else(|| panic!("no `{opens}` in the source"));
    after.split_once(closes).expect("the declaration closes").0
}

/// The keys `pressKey` takes in Swift, each as the argument a caller writes.
fn swift_keys(source: &str) -> Vec<String> {
    assert!(source.contains("public func pressKey(_ key: KeyName)"));
    declared(source, "public enum KeyName:", "\n\n")
        .lines()
        .filter_map(|line| line.trim().strip_prefix("case "))
        .flat_map(|cases| cases.split(','))
        .map(|case| format!(".{}", case.trim().trim_matches('`')))
        .collect()
}

fn kotlin_keys(source: &str) -> Vec<String> {
    assert!(source.contains("suspend fun pressKey(key: KeyName)"));
    declared(source, "enum class KeyName {", "}")
        .split(',')
        .map(str::trim)
        .filter(|constant| !constant.is_empty())
        .map(|constant| format!("KeyName.{constant}"))
        .collect()
}

fn typescript_keys(source: &str) -> Vec<String> {
    assert!(source.contains("async pressKey(key: KeyName)"));
    declared(source, "type KeyName =", "\n\n")
        .split('|')
        .map(|literal| literal.trim().to_string())
        .filter(|literal| !literal.is_empty())
        .collect()
}

/// Every key, written by `entry`, is `app.pressKey(<a key the SDK declares>)`.
fn every_call_compiles(entry: SwipeEntry, declares: &[String]) {
    let mut checked = 0;
    for key in KeyName::ALL {
        let call = entry.press_key(key);
        let argument = call
            .strip_prefix("app.pressKey(")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or_else(|| panic!("{entry:?} writes `{call}`, which is no app.pressKey call"));
        assert!(
            declares.iter().any(|declared| declared == argument),
            "{entry:?} is told to write `{call}`, and its KeyName declares only {declares:?}"
        );
        checked += 1;
    }
    assert_eq!(checked, 14);
}

/// Every key the SDK declares is a name `KeyName::from_name` reads, and
/// the SDK declares `extra` more names than there are keys.
fn every_declared_key_is_read(declares: &[String], extra: usize) {
    for written in declares {
        let name = written.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let name = name.strip_prefix("KeyName.").unwrap_or(name);
        assert!(KeyName::from_name(name).is_ok(), "`{written}` is no key");
    }
    assert_eq!(declares.len(), KeyName::ALL.len() + extra);
}

// each SDK also declares `enter`, its own second name for `return`

#[test]
fn swift_compiles_the_key_press_it_is_told_to_write() {
    let declares = swift_keys(SWIFT);
    every_call_compiles(SwipeEntry::Swift, &declares);
    every_declared_key_is_read(&declares, 1);
}

#[test]
fn kotlin_compiles_the_key_press_it_is_told_to_write() {
    let declares = kotlin_keys(KOTLIN);
    every_call_compiles(SwipeEntry::Kotlin, &declares);
    every_declared_key_is_read(&declares, 1);
}

#[test]
fn typescript_compiles_the_key_press_it_is_told_to_write() {
    let declares = typescript_keys(TYPESCRIPT);
    every_call_compiles(SwipeEntry::Node, &declares);
    every_declared_key_is_read(&declares, 1);
}

#[test]
fn the_readers_see_what_a_declaration_holds() {
    let swift = swift_keys(
        "public func pressKey(_ key: KeyName)\npublic enum KeyName: String {\n    case `return`\n    case delete, tab\n\n",
    );
    assert_eq!(swift, [".return", ".delete", ".tab"]);
    let kotlin = kotlin_keys(
        "suspend fun pressKey(key: KeyName)\nenum class KeyName {\n    RETURN, ARROW_UP,\n}",
    );
    assert_eq!(kotlin, ["KeyName.RETURN", "KeyName.ARROW_UP"]);
    let typescript =
        typescript_keys("async pressKey(key: KeyName)\ntype KeyName = 'return' | 'arrowUp'\n\n");
    assert_eq!(typescript, ["'return'", "'arrowUp'"]);
}
