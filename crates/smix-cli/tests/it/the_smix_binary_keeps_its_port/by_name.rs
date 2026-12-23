//! The removals that name the variable by a binding, and what each such
//! binding holds.

use super::VARIABLE;

/// A removal whose variable is named by a binding no constant of its file
/// gives, with how many such removals the file has and why none of them
/// is of the port.
pub(super) struct ByName {
    pub(super) file: &'static str,
    pub(super) argument: &'static str,
    pub(super) count: usize,
    pub(super) why: &'static str,
}

const COPIES: &str = "the loop copies the environment of a command `smix()` started, its \
                      removals with it, onto the shell that starts the binary; a removal of \
                      the port is one at the copied command's own chain";

pub(super) const BY_NAME: &[ByName] = &[
    ByName {
        file: "smix-cli/tests/it/a_device_command_failure_says_whose_it_is_registry.rs",
        argument: "key",
        count: 1,
        why: COPIES,
    },
    ByName {
        file: "smix-cli/tests/it/a_log_piped_into_a_run_is_read.rs",
        argument: "k",
        count: 1,
        why: COPIES,
    },
    ByName {
        file: "smix-cli/tests/it/a_destructive_opt_in_is_taken_back.rs",
        argument: "name",
        count: 1,
        why: COPIES,
    },
    ByName {
        file: "smix-cli/tests/it/no_test_reaches_the_machine_s_xcrun.rs",
        argument: "DEVICES",
        count: 1,
        why: "the command is the stand-in xcrun, not smix, and DEVICES (xcrun_stand_in.rs) \
              is the stand-in's listing variable",
    },
];

/// What each `env_remove` call of `code` is handed, read over any white
/// space between the receiver and the call.
fn removals(code: &str) -> Vec<String> {
    let call = "env_remove(";
    code.match_indices(call)
        .filter(|(at, _)| {
            let before = code[..*at].trim_end();
            before.ends_with('.') || before.ends_with("::")
        })
        .map(|(at, _)| {
            let rest = &code[at + call.len()..];
            let mut depth = 1usize;
            let end = rest
                .char_indices()
                .find(|&(_, c)| {
                    match c {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })
                .map_or(rest.len(), |(i, _)| i);
            rest[..end].trim().to_string()
        })
        .collect()
}

/// The string a `const` of `code` named `name` holds, if one does.
fn constant(code: &str, name: &str) -> Option<String> {
    let declared = format!("const {name}: &str = \"");
    let (_, value) = code.split_once(&declared)?;
    value.split_once('"').map(|(v, _)| v.to_string())
}

/// The removals of `code` that are not a variable written out or held by
/// a constant of the file, counted by what they are handed; and those
/// written or held as the port.
pub(super) fn removed_by_name(code: &str) -> (Vec<(String, usize)>, usize) {
    let mut named: Vec<(String, usize)> = Vec::new();
    let mut port = 0;
    for argument in removals(code) {
        let value = match argument.strip_prefix('"') {
            Some(written) => written.strip_suffix('"').map(str::to_string),
            None => constant(code, &argument),
        };
        match value {
            Some(v) if v == VARIABLE => port += 1,
            Some(_) => {}
            None => match named.iter_mut().find(|(a, _)| *a == argument) {
                Some((_, n)) => *n += 1,
                None => named.push((argument, 1)),
            },
        }
    }
    (named, port)
}
