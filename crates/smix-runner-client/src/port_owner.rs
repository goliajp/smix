//! Which device does this port actually reach?
//!
//! `--device` is the knob a caller aims with, and nothing checked that
//! the port it was paired with goes anywhere near that device. An adb
//! forward can point a local port at a different emulator — or at a
//! phone on the desk — and every guard in §9 #1 still passes, because
//! they all read the `--device` string rather than asking who answers.
//!
//! It cost an hour to find out the hard way: a whole investigation was run against
//! `localhost:28080` believing it was `emulator-5554`, and it was forwarded to
//! `emulator-5556`. Two second-hand facts disagreed for that hour — `dumpsys activity`
//! naming one app and `/windows` naming another — and they were both telling the truth
//! about two different machines.
//!
//! The runner cannot answer this. Both runners' `/health` are byte
//! identical across devices, so the authority has to be host-side and
//! live:
//!
//!   * Android — `adb forward --list`, which owns the mapping
//!   * iOS — the process listening on the port, whose path carries
//!     `CoreSimulator/Devices/<UDID>/`
//!
//! Deliberately NOT the runner registry. Its rows say who *started* a runner, not who the
//! port reaches now: at the time of writing it carried two rows for port 28080 naming
//! devices whose processes were long gone, while the port itself reached a third.

/// What the host-side authority had to say about a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Authority {
    /// It was asked, and these are the devices claiming the port. An
    /// empty list means it was asked and nobody claimed it — which is a
    /// finding, not an absence of one.
    Consulted(Vec<String>),
    /// There was nothing to ask. Physical iOS is reached through a
    /// tunnel this code has never been able to measure — there is no
    /// such device on the machine this was written on — so "no
    /// authority" must not be quietly turned into either answer.
    Unavailable { why: String },
}

/// What to do with a port whose ownership has been resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Safe to connect, and this is the device that will be driven.
    ///
    /// `unchecked` is `Some` when nothing could be consulted. The
    /// connection still happens — refusing would break a platform this
    /// cannot test — but it is never silent, because a pairing nobody
    /// verified reads exactly like one that was verified.
    Proceed {
        device: Option<String>,
        unchecked: Option<String>,
    },
    /// Do not connect. The sentence names both sides.
    Refuse { reason: String },
}

/// Decide whether `port` may be driven as `named`.
///
/// `owners` is what the host-side authority says holds this port. An
/// empty `owners` is **not** agreement — a predicate that passes when
/// its subject is missing has no subject (`gate/absence-needs-presence`).
pub fn decide(port: u16, named: Option<&str>, authority: &Authority) -> Verdict {
    let owners = match authority {
        Authority::Consulted(v) => v.as_slice(),
        Authority::Unavailable { why } => {
            return match named {
                Some(want) => Verdict::Proceed {
                    device: Some(want.to_string()),
                    unchecked: Some(format!(
                        "nothing could be asked who port {port} reaches ({why}), so \
                         driving it as {want} is unverified — if that port is \
                         forwarded elsewhere, this acts on the other device."
                    )),
                },
                // Naming no device means there is no aim to contradict,
                // and something IS serving the port. Refusing here would
                // buy no safety and would turn away every route that
                // reaches a runner by means this cannot interrogate — a
                // tunnel, a test double — so it proceeds and says so.
                None => Verdict::Proceed {
                    device: None,
                    unchecked: Some(format!(
                        "no device was named and nothing could be asked who port \
                         {port} reaches ({why}) — whatever serves that port is \
                         what this drives."
                    )),
                },
            };
        }
    };
    let mut seen: Vec<&str> = Vec::new();
    for o in owners {
        let o = o.trim();
        if !o.is_empty() && !seen.contains(&o) {
            seen.push(o);
        }
    }

    match (named, seen.as_slice()) {
        (Some(want), [only]) if *only == want => Verdict::Proceed {
            device: Some(want.to_string()),
            unchecked: None,
        },
        (Some(want), [only]) => Verdict::Refuse {
            reason: format!(
                "port {port} reaches {only}, and the command named {want}. \
                 Whoever holds the forward decides which device is driven, \
                 not the flag — so this would have acted on {only}."
            ),
        },
        (None, [only]) => Verdict::Proceed {
            device: Some(only.to_string()),
            unchecked: None,
        },
        // Nothing holds the port and nothing serves it. No action can
        // reach any device through it, so there is no misdirection to
        // catch — and refusing here buried the true sentence twice: a
        // runner that died mid-corpus came back as "no evidence it
        // reaches <udid>" on the retry, when what a reader needed was
        // "nothing is listening on that port".
        //
        // This guard is for a port that reaches SOMEONE ELSE. A port
        // that reaches nobody is the connection's story to tell.
        (Some(want), []) => Verdict::Proceed {
            device: Some(want.to_string()),
            unchecked: None,
        },
        // Nothing named and nothing claiming it: there is no aim to
        // protect, and the connection attempt is about to tell a better
        // story than this could. Refusing here replaced "no runner is
        // listening on that port" — the true and actionable sentence —
        // with a remark about claims, which is worse in exactly the
        // situation it fires.
        (None, []) => Verdict::Proceed {
            device: None,
            unchecked: None,
        },
        (want, many) => Verdict::Refuse {
            reason: format!(
                "port {port} is claimed by {} at once ({}), so which device it \
                 reaches is not decidable{}. An ambiguous port is not an \
                 agreeing port.",
                many.len(),
                many.join(", "),
                match want {
                    Some(w) => format!(", including for the named {w}"),
                    None => String::new(),
                }
            ),
        },
    }
}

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

/// The device an iOS runner says it runs on: its `/health` names its
/// simulator in `X-Smix-Device`. `None` when it says nothing — an older
/// runner, or one on a phone — or does not answer in time.
async fn runner_says(client: &reqwest::Client, base: &str) -> Option<Authority> {
    let asked = client
        .get(format!("{}/health", base.trim_end_matches('/')))
        .send();
    let res = tokio::time::timeout(std::time::Duration::from_secs(2), asked)
        .await
        .ok()?
        .ok()?;
    let udid = res.headers().get("X-Smix-Device")?.to_str().ok()?;
    Some(Authority::Consulted(vec![udid.to_ascii_uppercase()]))
}

impl crate::HttpRunnerClient {
    /// The refusal from the port-ownership judgement, computed once.
    ///
    /// An iOS runner is asked first: it names its own simulator in one
    /// loopback round trip, where listing the machine's listening sockets
    /// (`lsof`, then `ps` per listener) took 40-60 ms on every command.
    pub(crate) async fn preflight_port_owner(&self) -> Option<crate::RunnerTransportError> {
        let probe = self.owner_probe?;
        if self.port_verdict.get().is_none() {
            let verdict = self.port_verdict_now(probe).await;
            let _ = self.port_verdict.set(verdict);
        }
        self.port_verdict
            .get()
            .cloned()
            .flatten()
            .map(|reason| crate::RunnerTransportError::WrongDevice { reason })
    }

    async fn port_verdict_now(&self, probe: crate::OwnerProbe) -> Option<String> {
        let port = self
            .base
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .and_then(|s| s.parse::<u16>().ok());
        // No port to ask about is a refusal rather than a pass: this code
        // only runs because a caller asked for the check, and answering
        // "fine" to a question that could not be put is the empty predicate.
        let Some(port) = port else {
            return Some(format!(
                "{} carries no port, so there is nothing to ask who it reaches",
                self.base
            ));
        };
        let authority = match probe {
            crate::OwnerProbe::Android => ask_android(port),
            crate::OwnerProbe::Ios => match runner_says(&self.client, &self.base).await {
                Some(said) => said,
                None => ask_ios(port),
            },
        };
        match decide(port, self.expected_device.as_deref(), &authority) {
            Verdict::Proceed { unchecked, .. } => {
                if let Some(said) = unchecked {
                    eprintln!("warning: {said}");
                }
                None
            }
            Verdict::Refuse { reason } => Some(reason),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Measured 2026-09-19, inside a release dry-run: plain
    // `lsof -nP -iTCP -sTCP:LISTEN` sat for 151 s at ~0% CPU while
    // `lsof -b -w` with the same query answered in 0.97 s with the same
    // 264 lines. Every `smix run` started in that window died at its
    // 120 s ceiling before printing a step. Asking about sockets needs
    // none of the path and mount lookups `-b` leaves out.
    #[test]
    fn a_socket_question_never_makes_the_blocking_kernel_calls() {
        let args = socket_lsof_args(&["-iTCP", "-sTCP:LISTEN", "-FpPn"]);
        assert_eq!(&args[..3], ["-b", "-w", "-nP"]);
        assert_eq!(&args[3..], ["-iTCP", "-sTCP:LISTEN", "-FpPn"]);
    }

    fn owners(v: &[&str]) -> Authority {
        Authority::Consulted(v.iter().map(|s| s.to_string()).collect())
    }

    const NONE: Authority = Authority::Consulted(Vec::new());

    #[test]
    fn a_relay_on_the_port_is_asked_about_rather_than_refused() {
        // What `ask_android` does when adb names nobody, expressed over
        // the decision rather than the shell: a port served by something
        // that cannot say which device it reaches is driven with a
        // warning, not refused. The gate's wire-recording proxy is
        // exactly that, and refusing it stopped a dry run.
        let v = decide(
            28090,
            Some("emulator-5554"),
            &Authority::Unavailable {
                why: "1 process(es) serve the port and none of them names a device".into(),
            },
        );
        let Verdict::Proceed { unchecked, .. } = v else {
            panic!("a relay that cannot name its device must not be refused");
        };
        assert!(unchecked.is_some(), "and it must not be silent about it");
    }

    #[test]
    fn adb_forwards_are_read_by_local_port_not_remote() {
        // Verbatim from `adb forward --list` on the machine where this
        // was found. Every row's remote is 28080, so a parser reading
        // the wrong column agrees with everything.
        let text = "emulator-5556 tcp:28080 tcp:28080\n\
                    emulator-5556 tcp:22089 tcp:28080\n\
                    emulator-5554 tcp:28090 tcp:28080\n";
        assert_eq!(parse_adb_forwards(text, 28090), vec!["emulator-5554"]);
        assert_eq!(parse_adb_forwards(text, 28080), vec!["emulator-5556"]);
        assert_eq!(parse_adb_forwards(text, 22089), vec!["emulator-5556"]);
        assert!(parse_adb_forwards(text, 22087).is_empty());
    }

    #[test]
    fn adb_forwards_survive_the_header_and_blank_lines() {
        assert!(parse_adb_forwards("List of devices attached\n\n", 28090).is_empty());
    }

    #[test]
    fn simulator_runner_names_its_device_in_its_path() {
        // Verbatim, truncated: the pid listening on 22087.
        let cmd = "/Users/x/Library/Developer/CoreSimulator/Devices/\
                   5D087114-ECB3-443C-8DDB-40EEF9CFB90C/data/Containers/Bundle/\
                   Application/28EBF37A/SmixRunnerUITests-Runner.app/SmixRunner";
        assert_eq!(
            udid_from_command(cmd).as_deref(),
            Some("5D087114-ECB3-443C-8DDB-40EEF9CFB90C")
        );
    }

    #[test]
    fn device_runner_names_its_device_in_its_destination() {
        let cmd =
            "xcodebuild test-without-building -destination id=00008120-0000000000A1D2E3 -quiet";
        assert_eq!(
            udid_from_command(cmd).as_deref(),
            Some("00008120-0000000000A1D2E3")
        );
    }

    #[test]
    fn a_simulator_destination_names_its_device_after_the_platform() {
        let cmd = "xcodebuild test -project SmixRunner.xcodeproj -scheme SmixRunner \
                   -destination platform=iOS Simulator,id=5D087114-ECB3-443C-8DDB-40EEF9CFB90C \
                   -derivedDataPath .smix/runner/dd";
        assert_eq!(
            udid_from_command(cmd).as_deref(),
            Some("5D087114-ECB3-443C-8DDB-40EEF9CFB90C")
        );
    }

    #[test]
    fn a_command_naming_no_device_yields_none() {
        assert_eq!(udid_from_command("/usr/bin/nc -l 22087"), None);
    }

    // 2026-09-26: a browser helper held port 55726 as the local end of an
    // outgoing connection, and its `--field-trial…id=…` argument was read
    // as a second device on the runner's port.
    #[test]
    fn an_id_argument_that_is_not_a_destination_names_no_device() {
        let cmd = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome \
                   Framework.framework/Helpers/Google Chrome Helper --type=utility \
                   --utility-sub-type=network.mojom.NetworkService --lang=zh-CN \
                   --enable-features=Foo --variations-seed-version --trial-id=3190708989122997041";
        assert_eq!(udid_from_command(cmd), None);
    }

    #[test]
    fn a_destination_id_without_a_device_shape_names_no_device() {
        assert_eq!(
            udid_from_command("xcodebuild -destination id=3190708989122997041"),
            None
        );
    }

    #[test]
    fn only_processes_listening_on_the_port_are_asked_about() {
        let args = ios_listener_question(55726);
        assert!(args.iter().any(|a| a == "-iTCP:55726"), "{args:?}");
        assert!(args.iter().any(|a| a == "-sTCP:LISTEN"), "{args:?}");
        assert_eq!(&args[..3], ["-b", "-w", "-nP"]);
    }

    #[test]
    fn agreeing_port_proceeds() {
        assert_eq!(
            decide(28090, Some("emulator-5554"), &owners(&["emulator-5554"])),
            Verdict::Proceed {
                device: Some("emulator-5554".into()),
                unchecked: None
            }
        );
    }

    #[test]
    fn disagreeing_port_refuses_and_names_both_sides() {
        let v = decide(28080, Some("emulator-5554"), &owners(&["emulator-5556"]));
        let Verdict::Refuse { reason } = v else {
            panic!("a port reaching another device must not proceed");
        };
        // Both halves, or the reader cannot tell which way round it is.
        assert!(reason.contains("emulator-5554"), "reason: {reason}");
        assert!(reason.contains("emulator-5556"), "reason: {reason}");
        assert!(reason.contains("28080"), "reason: {reason}");
    }

    #[test]
    fn a_port_that_reaches_nobody_is_the_connections_story() {
        // The first cut refused here, and it cost two true sentences:
        // an iOS runner that died mid-corpus produced "no evidence it
        // reaches <udid>" on the retry, where "nothing is listening on
        // that port" was both true and actionable.
        //
        // Nothing is given up. This guard exists to catch a port that
        // reaches SOMEONE ELSE; a port that reaches nobody carries no
        // action to any device, so there is nothing to protect.
        assert_eq!(
            decide(28080, Some("emulator-5554"), &NONE),
            Verdict::Proceed {
                device: Some("emulator-5554".into()),
                unchecked: None
            }
        );
    }

    #[test]
    fn two_claimants_refuse() {
        let v = decide(
            28080,
            Some("emulator-5554"),
            &owners(&["emulator-5554", "emulator-5556"]),
        );
        assert!(
            matches!(v, Verdict::Refuse { .. }),
            "an ambiguous port is not an agreeing port, even when one claimant is ours"
        );
    }

    #[test]
    fn unnamed_adopts_the_single_owner_and_says_so() {
        assert_eq!(
            decide(28080, None, &owners(&["emulator-5556"])),
            Verdict::Proceed {
                device: Some("emulator-5556".into()),
                unchecked: None
            },
            "with no device named, the port's owner is the answer — stated, not assumed"
        );
    }

    #[test]
    fn unaskable_authority_proceeds_but_never_silently() {
        let v = decide(
            22087,
            Some("00008120-001"),
            &Authority::Unavailable {
                why: "no listener on the port".into(),
            },
        );
        let Verdict::Proceed { device, unchecked } = v else {
            panic!("refusing here would break a route this cannot measure");
        };
        assert_eq!(device.as_deref(), Some("00008120-001"));
        let said = unchecked.expect("an unverified pairing must say it is unverified");
        assert!(said.contains("22087"), "said: {said}");
        assert!(said.contains("00008120-001"), "said: {said}");
    }

    #[test]
    fn unaskable_authority_with_no_device_named_proceeds_but_says_so() {
        // Naming nothing means there is no aim to contradict, and
        // something is serving the port. The first cut refused here and
        // turned away every runner reached by means this cannot
        // interrogate — a tunnel, or the in-process mock two adapter
        // tests drive. That bought no safety: the danger this guards
        // against is a named device being silently replaced, and there
        // is no name here to replace.
        let v = decide(
            22087,
            None,
            &Authority::Unavailable {
                why: "1 process(es) serve the port and none of them names a device".into(),
            },
        );
        let Verdict::Proceed { device, unchecked } = v else {
            panic!("refusing here turns away routes that cannot be interrogated");
        };
        assert_eq!(device, None);
        assert!(
            unchecked.is_some_and(|s| s.contains("22087")),
            "an unverified pairing must still say it is unverified"
        );
    }

    #[test]
    fn unnamed_with_no_owner_leaves_the_story_to_the_connection() {
        // The first cut refused here, and it cost the SDK's own test of
        // the lazy path its message: with nothing named and nothing on
        // the port, the accurate sentence is "no runner is listening",
        // and this guard was overwriting it with a remark about claims.
        // The safety this guard exists for — a named device silently
        // replaced — has no subject here.
        assert_eq!(
            decide(28080, None, &NONE),
            Verdict::Proceed {
                device: None,
                unchecked: None
            }
        );
    }
}
