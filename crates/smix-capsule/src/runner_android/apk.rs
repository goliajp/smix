use super::*;

/// The machine directory the Android runner project goes under; the
/// project itself is the tree for these sources, as on iOS
/// (`<machine>/runner-sources/android/<version>-<digest>/`).
fn machine_dir() -> Option<PathBuf> {
    smix_lease::store::machine_root()
}

/// Extract the shipped Android runner project and build its
/// instrumentation APK.
///
/// The old behaviour was to fail here, naming a path relative to the
/// caller's working directory — which is the *driven project*, not
/// smix. So the instruction ("cd android-runner") was addressed to a
/// directory that exists only in a clone of smix itself, and everyone
/// who had merely installed smix was told there was no APK. They
/// concluded, reasonably and wrongly, that smix could not drive Android
/// at all: the capability was implemented, gated behind an artifact
/// nothing shipped.
///
/// The sources ship now (`smix-runner-sources`), so the missing APK is
/// something smix can produce rather than something to complain about —
/// exactly what the iOS path does with `xcodebuild`. First run pays a
/// gradle build; later runs find the APK where this left it.
pub(crate) fn ensure_installed_apk() -> Result<(PathBuf, bool), String> {
    let machine = machine_dir().ok_or_else(|| {
        "no HOME or XDG_DATA_HOME, so there is nowhere to install the \
                        Android runner project"
            .to_string()
    })?;
    // A tree of its own for these sources: another smix on this machine
    // syncing its sources cannot pull it out from under the gradle build
    // below (AD2).
    let ensured =
        smix_runner_sources::ensure_tree(&machine, smix_runner_sources::RunnerPlatform::Android)
            .map_err(|e| {
                format!(
                    "extracting the Android runner project under {}: {e}",
                    machine.display()
                )
            })?;
    let dir = ensured.dir;
    if ensured.extracted {
        println!(
            "[runner] android sources {} extracted → {}",
            smix_runner_sources::SOURCES_VERSION,
            dir.display()
        );
    }

    let want = format!("{:016x}", smix_runner_sources::android_sources_digest());
    ensure_built(&dir, &want, build_apk_in)
}

/// The APK in `dir`, built by `build` unless it is recorded as built from
/// the sources `want` names. Returns whether this call built it.
///
/// Under an exclusive lock on the tree: two smix processes starting the
/// runner at once ran gradle in the same directory together, and one
/// deleted the other's `output-metadata.json` mid-build (a consumer's two
/// rounds, 2026-10-30). The second now waits, then finds the stamp the
/// first wrote and builds nothing.
pub(crate) fn ensure_built(
    dir: &Path,
    want: &str,
    build: impl FnOnce(&Path) -> Result<PathBuf, String>,
) -> Result<(PathBuf, bool), String> {
    let lock_path = dir.join(".smix-build.lock");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| format!("opening {}: {e}", lock_path.display()))?;
    if lock.try_lock().is_err() {
        println!(
            "[runner] another smix is building the Android runner in {} — waiting for it",
            dir.display()
        );
        lock.lock()
            .map_err(|e| format!("waiting for {}: {e}", lock_path.display()))?;
    }
    let apk = dir.join("app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk");
    // The invariant is "was this APK built from these sources", and the
    // way to know is to have written down which sources, at the time the
    // build finished. The tree is these sources' own now, so what this
    // guards against is an APK file from a build that never finished —
    // gradle writes it before the build is done, and an interrupted
    // build leaves it. Before trees were per-source it also caught an
    // APK built from another version's sources, which is how the
    // runner once answered `not_implemented` for a route whose Kotlin
    // sat one directory away (the v1.0.10 cycle, on this platform).
    let stamp = dir.join(".smix-apk-sources");
    let built_from = std::fs::read_to_string(&stamp).unwrap_or_default();
    if apk.is_file() && built_from.trim() == want {
        return Ok((apk, false));
    }
    if apk.is_file() {
        println!(
            "[runner] the instrumentation APK was not recorded as built from these sources — rebuilding"
        );
    } else {
        println!(
            "[runner] building the instrumentation APK (first run of these sources on this machine)"
        );
    }
    let built = build(dir)?;
    debug_assert_eq!(built, apk);
    // Written only after the APK exists: a stamp for a build that did
    // not produce one would claim the artifact is current forever.
    if let Err(e) = std::fs::write(&stamp, want) {
        eprintln!("[runner] could not record what the APK was built from: {e}");
    }
    // the lock goes with `lock`, after the stamp is written
    Ok((apk, true))
}

/// Run gradle's `assembleDebugAndroidTest` in `tree` and return the APK.
///
/// Shared by both trees, because both have the same obligation: the
/// artifact must be no older than the sources beside it.
pub(crate) fn build_apk_in(tree: &Path) -> Result<PathBuf, String> {
    // Gradle finds the SDK through ANDROID_HOME or a local.properties, and
    // a shell started over ssh has neither: the build then failed with
    // "SDK location not found", and a caller saw only that `runner up` had.
    let sdk = smix_adb::sdk_root()
        .ok_or_else(|| no_sdk(&smix_adb::sdk_candidates(&|k| std::env::var(k).ok())))?;
    let out = Command::new("./gradlew")
        .args([":app:assembleDebugAndroidTest", "--console=plain"])
        .env("ANDROID_HOME", &sdk)
        .current_dir(tree)
        .output()
        .map_err(|e| {
            format!(
                "the Android runner needs a build and ./gradlew could not start: {e}\n\
                 Its project is at {} — an Android SDK is required, the same way the \
                 iOS runner requires Xcode.",
                tree.display()
            )
        })?;
    if !out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        let all: Vec<&str> = stdout.lines().collect();
        let tail = all[all.len().saturating_sub(15)..].join("\n");
        return Err(format!(
            "building the Android runner failed in {}:\n{}\n{}",
            tree.display(),
            tail,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let apk = tree.join("app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk");
    if !apk.is_file() {
        return Err(format!(
            "the gradle build reported success but produced no APK at {}",
            apk.display()
        ));
    }
    Ok(apk)
}

/// The refusal for a machine with no Android SDK in any place smix looks.
pub(crate) fn no_sdk(looked: &[(PathBuf, smix_adb::AdbSource)]) -> String {
    let places: Vec<String> = looked
        .iter()
        .map(|(p, from)| format!("{} (from {from})", p.display()))
        .collect();
    format!(
        "the Android runner is built on this machine and needs the Android SDK, \
         which is not in any place smix looks: {}. Set ANDROID_HOME to the SDK.",
        if places.is_empty() {
            "none — neither ANDROID_HOME, ANDROID_SDK_ROOT nor HOME is set".to_string()
        } else {
            places.join(", ")
        }
    )
}
