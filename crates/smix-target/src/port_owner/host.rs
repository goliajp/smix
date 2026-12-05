//! Host evidence for the device behind a runner port.

use super::Authority;

/// Serials holding the local `port`, read off `adb forward --list`.
///
/// Its rows are `<serial> tcp:<local> tcp:<remote>`, and the local port
/// is the one being asked about — not the remote, which is the same
/// `28080` on every device and is exactly what makes these easy to
/// misread.
pub fn parse_adb_forwards(text: &str, port: u16) -> Vec<String> {
    let want = format!("tcp:{port}");
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let serial = f.next()?;
            let local = f.next()?;
            (local == want).then(|| serial.to_string())
        })
        .collect()
}

/// The device a runner process is bound to, read off its command line.
///
/// Two shapes, because a simulator runner is launched into the
/// simulator's own container while a device runner is aimed with
/// `-destination`:
///
///   * `…/CoreSimulator/Devices/<UDID>/data/…`
///   * `… -destination id=<UDID> …` or `-destination platform=…,id=<UDID>`
///
/// Only those two. A bare `id=` anywhere else in a command line is some
/// other program's argument: a browser helper's `--trial-id=` was once
/// read as a second device on a runner's port. And the value must have
/// the shape of an Apple device identifier, or it is not one.
pub fn udid_from_command(cmd: &str) -> Option<String> {
    if let Some(rest) = cmd.split("/CoreSimulator/Devices/").nth(1) {
        let udid = rest.split('/').next().unwrap_or_default();
        if is_apple_device_id(udid) {
            return Some(udid.to_string());
        }
    }
    let spec = cmd.split("-destination").nth(1)?.trim_start();
    let spec = spec.split(" -").next().unwrap_or_default();
    spec.split(',')
        .map(|part| part.trim().trim_matches(|c| c == '\'' || c == '"'))
        .filter_map(|part| part.strip_prefix("id="))
        .map(|id| id.split_whitespace().next().unwrap_or_default())
        .find(|id| is_apple_device_id(id))
        .map(str::to_string)
}

/// A simulator UDID (`8-4-4-4-12` hex), a current iPhone's (`8-16` hex),
/// or an older device's 40 hex digits.
fn is_apple_device_id(s: &str) -> bool {
    let groups: Vec<usize> = s.split('-').map(str::len).collect();
    let hex = s.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    hex && matches!(groups.as_slice(), [8, 4, 4, 4, 12] | [8, 16] | [40])
}

/// Ask adb which device holds `port`.
pub fn ask_android(port: u16) -> Authority {
    let _span = smix_timing::span("port owner: adb forward --list");
    match adb_forwards() {
        Ok(text) => {
            let held = parse_adb_forwards(&text, port);
            if !held.is_empty() {
                return Authority::Consulted(held);
            }
            // adb naming nobody is not the same as nobody being there.
            // The Android behaviour gate reaches its runner through a
            // wire-recording proxy — `runner up` forwards 28080, the
            // proxy listens on 28090 and relays — and a host process is
            // invisible to `adb forward --list`. Refusing there broke a
            // setup doing nothing wrong, seventeen minutes into a dry
            // run.
            //
            // Safety is unchanged: adb naming a DIFFERENT device still
            // refuses, because that returns above. Only when adb has no
            // answer at all does the question move to whoever is
            // listening, and a relay that cannot say which device it
            // reaches is treated the way a tunnel is on Apple — driven,
            // and said out loud.
            ask_ios(port)
        }
        Err(why) => Authority::Unavailable { why },
    }
}

/// What `adb forward --list` prints, asked of the adb server's socket;
/// with no server up, of the client, which starts one.
fn adb_forwards() -> Result<String, String> {
    if let Ok(text) = smix_adb::server::host_query("host:list-forward") {
        return Ok(text);
    }
    let out = smix_adb::std_command()?
        .args(["forward", "--list"])
        .output()
        .map_err(|e| format!("`adb` could not be run: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`adb forward --list` exited {}",
            out.status.code().unwrap_or(-1)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The arguments every `lsof` question about sockets starts with.
///
/// `-b` keeps lsof away from the kernel calls that can block — the
/// `stat`/`readlink` it makes for paths and mount points, none of which
/// a question about TCP listeners needs. Without it lsof is hostage to
/// whatever is mounted on the machine: measured here at 151 s and ~0%
/// CPU for a query that, with `-b`, answered in under a second with the
/// same lines. `-w` silences the warnings `-b` would otherwise print
/// about the lookups it skipped. `-nP` keeps it from resolving host and
/// service names, which is the other way this question learns to wait.
///
/// One constructor, because there are two callers and a flag added to
/// one of them is how the other goes on hanging.
#[must_use]
pub fn socket_lsof_args(question: &[&str]) -> Vec<String> {
    ["-b", "-w", "-nP"]
        .iter()
        .chain(question)
        .map(|s| (*s).to_string())
        .collect()
}

/// Ask the machine which simulator or device the process on `port` is
/// bound to.
///
/// A listener that names no device is `Unavailable` rather than an
/// empty `Consulted`: something IS serving the port, and this cannot
/// say what — which is a different fact from nothing serving it, and
/// only one of the two is safe to refuse on.
/// The `lsof` question [`ask_ios`] asks: the pids *listening* on `port`.
///
/// `tcp:<port>` alone also matches every socket whose other end, or
/// whose own ephemeral end, is that number — any program on the machine
/// with an outgoing connection that happened to be given it.
#[must_use]
pub fn ios_listener_question(port: u16) -> Vec<String> {
    socket_lsof_args(&["-t", &format!("-iTCP:{port}"), "-sTCP:LISTEN"])
}

pub fn ask_ios(port: u16) -> Authority {
    let _span = smix_timing::span("port owner: lsof + ps");
    let pids = match std::process::Command::new("lsof")
        .args(ios_listener_question(port))
        .output()
    {
        Ok(out) => String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.trim().parse::<u32>().ok())
            .collect::<Vec<_>>(),
        Err(e) => {
            return Authority::Unavailable {
                why: format!("`lsof` could not be run: {e}"),
            };
        }
    };
    if pids.is_empty() {
        return Authority::Consulted(Vec::new());
    }
    let mut found = Vec::new();
    for pid in &pids {
        match smix_lease::procinfo::facts(*pid) {
            Ok(facts) => found.extend(facts.and_then(|f| udid_from_command(&f.cmd))),
            Err(e) => {
                let why = format!("pid {pid} serves the port and could not be read: {e}");
                return Authority::Unavailable { why };
            }
        }
    }
    if found.is_empty() {
        return Authority::Unavailable {
            why: format!(
                "{} process(es) serve the port and none of them names a device",
                pids.len()
            ),
        };
    }
    Authority::Consulted(found)
}
