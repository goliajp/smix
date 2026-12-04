//! What `--host` sends ahead: each local path an argument names, where it
//! goes on the other machine, and the argument line rewritten to point there.

use std::path::{Path, PathBuf};

use crate::host_files::{self, File};

/// One path argument and where it is on the other machine.
pub(super) struct Staged {
    pub(super) local: PathBuf,
    pub(super) remote: String,
    /// What to send first: (local source, remote destination), `None` for
    /// an output.
    pub(super) send: Option<(PathBuf, String)>,
    pub(super) output: bool,
}

pub(super) fn stage_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{}-{nanos}", std::process::id())
}

/// Where each path goes on the other machine, under `base` (relative to
/// its home).
pub(super) fn stage(files: &[File<'_>], base: &str) -> Result<Vec<Staged>, String> {
    let mut out = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let local = host_files::path_of(f);
        let name = local
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| format!("{} names no file", local.display()))?;
        let slot = format!("{base}/{n}");
        let staged = match f {
            File::Input(p) => {
                if !p.exists() {
                    return Err(format!("{} does not exist here", p.display()));
                }
                // a directory is sent as itself, inside the slot
                Staged {
                    remote: format!("{slot}/{name}"),
                    send: Some((p.to_path_buf(), format!("{slot}/"))),
                    local,
                    output: false,
                }
            }
            File::Flow(p) => {
                let dir = flow_dir(p)?;
                outside_refs(p)?;
                Staged {
                    remote: format!("{slot}/{name}"),
                    send: Some((
                        PathBuf::from(format!("{}/", dir.display())),
                        format!("{slot}/"),
                    )),
                    local,
                    output: false,
                }
            }
            File::Output(_) => Staged {
                remote: format!("{slot}/{name}"),
                send: None,
                local,
                output: true,
            },
        };
        out.push(staged);
    }
    Ok(out)
}

fn flow_dir(flow: &Path) -> Result<PathBuf, String> {
    if !flow.is_file() {
        return Err(format!("{} does not exist here", flow.display()));
    }
    Ok(flow
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf))
}

/// Refuse a flow that refers to a file outside its own directory: only
/// that directory is sent.
fn outside_refs(flow: &Path) -> Result<(), String> {
    let text =
        std::fs::read_to_string(flow).map_err(|e| format!("reading {}: {e}", flow.display()))?;
    match escaping_ref(&text) {
        Some(line) => Err(format!(
            "{} refers to a file outside its directory ({line}); only its directory \
             is sent to the other machine",
            flow.display()
        )),
        None => Ok(()),
    }
}

/// The first line of a flow naming a path that leaves the flow's directory.
fn escaping_ref(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| {
        !l.starts_with('#')
            && l.split(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .any(|w| w.starts_with("../") || (w.starts_with('/') && w.len() > 1))
    })
}

/// `argv` with each staged path replaced by where it is over there, and
/// `--host` taken out.
pub(super) fn rewrite(argv: &[String], staged: &[Staged]) -> Vec<String> {
    let swap = |v: &str| -> String {
        staged
            .iter()
            .find(|s| s.local.as_os_str() == v)
            .map_or_else(|| v.to_owned(), |s| s.remote.clone())
    };
    let mut out = Vec::new();
    let mut skip = false;
    for a in argv {
        if skip {
            skip = false;
            continue;
        }
        if a == "--host" {
            skip = true;
            continue;
        }
        if a.starts_with("--host=") {
            continue;
        }
        match a.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                out.push(format!("{flag}={}", swap(value)))
            }
            _ => out.push(swap(a)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(local: &str, remote: &str) -> Staged {
        Staged {
            local: PathBuf::from(local),
            remote: remote.into(),
            send: None,
            output: false,
        }
    }

    #[test]
    fn host_goes_and_staged_paths_are_swapped_in_every_spelling() {
        let argv: Vec<String> = [
            "smix",
            "--host",
            "mini2",
            "sim",
            "install",
            "02",
            "build/App.app",
            "--out=shot.png",
            "--host=x",
        ]
        .map(String::from)
        .to_vec();
        let staged = [
            st("build/App.app", "s/0/App.app"),
            st("shot.png", "s/1/shot.png"),
        ];
        assert_eq!(
            rewrite(&argv, &staged),
            [
                "smix",
                "sim",
                "install",
                "02",
                "s/0/App.app",
                "--out=s/1/shot.png"
            ]
        );
    }

    #[test]
    fn a_flow_reaching_outside_its_directory_is_named() {
        assert_eq!(escaping_ref("- runFlow: sub/login.yaml\n"), None);
        assert_eq!(
            escaping_ref("- runFlow: ../shared/login.yaml\n"),
            Some("- runFlow: ../shared/login.yaml")
        );
        assert!(escaping_ref("- addMedia: \"/Users/me/a.png\"\n").is_some());
        assert_eq!(escaping_ref("# see ../notes\n- tapOn: \"a / b\"\n"), None);
    }
}
