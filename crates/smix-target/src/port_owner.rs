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

mod host;
pub use host::{
    ask_android, ask_ios, ios_listener_question, parse_adb_forwards, socket_lsof_args,
    udid_from_command,
};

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

/// Which host-side authority can say who holds a port.
///
/// The two platforms keep the mapping in different books — adb owns
/// Android's forwards, and on Apple it is the process bound to the
/// device — so the caller says which one to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerProbe {
    /// Ask `adb forward --list`.
    Android,
    /// Ask the process listening on the port.
    Ios,
}

impl OwnerProbe {
    /// Supply the authority for this platform to a runner transport.
    pub fn checker(self) -> PortOwnerCheck {
        match self {
            Self::Android => {
                |client, base, named| Box::pin(Self::Android.verify(client, base, named))
            }
            Self::Ios => |client, base, named| Box::pin(Self::Ios.verify(client, base, named)),
        }
    }

    async fn verify(
        self,
        client: &reqwest::Client,
        base: &str,
        named: Option<&str>,
    ) -> Option<SharedError> {
        let port = base
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .and_then(|s| s.parse::<u16>().ok());
        // No port to ask about is a refusal rather than a pass: this code
        // only runs because a caller asked for the check, and answering
        // "fine" to a question that could not be put is the empty predicate.
        let Some(port) = port else {
            return Some(std::sync::Arc::new(crate::TargetError::MissingPort {
                endpoint: base.to_owned(),
            }));
        };
        let authority = match self {
            Self::Android => ask_android(port),
            Self::Ios => match runner_says(client, base).await {
                Some(said) => said,
                None => ask_ios(port),
            },
        };
        match decide(port, named, &authority) {
            Verdict::Proceed { unchecked, .. } => {
                if let Some(said) = unchecked {
                    eprintln!("warning: {said}");
                }
                None
            }
            Verdict::Refuse { reason } => {
                Some(std::sync::Arc::new(crate::TargetError::PortOwner {
                    port,
                    device: named.map(str::to_owned),
                    authority,
                    reason,
                }))
            }
        }
    }
}

type SharedError = std::sync::Arc<dyn std::error::Error + Send + Sync>;

/// A platform ownership check, suitable for deferring until the first request.
pub type PortOwnerCheck = for<'a> fn(
    &'a reqwest::Client,
    &'a str,
    Option<&'a str>,
) -> std::pin::Pin<
    Box<dyn std::future::Future<Output = Option<SharedError>> + Send + 'a>,
>;

#[cfg(test)]
mod tests;
