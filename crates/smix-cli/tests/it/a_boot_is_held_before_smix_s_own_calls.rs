//! How long a stand-in emulator had said it was booted when smix made its
//! first call of its own, as the stand-in stamped the two calls.
//!
//! smix's rule is a duration: an emulator has to say "booted", from one
//! kernel, for ten seconds before smix acts on it. A count of the readings
//! smix took meanwhile is not that rule: on a busy machine fewer readings
//! fit into the same ten seconds. The stand-in instead touches a file when
//! it answers the first booted reading and another when it gets smix's
//! first own call, and the test compares the two modification times.
//!
//! Why the span cannot come out shorter than what smix waited: the first
//! stamp is written before the stand-in answers, and smix starts its count
//! only once it has that answer; the second is written when smix's own
//! call reaches the stand-in, which smix sends only after a reading at
//! which the count had reached ten seconds. Load can only lengthen the
//! span. It comes out short only by how a file's modification time is
//! taken, which `GRAIN` allows for, or by the wall clock being stepped back
//! during the ten seconds (the stamps use the wall clock, smix a monotonic
//! one), which this test accepts as a limit.

/// How long smix has to see an emulator say it is booted before it makes a
/// call of its own. Written here rather than read from smix, so a change to
/// smix's rule is seen by these tests.
pub(super) const HELD: std::time::Duration = std::time::Duration::from_secs(10);

/// How far a file's modification time can lag the moment it was written:
/// nanoseconds on APFS; on ext4 and tmpfs a coarse clock that one CPU
/// advances, which can go stale for longer than a tick when that CPU is
/// descheduled on a loaded virtual machine. smix reads the device once a
/// second, so a rule shortened by a whole reading still shows below this.
pub(super) const GRAIN: std::time::Duration = std::time::Duration::from_millis(250);

fn first_booted(gone: &str) -> String {
    format!("{gone}.first-booted")
}

fn first_own_call(gone: &str) -> String {
    format!("{gone}.first-own-call")
}

fn once(path: &str) -> String {
    format!("[ -e '{path}' ] || touch '{path}';")
}

/// Shell that stamps the first booted reading; `gone` is the path given to
/// `boots_then`.
pub(super) fn stamp_first_booted(gone: &str) -> String {
    once(&first_booted(gone))
}

/// Shell that stamps smix's first own call.
pub(super) fn stamp_first_own_call(gone: &str) -> String {
    once(&first_own_call(gone))
}

/// Seconds from the first booted reading to smix's first own call;
/// negative when the call came first.
pub(super) fn held_for(gone: &str) -> f64 {
    let at = |path: String| {
        std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .unwrap_or_else(|e| panic!("the stand-in did not stamp {path}: {e}"))
            .duration_since(std::time::UNIX_EPOCH)
            .expect("a stamp after 1970")
            .as_secs_f64()
    };
    at(first_own_call(gone)) - at(first_booted(gone))
}

/// Whether `line` is smix asking one of the services its boot waits on,
/// which is part of the wait and not a call of smix's own after it.
pub(super) fn a_service_read(line: &str) -> bool {
    smix_adb::Service::ALL
        .iter()
        .any(|s| line.contains(&s.read()))
}

/// Whether `line` is one of smix's own calls on a device it booted.
pub(super) fn an_own_call(line: &str) -> bool {
    (line.contains("dumpsys") && !a_service_read(line)) || line.contains("settings list")
}

/// Where in `asked` smix read whether the device had booted.
pub(super) fn boot_readings(asked: &[String]) -> Vec<usize> {
    asked
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("boot_id"))
        .map(|(at, _)| at)
        .collect()
}

/// How many boot readings smix took before its first own call.
pub(super) fn readings_before_own_call(asked: &[String]) -> usize {
    let own_call = asked
        .iter()
        .position(|l| an_own_call(l))
        .unwrap_or_else(|| panic!("smix made no call of its own after the boot: {asked:?}"));
    asked[..own_call]
        .iter()
        .filter(|l| l.contains("boot_id"))
        .count()
}

/// The assertion both boot-wait tests make: smix made its first own call
/// at least `HELD` after the emulator first said it was booted, and read
/// it booted at least once more in between (`booted_before` counts the
/// booted readings before that call).
pub(super) fn assert_held(gone: &str, booted_before: usize, asked: &[String]) {
    let held = held_for(gone);
    assert!(
        held >= (HELD - GRAIN).as_secs_f64(),
        "smix made a call of its own {held:.3}s after the emulator first said it was booted, \
         not the {}s it has to hold: {asked:?}",
        HELD.as_secs()
    );
    assert!(
        booted_before >= 2,
        "smix made a call of its own after {booted_before} booted reading(s); \
         the one that ends the wait comes after the first: {asked:?}"
    );
}
