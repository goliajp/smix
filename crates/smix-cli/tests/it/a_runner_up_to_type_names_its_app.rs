//! On iOS `smix runner up` ends at once when no `--app` is given, so a
//! message or a guide that gives the command without one gives a command
//! that fails. Every such command in the sources and the guides names the
//! app, or is for Android, where the app is optional.

use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(under: &Path, ending: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(under).expect("a directory of the repository") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files(&path, ending, out);
        } else if path.to_string_lossy().ends_with(ending) {
            out.push(path);
        }
    }
}

/// What `source` ships, without its comments and with the continued lines
/// of a string literal joined.
fn literals_joined(source: &str) -> String {
    let shipped = source.split("\n#[cfg(test)]\nmod ").next();
    let code: Vec<&str> = shipped
        .unwrap_or_default()
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .collect();
    code.join("\n").replace("\\\n", "")
}

/// Prose with its wrapped lines joined, and each line of a fence apart.
fn prose_joined(page: &str) -> String {
    let mut out = String::new();
    let mut fenced = false;
    for line in page.lines().map(str::trim) {
        let fence = line.starts_with("```");
        fenced ^= fence;
        let apart = fence || fenced || line.is_empty() || line.starts_with('|');
        out.push(if apart { '\n' } else { ' ' });
        out.push_str(line);
        if apart {
            out.push('\n');
        }
    }
    out
}

/// Each `smix runner up` in `text` up to the end of the command, with the
/// words that introduce it.
fn commands(text: &str) -> Vec<(&str, &str)> {
    const COMMAND: &str = "smix runner up";
    text.match_indices(COMMAND)
        .map(|(at, _)| {
            let rest = &text[at..];
            let ends = ["`", "\n", "\\n", "\"", " # ", " (", ")"];
            let end = ends.iter().filter_map(|e| rest.find(e)).min();
            let before = text[..at].trim_end_matches('`');
            (before, &rest[..end.unwrap_or(rest.len())])
        })
        .collect()
}

/// Whether the command is one to type on an iOS device and names no app.
/// A command with no argument is a name, except after `with`, where it is
/// the whole of what to type; `…` stands for the rest of a command the
/// reader has just typed.
fn lacks_its_app((before, command): (&str, &str)) -> bool {
    let typed = ["--device", "--force", "--team"]
        .iter()
        .any(|flag| command.contains(flag))
        || (command == "smix runner up" && before.trim_end().ends_with("with"));
    typed
        && !["--app", "--platform android", "…"]
            .iter()
            .any(|said| command.contains(said))
}

#[test]
fn every_runner_up_to_type_on_ios_names_its_app() {
    let root = repository();
    let mut sources = Vec::new();
    for krate in std::fs::read_dir(root.join("crates")).expect("crates") {
        let src = krate.expect("a crate").path().join("src");
        if src.is_dir() {
            files(&src, ".rs", &mut sources);
        }
    }
    sources.retain(|path| !path.ends_with("tests.rs"));
    let mut pages = vec![
        root.join("README.md"),
        root.join("crates/smix-mcp/README.md"),
    ];
    for dir in ["docs", "plugin/skills", "swift-bridge", "web/src/snippets"] {
        files(&root.join(dir), ".md", &mut pages);
        files(&root.join(dir), ".mdx", &mut pages);
    }
    let read = |path: &PathBuf| std::fs::read_to_string(path).expect("a text file");
    let mut lacking = Vec::new();
    let mut seen = [0usize; 2];
    for (kind, paths) in [&sources, &pages].into_iter().enumerate() {
        for path in paths {
            let text = match kind {
                0 => literals_joined(&read(path)),
                _ => prose_joined(&read(path)),
            };
            for found in commands(&text) {
                seen[kind] += 1;
                if lacks_its_app(found) {
                    lacking.push(format!("{}: {}", path.display(), found.1));
                }
            }
        }
    }
    assert!(
        seen[0] >= 30 && seen[1] >= 40,
        "the walk lost commands: {seen:?}"
    );
    assert!(lacking.is_empty(), "no app:\n{}", lacking.join("\n"));
}

#[test]
fn a_command_without_its_app_is_told_from_a_name_and_from_android_s() {
    let lacking = |text: &str| {
        commands(text)
            .into_iter()
            .filter(|c| lacks_its_app(*c))
            .count()
    };
    let source = "\"start it with `smix runner up`\"\n\
                  \"then `smix runner up --device \\\n   {udid}`, and --app elsewhere\"\n\
                  // smix runner up --device a\n";
    assert_eq!(lacking(&literals_joined(source)), 2);
    let page = "Run `smix runner\nup --device <udid>` first.\n\n```bash\n\
                smix runner up --device a\nsmix tap id:x --app b\n```\n";
    assert_eq!(lacking(&prose_joined(page)), 2);
    for fine in [
        "then retry `smix runner up`",
        "`smix runner up --device a --app <bundle-id>`",
        "`smix runner up --device a --platform android --force`",
        "`smix runner up … --force`",
    ] {
        assert_eq!(lacking(fine), 0, "{fine}");
    }
}
