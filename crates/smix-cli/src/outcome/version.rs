//! `smix --version --json`: which smix this is, as one object.

use super::Fields;
use serde::Serialize;

/// What the build script says when neither git nor a source package named
/// a commit.
const COMMIT_UNKNOWN: &str = "commit unknown";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Version {
    version: &'static str,
    /// `None` where the build does not know it.
    commit: Option<&'static str>,
    wire_schema: WireSchema,
    runner_sources: RunnerSources,
}
impl Fields for Version {}

/// The wire as a runner's `/health` describes its own.
#[derive(Serialize)]
struct WireSchema {
    supports: &'static [u32],
}

/// The stamp of each runner project this binary carries, the one an
/// installed tree is compared with.
#[derive(Serialize)]
struct RunnerSources {
    ios: String,
    android: String,
}

fn commit(stamped: &'static str) -> Option<&'static str> {
    (stamped != COMMIT_UNKNOWN).then_some(stamped)
}

/// Whether `argv` asks the version and asks for it as an object.
///
/// clap answers `--version` where it reads it: a `--json` after it is
/// never read, and one before it is refused, the root having no `--json`
/// of its own. So the line is read once more without its `--json`.
pub(crate) fn asked_as_an_object(argv: &[String]) -> bool {
    let is_json = |arg: &String| arg == "--json";
    let names_version = |arg: &String| arg == "--version" || arg == "-V";
    if !argv.iter().any(is_json) || !argv.iter().any(names_version) {
        return false;
    }
    let without: Vec<&String> = argv.iter().filter(|arg| !is_json(arg)).collect();
    <crate::Cli as clap::CommandFactory>::command()
        .try_get_matches_from(without)
        .is_err_and(|e| e.kind() == clap::error::ErrorKind::DisplayVersion)
}

/// Print the object.
pub(crate) fn print() {
    super::print_read(
        true,
        &Version {
            version: env!("CARGO_PKG_VERSION"),
            commit: commit(env!("SMIX_COMMIT")),
            wire_schema: WireSchema {
                supports: smix_runner_wire::WIRE_SCHEMA_SUPPORTED,
            },
            runner_sources: RunnerSources {
                ios: smix_runner_sources::version_stamp(),
                android: smix_runner_sources::android_version_stamp(),
            },
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_that_knows_no_commit_says_null_not_its_placeholder() {
        assert_eq!(commit(COMMIT_UNKNOWN), None);
        assert_eq!(commit("0123456789ab"), Some("0123456789ab"));
    }

    #[test]
    fn only_the_root_s_version_flag_with_json_asks_for_the_object() {
        let asked = |line: &str| {
            let argv: Vec<String> = line.split(' ').map(str::to_string).collect();
            asked_as_an_object(&argv)
        };
        assert!(asked("smix --version --json"));
        assert!(asked("smix --json -V"));
        assert!(asked("smix --owner qa --json --version"));
        assert!(!asked("smix --version"));
        assert!(!asked("smix --json"));
        assert!(!asked("smix sim list --json"));
        assert!(!asked("smix sim boot --version --json"));
        assert!(!asked("smix --help --json"));
    }
}
