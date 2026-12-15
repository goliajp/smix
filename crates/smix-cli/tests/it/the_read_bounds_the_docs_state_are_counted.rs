//! The read bounds the CHANGELOG and the CLI guide state for an emulator's
//! console, a device's shell and adb's own list are the ones in the code:
//! each line states exactly the durations its constants give, so one
//! changed or added duration on a line shows.

use smix_adb::AVD_NAME_BOUND;
use smix_adb::bounded::SERVER_BOUND;
use smix_adb::listing::SHELL_READ_BOUND;
use std::time::Duration;

/// The one line of `file` (from the repository root) that contains `mark`.
fn line_of(file: &str, mark: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    let all = std::fs::read_to_string(&path).expect("the file is in the checkout");
    let lines: Vec<&str> = all.lines().filter(|l| l.contains(mark)).collect();
    assert_eq!(lines.len(), 1, "{file}: lines with {mark:?}: {lines:?}");
    lines[0].to_string()
}

/// Each `<number> s` of `line` with the word before it, in order.
fn durations_said(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let unit = |w: &str| w.trim_end_matches([',', ':', ';', '.', ')']) == "s";
    (1..words.len().saturating_sub(1))
        .filter(|&i| words[i].bytes().all(|b| b.is_ascii_digit()) && unit(words[i + 1]))
        .map(|i| format!("{} {} s", words[i - 1], words[i]))
        .collect()
}

// red when one stated bound of a line differs from its constant, or a line
// states one more or one less (e.g. one `5 s` made `6 s`)
#[test]
fn the_bounds_the_docs_state_are_the_ones_in_the_code() {
    let at = |word: &str, d: Duration| format!("{word} {} s", d.as_secs());
    let console = smix_adb::server::TIMEOUT;
    let (name, shell) = (AVD_NAME_BOUND, SHELL_READ_BOUND);
    let guide_line = "with \"avdUnread\" saying why";
    let guide = vec![
        at("for", console),
        at("for", name),
        at("about", console + name),
        at("within", shell),
        at("in", SERVER_BOUND),
    ];
    let lines = [
        (
            "CHANGELOG.md",
            "An emulator whose console does not answer no longer holds",
            vec![
                at("after", name),
                at("given", console),
                at("about", console + name),
            ],
        ),
        (
            "CHANGELOG.md",
            "A device whose shell does not answer no longer holds",
            vec![at("after", shell)],
        ),
        (
            "CHANGELOG.md",
            "An `adb devices` that runs out of time or ends in failure is no longer",
            vec![at("in", SERVER_BOUND)],
        ),
        ("docs/ai-guide/05-cli.md", guide_line, guide.clone()),
        ("llms-full.txt", guide_line, guide),
    ];
    for (file, mark, stated) in lines {
        let line = line_of(file, mark);
        assert_eq!(durations_said(&line), stated, "{file}: {line}");
    }
}
