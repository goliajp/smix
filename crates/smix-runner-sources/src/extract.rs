use crate::{
    BACKUPS_KEPT, ExtractError, ExtractReport, SOURCES_TAR_GZ, SOURCES_VERSION, VERSION_FILE,
    version_stamp,
};
use std::io;
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;

const CARRIED_ARTEFACTS: &[&str] = &[
    "SmixCoreFFI.xcframework",
    "SmixCoreFFI.xcframework.zip",
    "SmixCoreFFI.xcframework.zip.sha256",
];

/// Read `<dst>/.smix-runner-version` and return the trimmed content.
/// Returns `Ok(None)` when the file does not exist. Returns `Err` only
/// on I/O failure other than not-found.
pub fn read_installed_version(dst: &Path) -> Result<Option<String>, ExtractError> {
    let path = dst.join(VERSION_FILE);
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s.trim().to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ExtractError::io(format!("reading {}", path.display()), e)),
    }
}

/// Extract the embedded runner sources into `dst`.
///
/// If `dst` is missing or empty, extracts directly. If `dst` is
/// non-empty and `force` is `false`, returns
/// [`ExtractError::DestinationNotEmpty`]. If `dst` is non-empty and
/// `force` is `true`, moves the existing contents to `<dst>.bak-<ts>`
/// alongside `dst` (never inside — avoids the "delete self" trap) and
/// then extracts fresh.
///
/// After a successful extract, writes `<dst>/.smix-runner-version`
/// containing [`SOURCES_VERSION`] + newline. The CLI cascade uses this
/// file to detect version drift on subsequent boots.
pub fn extract_to(dst: &Path, force: bool) -> Result<ExtractReport, ExtractError> {
    let is_empty = if dst.exists() {
        is_directory_empty(dst)
            .map_err(|e| ExtractError::io(format!("scanning {}", dst.display()), e))?
    } else {
        true
    };
    if !is_empty && !force {
        return Err(ExtractError::DestinationNotEmpty(dst.to_path_buf()));
    }

    // The xcframework and its sidecars are excluded from the tarball
    // (fetched or built separately), and `Package.swift` declares a
    // `.binaryTarget(path: "SmixCoreFFI.xcframework")` that xcodebuild
    // dereferences at `Resolve Package Graph` time — a sync that dropped
    // them would leave the project unbuildable.
    let installed = install_tree(
        dst,
        SOURCES_TAR_GZ,
        VERSION_FILE,
        &version_stamp(),
        CARRIED_ARTEFACTS,
    )?;
    let carried_xcframework_from = if installed.carried {
        installed.backup.clone()
    } else {
        None
    };

    // Last, so a rotation failure cannot cost the tree that was just
    // extracted. The message has to say that outright: by this point
    // the runner IS installed, and an error that reads like "install
    // failed" would send someone to re-run a sync that worked.
    let pruned = prune_backups(dst, BACKUPS_KEPT).map_err(|e| {
        ExtractError::io(
            format!(
                "runner sources extracted to {} successfully, but pruning old \
                 backups beside it failed",
                dst.display()
            ),
            e,
        )
    })?;

    Ok(ExtractReport {
        destination: dst.to_path_buf(),
        file_count: installed.file_count,
        backup: installed.backup,
        version_written: SOURCES_VERSION,
        carried_xcframework_from,
        pruned_backups: pruned,
    })
}

/// What [`install_tree`] did.
pub(super) struct Installed {
    file_count: usize,
    /// Where the tree it replaced went, if there was one.
    backup: Option<PathBuf>,
    /// Whether anything named in `carry` came across from that tree.
    carried: bool,
}

/// How many times a swap is tried when another installer keeps putting its
/// own tree into the gap. Installers of this build take the lock beside
/// the directory first, so among them the gap never opens; the bound is for
/// an installer that does not take it (an older smix), and only stops two
/// of them trading the directory forever. Each round leaves a whole tree in
/// place, so a loss here is a clean one.
const SWAP_ATTEMPTS: usize = 16;

/// Hold the install lock beside `dst` until the returned file is dropped.
///
/// Moving the old tree aside and the new one in are two renames. Without
/// mutual exclusion a second installer's tree lands between them, and with
/// several installers at once each keeps undoing the others' swap: eight
/// threads installing five times each lost 28 runs in 200 to that trade.
fn lock_beside(dst: &Path) -> Result<std::fs::File, ExtractError> {
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let base = dst
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "runner".to_string());
    let path = parent.join(format!(".{base}.install-lock"));
    let file = std::fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| ExtractError::io(format!("opening {}", path.display()), e))?;
    file.lock()
        .map_err(|e| ExtractError::io(format!("locking {}", path.display()), e))?;
    Ok(file)
}

/// Put `archive` at `dst` as one whole tree: unpacked beside it, stamped,
/// then moved in.
///
/// Every state `dst` passes through is a complete tree — the old one, or
/// the new one, never a mixture — so a reader, a crash, or a second
/// installer working at the same moment meets one version or the other.
/// With two installers of different sources the last to move in wins, and
/// its stamp is the one in the directory. Within that there is a moment
/// with no `dst` at all (between moving the old tree out and the new one
/// in); a reader then finds nothing rather than something wrong.
///
/// `carry` names paths in the old tree that do not ship and are kept:
/// moved into the new tree just before the swap. The old tree becomes a
/// `<dst>.bak-<n>` beside it; rotation is the caller's.
pub(super) fn install_tree(
    dst: &Path,
    archive: &[u8],
    stamp_file: &str,
    stamp: &str,
    carry: &[&str],
) -> Result<Installed, ExtractError> {
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|e| ExtractError::io(format!("mkdir -p {}", parent.display()), e))?;
    let staging = Staging::beside(dst)?;

    let file_count = unpack(archive, staging.path())?;
    let stamp_path = staging.path().join(stamp_file);
    std::fs::write(&stamp_path, format!("{stamp}\n"))
        .map_err(|e| ExtractError::io(format!("writing {}", stamp_path.display()), e))?;

    let _lock = lock_beside(dst)?;
    let mut carried = false;
    for _ in 0..SWAP_ATTEMPTS {
        carried |= carry_into(dst, staging.path(), carry)?;
        // An empty directory is nothing to keep: removed, not backed up.
        if is_directory_empty(dst).unwrap_or(false) {
            match std::fs::remove_dir(dst) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                // Filled in the meantime by another installer: back it up below.
                Err(e) if is_occupied(&e) => {}
                Err(e) => {
                    return Err(ExtractError::io(
                        format!("removing empty {}", dst.display()),
                        e,
                    ));
                }
            }
        }
        let aside = fresh_backup_path(dst);
        let backup = match std::fs::rename(dst, &aside) {
            Ok(()) => Some(aside),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            // Another installer took that backup name in the same instant.
            Err(e) if is_occupied(&e) => continue,
            Err(e) => {
                return Err(ExtractError::io(
                    format!("moving {} aside", dst.display()),
                    e,
                ));
            }
        };
        match std::fs::rename(staging.path(), dst) {
            Ok(()) => {
                staging.moved_in();
                return Ok(Installed {
                    file_count,
                    backup,
                    carried,
                });
            }
            // Someone else's tree went in between our two moves. It is a
            // whole tree too; go round and put ours over it.
            Err(e) if is_occupied(&e) => {}
            Err(e) => {
                return Err(ExtractError::io(
                    format!("moving {} into {}", staging.path().display(), dst.display()),
                    e,
                ));
            }
        }
    }
    Err(ExtractError::io(
        format!(
            "moving a new tree into {}: another installer replaced it {SWAP_ATTEMPTS} \
             times in a row",
            dst.display()
        ),
        io::Error::from(io::ErrorKind::ResourceBusy),
    ))
}

/// Unpack a gzipped tarball into `into`; returns how many regular files.
pub(crate) fn unpack(archive: &[u8], into: &Path) -> Result<usize, ExtractError> {
    let mut ar = tar::Archive::new(GzDecoder::new(archive));
    ar.set_preserve_permissions(true);
    ar.set_overwrite(true);
    let mut file_count = 0usize;
    for entry in ar
        .entries()
        .map_err(|e| ExtractError::io("reading tar entries", e))?
    {
        let mut entry = entry.map_err(|e| ExtractError::io("reading tar entry", e))?;
        let is_file = entry.header().entry_type().is_file();
        entry.unpack_in(into).map_err(|e| {
            ExtractError::io(
                format!(
                    "unpacking {}",
                    entry
                        .path()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|_| "<unknown>".to_string())
                ),
                e,
            )
        })?;
        if is_file {
            file_count += 1;
        }
    }
    Ok(file_count)
}

/// Move each `carry` path that `from` has and `into` does not. Returns
/// whether any moved.
fn carry_into(from: &Path, into: &Path, carry: &[&str]) -> Result<bool, ExtractError> {
    let mut any = false;
    for rel in carry {
        let src = from.join(rel);
        let dst = into.join(rel);
        if !src.exists() || dst.exists() {
            continue;
        }
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| ExtractError::io(format!("mkdir -p {}", parent.display()), e))?;
        }
        // Same parent directory, so the same filesystem: a rename. The
        // copy is for the case where it is not (a bind mount inside the
        // share directory), where rename answers EXDEV.
        if std::fs::rename(&src, &dst).is_err() {
            copy_dir_recursive(&src, &dst).map_err(|e| {
                ExtractError::io(format!("copying {} to {}", src.display(), dst.display()), e)
            })?;
        }
        any = true;
    }
    Ok(any)
}

/// A rename refused because the target is taken.
pub(crate) fn is_occupied(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::AlreadyExists | io::ErrorKind::DirectoryNotEmpty
    )
}

/// The directory a new tree is built in, beside the destination so moving
/// it in is a rename. Removed on drop unless it was moved in — an unpack
/// that fails halfway leaves nothing behind.
pub(crate) struct Staging {
    path: PathBuf,
    moved: std::cell::Cell<bool>,
}

impl Staging {
    pub(crate) fn beside(dst: &Path) -> Result<Self, ExtractError> {
        let parent = dst.parent().unwrap_or_else(|| Path::new("."));
        let base = dst
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "runner".to_string());
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // Leading dot and a pid: never mistaken for the tree or a backup.
        // The pid alone does not keep two installers apart when they are
        // threads of one process, and the clock does not either: on Linux
        // two threads read the same nanosecond and the second `mkdir`
        // failed (measured 2026-09-25). A per-process counter does.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = parent.join(format!(
            ".{base}.staging-{}-{nanos}-{seq}",
            std::process::id()
        ));
        std::fs::create_dir(&path)
            .map_err(|e| ExtractError::io(format!("mkdir {}", path.display()), e))?;
        Ok(Self {
            path,
            moved: std::cell::Cell::new(false),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn moved_in(&self) {
        self.moved.set(true);
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.moved.get() {
            // A failed install's scratch. The error that got us here is
            // already on its way to the caller; this removal failing would
            // leave a dot-directory, which is not worth replacing it with.
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    if src.is_file() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(src, dst)?;
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let src_p = entry.path();
        let dst_p = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_recursive(&src_p, &dst_p)?;
        } else {
            std::fs::copy(&src_p, &dst_p)?;
        }
    }
    Ok(())
}

fn is_directory_empty(p: &Path) -> io::Result<bool> {
    let mut iter = std::fs::read_dir(p)?;
    Ok(iter.next().is_none())
}

/// Existing `<dst>.bak-<ts>` trees, oldest first.
///
/// Ordered by the timestamp in the name rather than by mtime: the name
/// is what the backup was called at creation, while an mtime can be
/// changed by anything that touches the tree afterwards. A directory
/// whose suffix is not a number is not one of ours and is left alone.
fn existing_backups(dst: &Path) -> io::Result<Vec<(u64, PathBuf)>> {
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let base = dst
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "runner".to_string());
    let prefix = format!("{base}.bak-");

    let mut found = Vec::new();
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(found),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(suffix) = name.strip_prefix(&prefix) else {
            continue;
        };
        let Ok(stamp) = suffix.parse::<u64>() else {
            continue;
        };
        if entry.path().is_dir() {
            found.push((stamp, entry.path()));
        }
    }
    found.sort_by_key(|(stamp, _)| *stamp);
    Ok(found)
}

/// Delete all but the newest `keep` backup trees. Returns what went,
/// oldest first.
fn prune_backups(dst: &Path, keep: usize) -> io::Result<Vec<PathBuf>> {
    let backups = existing_backups(dst)?;
    let excess = backups.len().saturating_sub(keep);
    let mut removed = Vec::new();
    for (_, path) in backups.into_iter().take(excess) {
        std::fs::remove_dir_all(&path)?;
        removed.push(path);
    }
    Ok(removed)
}

/// A `<dst>.bak-<n>` that does not exist yet: seconds since the epoch, or
/// the next free number after it when two syncs land in one second.
fn fresh_backup_path(dst: &Path) -> PathBuf {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    let base = dst
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "runner".to_string());
    let mut n = now;
    loop {
        let candidate = parent.join(format!("{base}.bak-{n}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}
