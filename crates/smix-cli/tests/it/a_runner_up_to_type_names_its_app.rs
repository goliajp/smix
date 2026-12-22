//! On iOS `smix runner up` ends at once when no `--app` is given, so a
//! message or a guide that gives the command without one gives a command
//! that fails. Every such command in the sources and the guides names the
//! app, or is for Android, where the app is optional.

use std::path::{Path, PathBuf};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const BUILT: [&str; 4] = ["node_modules", "build", "dist", "target"];

fn entry_name(path: &Path) -> String {
    let name = path.file_name().expect("an entry has a name");
    name.to_string_lossy().into_owned()
}

fn files(under: &Path, ending: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(under).expect("a directory of the repository") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            // what a build or an install leaves in a checkout
            let name = entry_name(&path);
            if !name.starts_with('.') && !BUILT.contains(&name.as_str()) {
                files(&path, ending, out);
            }
        } else if path.to_string_lossy().ends_with(ending) {
            out.push(path);
        }
    }
}

/// `source` without its inline test modules; what stands below one ships.
fn without_test_modules(source: &str) -> String {
    const OPENS: &str = "\n#[cfg(test)]\nmod ";
    let mut out = String::new();
    let mut rest = source;
    while let Some(at) = rest.find(OPENS) {
        out.push_str(&rest[..at]);
        let module = &rest[at + OPENS.len()..];
        let declared = module.lines().next().is_some_and(|l| l.ends_with(';'));
        let end = if declared { "\n" } else { "\n}\n" };
        rest = module.split_once(end).map_or("", |(_, after)| after);
        out.push('\n');
    }
    out + rest
}

/// What `source` ships, without its comments and with the continued lines
/// of a string literal joined.
fn literals_joined(source: &str, comments: &[&str]) -> String {
    let shipped = without_test_modules(source);
    let code: Vec<&str> = shipped
        .lines()
        .map(str::trim_start)
        .filter(|line| !comments.iter().any(|c| line.starts_with(c)))
        .collect();
    code.join("\n").replace("\\\n", "")
}

/// The text of `path` as the commands in it are read: prose for a page and
/// a component's markup, code for the rest.
fn read(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("a text file");
    match path.extension().and_then(|e| e.to_str()) {
        Some("md" | "mdx" | "tsx") => prose_joined(&text),
        // a quoted argument does not end the command
        Some("sh") => literals_joined(&text, &["#"]).replace('"', ""),
        _ => literals_joined(&text, &["//", "/*", "*"]),
    }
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
            let ends = ["`", "\n", "\\n", "\"", "'", "</", " # ", " (", ")"];
            let end = ends.iter().filter_map(|e| rest.find(e)).min();
            let before = text[..at].trim_end_matches('`');
            (before, &rest[..end.unwrap_or(rest.len())])
        })
        .collect()
}

/// Whether the command is one to type on an iOS device and names no app.
/// A command with no argument is a name, except after a word that says to
/// type it, where it is the whole of what to type; `…` stands for the rest of a command the
/// reader has just typed, and `[OPTIONS]` for all it takes, in a synopsis.
fn lacks_its_app((before, command): (&str, &str)) -> bool {
    let typed = ["--device", "--force", "--team"]
        .iter()
        .any(|flag| command.contains(flag))
        || (command == "smix runner up"
            && ["with", "re-run", "Fix:", "**Fix**:"]
                .iter()
                .any(|says| before.trim_end().ends_with(says)));
    typed
        && !["--app", "--platform android", "…", "[OPTIONS]"]
            .iter()
            .any(|said| command.contains(said))
}

/// The files that can give the command, by where they are.
fn places() -> Vec<(&'static str, Vec<PathBuf>, usize)> {
    let root = repository();
    let mut sources = Vec::new();
    let mut pages = vec![root.join("README.md")];
    for krate in std::fs::read_dir(root.join("crates")).expect("crates") {
        let krate = krate.expect("a crate").path();
        if krate.join("src").is_dir() {
            files(&krate.join("src"), ".rs", &mut sources);
        }
        pages.extend(Some(krate.join("README.md")).filter(|page| page.is_file()));
    }
    sources.retain(|path| !path.ends_with("tests.rs"));
    let in_dirs = |dirs: &[&str], endings: &[&str]| {
        let mut found = Vec::new();
        for (dir, ending) in dirs
            .iter()
            .flat_map(|d| endings.iter().map(move |e| (d, e)))
        {
            files(&root.join(dir), ending, &mut found);
        }
        found
    };
    pages.extend(in_dirs(
        &["docs", "plugin/skills", "swift-bridge", "web/src/snippets"],
        &[".md", ".mdx"],
    ));
    let android = in_dirs(&["android-runner"], &[".kt", ".sh", ".md"]);
    let npm = in_dirs(&["npm"], &[".ts", ".tsx", ".mjs", ".md"]);
    let plugin = in_dirs(&["plugin/scripts"], &[".sh"]);
    let web = in_dirs(&["web/src", "dashboard/src"], &[".ts", ".tsx"]);
    // with the fewest commands each gives; the last two give none today
    vec![
        ("crates", sources, 25),
        ("pages", pages, 40),
        ("android-runner", android, 1),
        ("plugin/scripts", plugin, 1),
        ("npm", npm, 0),
        ("web", web, 0),
    ]
}

#[test]
fn every_runner_up_to_type_on_ios_names_its_app() {
    let mut lacking = Vec::new();
    for (place, paths, fewest) in places() {
        assert!(!paths.is_empty(), "no file was read in {place}");
        let mut seen = 0;
        for path in paths {
            let text = read(&path);
            for found in commands(&text) {
                seen += 1;
                if lacks_its_app(found) {
                    lacking.push(format!("{}: {}", path.display(), found.1));
                }
            }
        }
        assert!(seen >= fewest, "{place}: the walk lost commands: {seen}");
    }
    assert!(lacking.is_empty(), "no app:\n{}", lacking.join("\n"));
}

/// A hint and the pages that repeat it say when `--platform android` is
/// needed in the same words.
#[test]
fn the_pages_give_the_commands_as_the_hints_do() {
    use smix_driver::bring_up::{REPLACE_RUNNER, RUNNER_UP};
    let root = repository();
    let words = |path: &str| {
        let page = std::fs::read_to_string(root.join(path)).expect("a page");
        page.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let errors = words("docs/ai-guide/07-errors.md");
    // each of the replacements holds the command too
    assert_eq!(errors.matches(REPLACE_RUNNER).count(), 2);
    assert_eq!(errors.matches(RUNNER_UP).count(), 4);
    assert!(words("docs/migrating-to-27.md").contains(REPLACE_RUNNER));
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
    assert_eq!(lacking(&literals_joined(source, &["//"])), 2);
    let page = "Run `smix runner\nup --device <udid>` first.\n\n```bash\n\
                smix runner up --device a\nsmix tap id:x --app b\n```\n";
    assert_eq!(lacking(&prose_joined(page)), 2);
    for typed in [
        "re-run `smix runner up`",
        "**Fix**: `smix runner up`. Every",
        "echo 'smix runner up --device a'; echo --app",
        "<code>smix runner up --device a</code> with --app",
    ] {
        assert_eq!(lacking(typed), 1, "{typed}");
    }
    for fine in [
        "then retry `smix runner up`",
        "`smix runner up --device a --app <bundle-id>`",
        "`smix runner up --device a --platform android --force`",
        "`smix runner up … --force`",
    ] {
        assert_eq!(lacking(fine), 0, "{fine}");
    }
}

#[test]
fn only_a_test_module_is_left_out_of_a_source() {
    let source = "a\n#[cfg(test)]\nmod tests {\n    inside\n}\nbelow\n\
                  #[cfg(test)]\nmod apart;\nlast\n";
    let shipped = without_test_modules(source);
    assert!(!shipped.contains("inside"), "{shipped}");
    let kept: Vec<&str> = shipped.split_whitespace().collect();
    assert_eq!(kept, ["a", "below", "last"]);
}
