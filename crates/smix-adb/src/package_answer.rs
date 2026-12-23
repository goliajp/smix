//! What `dumpsys package <pkg>` answered, cut to the part a verdict was
//! read from, so a sentence built on it can be checked by whoever reads
//! it: a dump cut short by a system that is still starting describes the
//! package without its filter table, and only the dump itself tells that
//! from an app that has no launcher.

/// Lines of one part said before the rest is counted instead.
const MOST_LINES: usize = 8;
/// Characters of one line said before the rest is counted instead.
const MOST_CHARS: usize = 160;

const TABLE: &str = "Activity Resolver Table:";

/// `line` quoted, cut after `MOST_CHARS` characters with how many were left out.
fn quoted(line: &str) -> String {
    let count = line.chars().count();
    if count <= MOST_CHARS {
        return format!("{line:?}");
    }
    let kept: String = line.chars().take(MOST_CHARS).collect();
    format!("{kept:?} (cut, {} more characters)", count - MOST_CHARS)
}

/// How many lines there are, and the first `MOST_LINES` of them quoted;
/// `nothing` for none.
fn some(lines: &[&str]) -> String {
    let said: Vec<String> = lines.iter().take(MOST_LINES).map(|l| quoted(l)).collect();
    let said = said.join(" / ");
    match (lines.len(), lines.len().saturating_sub(MOST_LINES)) {
        (0, _) => "nothing".to_string(),
        (1, _) => format!("1 line: {said}"),
        (n, 0) => format!("{n} lines: {said}"),
        (n, more) => format!("{n} lines: {said} and {more} more not shown"),
    }
}

/// The non-empty lines of the `Activity Resolver Table:` section, trimmed;
/// `None` when the dump has no such section.
pub(crate) fn resolver_table(stdout: &str) -> Option<Vec<&str>> {
    let mut lines = stdout.lines().skip_while(|line| line.trim_end() != TABLE);
    lines.next()?;
    Some(
        lines
            .take_while(|line| line.starts_with(' ') || line.trim().is_empty())
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect(),
    )
}

/// What a `dumpsys package` that exited 0 answered: how many lines it
/// wrote, `key` (the line the verdict was read from), its activity
/// resolver table, and what it wrote on stderr.
pub(crate) fn package_answer(stdout: &str, stderr: &str, key: &str) -> String {
    let table = match resolver_table(stdout) {
        Some(lines) => format!("its {TABLE:?} section, {}", some(&lines)),
        None => format!("no {TABLE:?} section"),
    };
    let stderr: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    format!(
        "exit 0 with {} on stdout, among them {}; {table}; on stderr {}",
        match stdout.lines().count() {
            1 => "1 line".to_string(),
            n => format!("{n} lines"),
        },
        quoted(key.trim()),
        some(&stderr)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dump_is_said_with_its_entry_its_table_and_its_stderr() {
        let stdout = "Activity Resolver Table:\n  Non-Data Actions:\n      android.intent.action.VIEW:\n\
                      \nPackages:\n  Package [x] (1):\n";
        assert_eq!(
            package_answer(
                stdout,
                "Error dumping service info: DEAD_OBJECT\n",
                "  Package [x] (1):"
            ),
            "exit 0 with 6 lines on stdout, among them \"Package [x] (1):\"; its \
             \"Activity Resolver Table:\" section, 2 lines: \"Non-Data Actions:\" / \
             \"android.intent.action.VIEW:\"; on stderr 1 line: \"Error dumping service info: DEAD_OBJECT\""
        );
        assert_eq!(
            package_answer("Packages:\n  Package [x] (1):\n", "", "Package [x] (1):"),
            "exit 0 with 2 lines on stdout, among them \"Package [x] (1):\"; no \
             \"Activity Resolver Table:\" section; on stderr nothing"
        );
    }

    #[test]
    fn a_long_part_is_cut_with_what_was_left_out_counted() {
        let rows: Vec<String> = (1..=10).map(|n| format!("  row{n}")).collect();
        let stdout = format!("{TABLE}\n{}\n", rows.join("\n"));
        let said = package_answer(&stdout, "", &"k".repeat(MOST_CHARS + 3));
        let kept = "k".repeat(MOST_CHARS);
        assert_eq!(
            said,
            format!(
                "exit 0 with 11 lines on stdout, among them \"{kept}\" (cut, 3 more characters); \
                 its \"Activity Resolver Table:\" section, 10 lines: \"row1\" / \"row2\" / \"row3\" / \
                 \"row4\" / \"row5\" / \"row6\" / \"row7\" / \"row8\" and 2 more not shown; on stderr nothing"
            )
        );
    }
}
