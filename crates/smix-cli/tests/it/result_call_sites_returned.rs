//! A result that is the value of a function: which function, and whether
//! command code prints what that function hands back.

use super::{Reach, closing, from, is_ident, reach, skip_space};
use std::path::Path;

/// The function whose body closes at one of `closes`, when it hands back
/// a result.
pub(super) fn function_closing_at(code: &[u8], closes: &[usize]) -> Option<String> {
    let mut at = 0;
    while let Some(found) = find(code, at, b"fn ") {
        at = found + 3;
        if found > 0 && is_ident(code[found - 1]) {
            continue;
        }
        let name_at = skip_space(code, at);
        let name: String = from(code, name_at)
            .iter()
            .take_while(|b| is_ident(**b))
            .map(|b| char::from(*b))
            .collect();
        let Some(open) = body_of(code, name_at + name.len()) else {
            continue;
        };
        if !closes.contains(&closing(code, open, b'{', b'}')) {
            continue;
        }
        let signature = String::from_utf8_lossy(&code[name_at..open]).into_owned();
        let hands_back = signature.split_once("->").is_some_and(|(_, back)| {
            let back = back.trim();
            back == "Outcome" || back.ends_with("::Outcome")
        });
        return hands_back.then_some(name);
    }
    None
}

fn find(code: &[u8], from: usize, what: &[u8]) -> Option<usize> {
    (from..code.len()).find(|i| code[*i..].starts_with(what))
}

/// The `{` that opens the body of the function whose name ends at `i`;
/// none for a declaration without a body.
fn body_of(code: &[u8], mut i: usize) -> Option<usize> {
    loop {
        match code.get(i)? {
            b'(' => i = closing(code, i, b'(', b')'),
            b'{' => return Some(i),
            b';' => return None,
            _ => {}
        }
        i += 1;
    }
}

/// Whether command code prints what `function`, defined in `file`, hands
/// back: a call in the same file, a call elsewhere that names the file's
/// module, or a method call from the file that declares it. A caller that
/// hands the value back in turn is followed, three functions deep.
pub(super) fn printed_by_a_caller(
    command: &[(&Path, Vec<u8>)],
    file: &Path,
    function: &str,
    depth: usize,
) -> bool {
    let module = match file.file_stem().and_then(|s| s.to_str()) {
        Some("mod") | None => file.parent().and_then(|d| d.file_name()?.to_str()),
        Some(stem) => Some(stem),
    };
    let qualified = module.map(|m| format!("{m}::"));
    command.iter().any(|(path, code)| {
        let same = *path == file;
        let declares = file.starts_with(path.with_extension(""));
        let mut at = 0;
        while let Some(found) = find(code, at, function.as_bytes()) {
            at = found + function.len();
            let before = &code[..found];
            let called = code.get(at) == Some(&b'(')
                && !before.last().is_some_and(|b| is_ident(*b))
                && !before.trim_ascii_end().ends_with(b"fn");
            let method = before.last() == Some(&b'.');
            let named = qualified
                .as_ref()
                .is_some_and(|q| before.ends_with(q.as_bytes()));
            let reaches = if method {
                same || declares
            } else {
                named || (same && !before.ends_with(b"::"))
            };
            if !(called && reaches) {
                continue;
            }
            let after = closing(code, at, b'(', b')') + 1;
            let goes_on = match reach(code, after) {
                Reach::Printed => true,
                Reach::Left { closes } if depth < 3 => function_closing_at(code, &closes)
                    .is_some_and(|outer| printed_by_a_caller(command, path, &outer, depth + 1)),
                Reach::Left { .. } | Reach::Ended { .. } | Reach::Lost => false,
            };
            if goes_on {
                return true;
            }
        }
        false
    })
}
