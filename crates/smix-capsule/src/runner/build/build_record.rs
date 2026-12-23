//! How the runner on one physical device was signed, in a file of its
//! own: `runner-builds/<device id>.json`, beside the directory that holds
//! the device ledgers.
//!
//! Not a ledger row. Every smix installed on the machine reads a device's
//! ledger, and one that has no name for a row's kind cannot read the file
//! that holds it; this file is read only by a build that knows it. A
//! reader takes the fields it knows and a writer keeps the ones it does
//! not, so another per-device value can be kept here later without a
//! change of form.

use serde::{Deserialize, Serialize};
use smix_lease::ProcIdentity;
use smix_lease::store::{LeaseDir, LeaseError, lease_path};
use std::path::{Path, PathBuf};

/// The team and the bundle ids a physical device's runner was signed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    /// The Apple developer team that signed the build.
    pub team: String,
    /// What the runner's bundle ids start with, when not the project's.
    pub bundle_prefix: Option<String>,
}

/// The runner process a record was written for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltFor {
    /// Its pid.
    pub pid: u32,
    /// Its start time, as the ledger's row for it has it.
    pub started_at: String,
}

impl BuiltFor {
    /// Whether `runner` is the process the record was written for.
    #[must_use]
    pub fn is(&self, runner: &ProcIdentity) -> bool {
        self.pid == runner.pid && self.started_at == runner.started_at
    }
}

type Object = serde_json::Map<String, serde_json::Value>;

/// The keys this build writes; every other key is another smix's.
const WRITTEN_HERE: [&str; 3] = ["team", "bundlePrefix", "runner"];

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnDisk {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bundle_prefix: Option<String>,
    /// The runner the two values above describe; a record written before
    /// this was kept has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runner: Option<BuiltFor>,
    /// What this build has no name for.
    #[serde(flatten)]
    rest: Object,
}

/// Where the record of device `udid` is kept.
///
/// # Errors
///
/// `udid` cannot be a file name.
pub fn path(leases: &LeaseDir, udid: &str) -> Result<PathBuf, LeaseError> {
    // the ledger's own rule for an id that may name a file
    let ledger = lease_path(leases, udid)?;
    let name = ledger.file_name().expect("a ledger path names a file");
    Ok(leases.path().with_file_name("runner-builds").join(name))
}

fn unreadable(at: &Path, udid: &str, why: &str) -> String {
    format!(
        "{} does not read as the record of how the runner on {udid} was signed ({why}). It \
         is not taken for a device with no record: a rebuild signed by a guess is refused at \
         install. Run `smix runner down --device {udid}`, which removes the record with the \
         runner, then `smix runner up --device {udid} --app <bundle-id> --team <TEAM>`, with \
         `--runner-bundle-prefix <PREFIX>` when the runner on the device was signed under one.",
        at.display()
    )
}

/// The file's bytes; `None` when there is no file.
fn bytes(at: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(at) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", at.display())),
    }
}

fn on_disk(at: &Path, udid: &str) -> Result<Option<OnDisk>, String> {
    bytes(at)?
        .map(|bytes| serde_json::from_slice(&bytes))
        .transpose()
        .map_err(|e| unreadable(at, udid, &e.to_string()))
}

/// How the runner on `udid` was signed; `None` when nothing was written.
///
/// # Errors
///
/// The file is there and does not say it: never read as `None`.
pub fn read(leases: &LeaseDir, udid: &str) -> Result<Option<Signed>, String> {
    Ok(read_with_its_runner(leases, udid)?.map(|(signed, _)| signed))
}

/// [`read`], with the runner process the record was written for when it
/// names one.
///
/// # Errors
///
/// The file is there and does not say how the runner was signed.
pub fn read_with_its_runner(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<(Signed, Option<BuiltFor>)>, String> {
    let at = path(leases, udid).map_err(|e| e.to_string())?;
    match on_disk(&at, udid)? {
        None
        | Some(OnDisk {
            team: None,
            bundle_prefix: None,
            ..
        }) => Ok(None),
        Some(OnDisk {
            team: Some(team),
            bundle_prefix,
            runner,
            ..
        }) => Ok(Some((
            Signed {
                team,
                bundle_prefix,
            },
            runner,
        ))),
        Some(OnDisk {
            team: None,
            bundle_prefix: Some(_),
            ..
        }) => Err(unreadable(
            &at,
            udid,
            "it names a bundle id prefix and no team",
        )),
    }
}

/// Write down how the runner on `udid` was signed, or with `None` that
/// nothing says it any more. A file left holding nothing is removed.
///
/// # Errors
///
/// The file could not be read, written or removed.
pub fn write(leases: &LeaseDir, udid: &str, signed: Option<&Signed>) -> Result<(), String> {
    put(leases, udid, signed, None, Owner::Any)
}

/// [`write()`], naming the runner process the record describes, so that a
/// runner another smix brings up later is not taken for it.
///
/// # Errors
///
/// The file could not be read or written.
pub fn write_for(
    leases: &LeaseDir,
    udid: &str,
    signed: &Signed,
    runner: &ProcIdentity,
) -> Result<(), String> {
    let runner = BuiltFor {
        pid: runner.pid,
        started_at: runner.started_at.clone(),
    };
    put(leases, udid, Some(signed), Some(runner), Owner::Any)
}

pub(crate) fn forget_for(
    leases: &LeaseDir,
    udid: &str,
    runner: &ProcIdentity,
) -> Result<(), String> {
    put(leases, udid, None, None, Owner::Runner(runner))
}

pub(super) fn forget_unowned(leases: &LeaseDir, udid: &str) -> Result<(), String> {
    put(leases, udid, None, None, Owner::Legacy)
}

enum Owner<'a> {
    Any,
    Legacy,
    Runner(&'a ProcIdentity),
}

fn put(
    leases: &LeaseDir,
    udid: &str,
    signed: Option<&Signed>,
    runner: Option<BuiltFor>,
    expected: Owner<'_>,
) -> Result<(), String> {
    let at = path(leases, udid).map_err(|e| e.to_string())?;
    // what another smix keeps here stays, whatever it made of the values
    // written here; a file that is no object is replaced, and one that
    // could not be read is not taken for either
    let mut rest = bytes(&at)?
        .and_then(|bytes| serde_json::from_slice::<Object>(&bytes).ok())
        .unwrap_or_default();
    if let Some(written_for) = rest.get("runner").filter(|value| !value.is_null()) {
        match expected {
            Owner::Any => {}
            Owner::Runner(proc)
                if serde_json::from_value::<BuiltFor>(written_for.clone())
                    .is_ok_and(|recorded| recorded.is(proc)) => {}
            Owner::Legacy | Owner::Runner(_) => return Ok(()),
        }
    }
    for key in WRITTEN_HERE {
        rest.remove(key);
    }
    let next = OnDisk {
        team: signed.map(|s| s.team.clone()),
        bundle_prefix: signed.and_then(|s| s.bundle_prefix.clone()),
        runner,
        rest,
    };
    if signed.is_none() && next.rest.is_empty() {
        return remove(leases, udid).map_err(|e| e.to_string());
    }
    let dir = at.parent().expect("a record path has a parent");
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let json = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
    // beside the file it replaces, so a writer that dies leaves the old one whole
    let tmp = dir.join(format!(".{udid}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, json).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &at).map_err(|e| format!("{}: {e}", at.display()))
}

/// Remove the whole file: the device's ledger is gone, or the device is
/// no longer registered.
///
/// # Errors
///
/// The file is there and could not be removed.
pub fn remove(leases: &LeaseDir, udid: &str) -> Result<(), LeaseError> {
    let at = path(leases, udid)?;
    match std::fs::remove_file(&at) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(LeaseError::Io {
            path: at.display().to_string(),
            source,
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: &str = "00008999-000A11C0FFEE007E";

    fn machine() -> (tempfile::TempDir, LeaseDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(dir.path().join("leases"));
        let file = dir
            .path()
            .join("runner-builds")
            .join(format!("{PHONE}.json"));
        (dir, leases, file)
    }

    fn on_disk_json(file: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(file).expect("the record file")).expect("json")
    }

    #[test]
    fn a_record_is_written_under_its_device_s_id_and_read_back() {
        let (dir, leases, file) = machine();
        assert_eq!(read(&leases, PHONE), Ok(None), "nothing written yet");
        let built = Signed {
            team: "ZZTEAM0002".into(),
            bundle_prefix: Some("com.example.team".into()),
        };
        write(&leases, PHONE, Some(&built)).expect("record");
        assert_eq!(read(&leases, PHONE), Ok(Some(built)));
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({ "team": "ZZTEAM0002", "bundlePrefix": "com.example.team" })
        );

        // a second build of the same device replaces what the first said
        let rebuilt = Signed {
            team: "ZZTEAM0003".into(),
            bundle_prefix: None,
        };
        write(&leases, PHONE, Some(&rebuilt)).expect("record again");
        assert_eq!(read(&leases, PHONE), Ok(Some(rebuilt)));
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({ "team": "ZZTEAM0003" }),
            "a build under the project's ids writes no prefix"
        );
        let beside: Vec<_> = std::fs::read_dir(file.parent().expect("a directory"))
            .expect("list")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(beside, [file.file_name().expect("a name")]);
        assert!(
            !dir.path().join("leases").exists(),
            "writing the record made a ledger directory"
        );

        write(&leases, PHONE, None).expect("forget");
        assert_eq!(read(&leases, PHONE), Ok(None));
        assert!(!file.exists(), "a record that says nothing is still a file");
    }

    #[test]
    fn a_field_this_build_has_no_name_for_is_read_past_and_kept() {
        let (_dir, leases, file) = machine();
        std::fs::create_dir_all(file.parent().expect("a directory")).expect("mkdir");
        std::fs::write(
            &file,
            br#"{ "team": "ZZTEAM0002", "addedLater": { "n": 1 } }"#,
        )
        .expect("a file a later smix wrote");
        assert_eq!(
            read(&leases, PHONE),
            Ok(Some(Signed {
                team: "ZZTEAM0002".into(),
                bundle_prefix: None
            }))
        );
        let rebuilt = Signed {
            team: "ZZTEAM0003".into(),
            bundle_prefix: Some("com.example.team".into()),
        };
        write(&leases, PHONE, Some(&rebuilt)).expect("record");
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({
                "team": "ZZTEAM0003",
                "bundlePrefix": "com.example.team",
                "addedLater": { "n": 1 },
            })
        );
        write(&leases, PHONE, None).expect("forget");
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({ "addedLater": { "n": 1 } }),
            "forgetting how the runner was signed took another value with it"
        );
        assert_eq!(read(&leases, PHONE), Ok(None));
    }

    #[test]
    fn a_record_names_the_runner_it_was_written_for_and_forgets_it_with_the_rest() {
        let (_dir, leases, file) = machine();
        let built = Signed {
            team: "ZZTEAM0002".into(),
            bundle_prefix: None,
        };
        let runner = ProcIdentity {
            pid: 4242,
            started_at: "Thu Sep 24 10:00:00 2026".into(),
            cmd: "xcodebuild test-without-building".into(),
        };
        write_for(&leases, PHONE, &built, &runner).expect("record");
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({
                "team": "ZZTEAM0002",
                "runner": { "pid": 4242, "startedAt": "Thu Sep 24 10:00:00 2026" },
            })
        );
        let (signed, written_for) = read_with_its_runner(&leases, PHONE)
            .expect("reads")
            .expect("a record");
        assert_eq!(signed, built);
        let written_for = written_for.expect("the record names no runner");
        assert!(written_for.is(&runner));
        let restarted = ProcIdentity {
            started_at: "Thu Sep 24 11:00:00 2026".into(),
            ..runner.clone()
        };
        assert!(
            !written_for.is(&restarted),
            "a pid reused is another runner"
        );
        let another = ProcIdentity {
            pid: 4243,
            ..runner
        };
        assert!(!written_for.is(&another));

        // a record written without one names none, and drops the old one
        write(&leases, PHONE, Some(&built)).expect("record again");
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({ "team": "ZZTEAM0002" })
        );
        write_for(&leases, PHONE, &built, &another).expect("record");
        write(&leases, PHONE, None).expect("forget");
        assert!(
            !file.exists(),
            "the runner a record named outlived the record"
        );
    }

    #[test]
    fn a_value_this_build_cannot_read_does_not_take_the_others_with_it() {
        let (_dir, leases, file) = machine();
        std::fs::create_dir_all(file.parent().expect("a directory")).expect("mkdir");
        let later = br#"{ "team": { "id": "ZZTEAM0002" }, "addedLater": { "n": 1 } }"#;
        std::fs::write(&file, later).expect("a file a later smix wrote");
        assert!(read(&leases, PHONE).is_err(), "a team that is no string");

        let rebuilt = Signed {
            team: "ZZTEAM0003".into(),
            bundle_prefix: None,
        };
        write(&leases, PHONE, Some(&rebuilt)).expect("record");
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({ "team": "ZZTEAM0003", "addedLater": { "n": 1 } }),
            "a write over a team it could not read dropped what another smix keeps"
        );

        std::fs::write(&file, later).expect("the same file again");
        write(&leases, PHONE, None).expect("forget");
        assert_eq!(
            on_disk_json(&file),
            serde_json::json!({ "addedLater": { "n": 1 } }),
            "forgetting a team it could not read removed the whole file"
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_an_error_that_names_it_and_what_to_do() {
        let mut refused = 0;
        for body in ["{not json", r#"{ "bundlePrefix": "com.example.team" }"#] {
            let (_dir, leases, file) = machine();
            std::fs::create_dir_all(file.parent().expect("a directory")).expect("mkdir");
            std::fs::write(&file, body).expect("a broken file");
            let why = read(&leases, PHONE).expect_err("not a record, and not no record");
            for part in [
                file.display().to_string(),
                "does not read as the record of how the runner on".to_string(),
                format!("smix runner down --device {PHONE}"),
                format!("smix runner up --device {PHONE} --app <bundle-id> --team <TEAM>"),
                "--runner-bundle-prefix <PREFIX>".to_string(),
            ] {
                assert!(why.contains(&part), "{part:?} missing from: {why}");
            }
            // what the error says to do works on the file as it is
            write(&leases, PHONE, None).expect("forget");
            assert!(!file.exists(), "the broken file outlived its runner");
            refused += 1;
        }
        assert_eq!(refused, 2);
    }

    #[test]
    fn an_id_that_is_a_path_is_refused() {
        let (_dir, leases, _file) = machine();
        let built = Signed {
            team: "ZZTEAM0002".into(),
            bundle_prefix: None,
        };
        let mut refused = 0;
        for bad in ["", "a/b", "a b"] {
            assert!(read(&leases, bad).is_err(), "{bad:?}");
            assert!(write(&leases, bad, Some(&built)).is_err(), "{bad:?}");
            refused += 1;
        }
        assert_eq!(refused, 3);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_that_names_it_and_is_left_as_it_is() {
        let built = Signed {
            team: "ZZTEAM0002".into(),
            bundle_prefix: None,
        };
        let mut refused = 0;
        for signed in [Some(&built), None] {
            let (_dir, leases, file) = machine();
            let beside = file.parent().expect("a directory");
            std::fs::create_dir_all(beside).expect("mkdir");
            // a link to itself: there, and reading it fails
            std::os::unix::fs::symlink(&file, &file).expect("a link");
            assert!(std::fs::read(&file).is_err(), "the fixture reads");
            let why = write(&leases, PHONE, signed)
                .expect_err("a record that could not be read was replaced or removed");
            assert!(why.starts_with(&file.display().to_string()), "{why}");
            assert!(
                !why.contains("does not read as the record"),
                "a file that could not be read was reported as one that does not parse: {why}"
            );
            let left: Vec<_> = std::fs::read_dir(beside)
                .expect("list")
                .map(|e| e.expect("entry").file_name())
                .collect();
            assert_eq!(left, [file.file_name().expect("a name")]);
            assert!(
                file.symlink_metadata().expect("still there").is_symlink(),
                "the file nobody could read is another file now"
            );
            refused += 1;
        }
        assert_eq!(refused, 2);
    }
}
