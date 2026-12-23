use smix_runner_wire::HealthResponse;

/// Bare HTTP GET /health against `localhost:<port>`; true on a 200 line.
pub fn health_ok(port: u16) -> bool {
    read_health_bytes(port, 64)
        .map(|(status_ok, _body)| status_ok)
        .unwrap_or(false)
}

/// What `GET /health` on a port came to: gone, or only not heard from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthRead {
    /// A 200.
    Answers,
    /// The connection was refused: nothing listens on the port.
    Refused,
    /// Neither: another connect failure, no answer in time, or not a 200.
    Inconclusive(String),
}

/// `GET /health` on `localhost:<port>`, keeping apart the ways it can fail.
pub fn read_health(port: u16) -> HealthRead {
    let stream = match connect(port) {
        Ok(stream) => stream,
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => return HealthRead::Refused,
        Err(e) => {
            return HealthRead::Inconclusive(format!("could not connect to 127.0.0.1:{port}: {e}"));
        }
    };
    match exchange(stream, port, "/health", &[], 64, HEALTH_TIMEOUT) {
        Ok((200, _)) => HealthRead::Answers,
        Ok((status, _)) => {
            HealthRead::Inconclusive(format!("/health on port {port} answered {status}"))
        }
        Err(why) => HealthRead::Inconclusive(why),
    }
}

/// What one `GET /health` said, body included.
#[derive(Debug, Clone)]
pub enum HealthDetail {
    /// The port gave no 200.
    NoAnswer,
    /// A 200 that ended before the length it declared: what the body would
    /// have said is not known.
    CutShort,
    /// The whole body, with only `ok` set where it is not the extended one.
    Said(Box<HealthResponse>),
}

/// The whole of one `GET /health`.
pub fn health_detail(port: u16) -> HealthDetail {
    let Ok((true, response)) = read_health_bytes(port, 4096) else {
        return HealthDetail::NoAnswer;
    };
    let Some(body) = whole_body(&response) else {
        return HealthDetail::CutShort;
    };
    HealthDetail::Said(Box::new(serde_json::from_slice(body).unwrap_or(
        HealthResponse {
            ok: true,
            ..Default::default()
        },
    )))
}

/// The body of `response`, or `None` when less of it arrived than its
/// `Content-Length`: the header and the body are two writes of the runner,
/// and a read that ended between them looks like an empty body.
fn whole_body(response: &[u8]) -> Option<&[u8]> {
    let end = response.windows(4).position(|w| w == b"\r\n\r\n")?;
    let (head, body) = response.split_at_checked(end + 4)?;
    let declared = String::from_utf8_lossy(head)
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, length)| length.trim().parse::<usize>().ok());
    match declared {
        Some(length) => body.get(..length),
        None => Some(body),
    }
}

/// Read `runnerVersion` from the `GET /health` body. Returns
/// `Some("<ver>")` when the runner emits the extended body (runners
/// carrying `SmixRunnerServer.swift`'s `responseDetail` wiring);
/// `None` for older runners that still return the legacy `{"ok":true}`
/// shape, or when the socket read failed / the body wasn't parseable
/// JSON. `None` MUST NOT be treated as a version-mismatch — it's the
/// "runner too old to tell me" signal, and the CLI keeps booting.
pub fn health_runner_version(port: u16) -> Option<String> {
    let (ok, body) = read_health_bytes(port, 4096).ok()?;
    if !ok {
        return None;
    }
    // Extract just the JSON body (after the blank line separator).
    let body_start = body
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)?;
    let json_bytes = &body[body_start..];
    let value: serde_json::Value = serde_json::from_slice(json_bytes).ok()?;
    let v = value.get("runnerVersion")?.as_str()?;
    if v.is_empty() {
        None
    } else {
        Some(v.to_string())
    }
}

/// The wire schemas the running runner says it speaks.
///
/// Empty when the runner predates the question or the read failed — which
/// means "it did not say", not "it speaks none". The two are different and
/// only one of them is a reason to stop.
pub fn health_wire_schemas(port: u16) -> Vec<u32> {
    let Ok((ok, body)) = read_health_bytes(port, 4096) else {
        return Vec::new();
    };
    if !ok {
        return Vec::new();
    }
    let Some(start) = body
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
    else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&body[start..]) else {
        return Vec::new();
    };
    value
        .get("wireSchema")
        .and_then(|w| w.get("supports"))
        .and_then(serde_json::Value::as_array)
        .map(|xs| {
            xs.iter()
                .filter_map(serde_json::Value::as_u64)
                .filter_map(|n| u32::try_from(n).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// What a runner answers when asked whether its session still works.
///
/// `/health` cannot answer this. It is a closure over a boot date and an
/// environment variable — it never touches the app, the `XCUIApplication`
/// or a session table, so it says 200 for as long as the socket is being
/// read. A runner whose app was reinstalled out from under it answers
/// `/health` 200 and `/tree` 500 at the same instant, and that pair is
/// the whole of this type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionProbe {
    /// A snapshot came back. The next real call will work.
    Usable,
    /// The runner said, in its own words, that it cannot snapshot.
    Gone {
        /// The runner's own category for the failure, e.g. `not-running`.
        reason: String,
        /// The runner's own sentence about what to do, carried verbatim.
        hint: String,
    },
    /// Nothing came back before the deadline, or the connection died.
    ///
    /// Separate from [`SessionProbe::Gone`] on purpose: a runner that
    /// answers with a diagnosis is not in the same state as one that has
    /// stopped answering, and only the first can be quoted back.
    Silent {
        /// What happened at the transport, in a form worth printing.
        detail: String,
    },
}

/// [`probe_session`], about a named app rather than whichever one the
/// runner happens to be bound to.
///
/// Naming it matters where the two can differ — after a fallback that
/// re-attached, the runner may be answering about something other than
/// the app that was asked for, and a probe that does not say a name
/// cannot tell those apart.
impl SessionProbe {
    /// The reason this session cannot be driven, or `None` when it can.
    pub fn unusable_because(&self) -> Option<&str> {
        match self {
            SessionProbe::Usable => None,
            SessionProbe::Gone { reason, .. } => Some(reason),
            SessionProbe::Silent { detail } => Some(detail),
        }
    }
}

/// How long the probe waits for a snapshot before calling it silence.
///
/// Its own deadline, deliberately not `/health`'s: the typical way a
/// session dies is that the snapshot never comes back, so a probe that
/// waits indefinitely hangs in exactly the case it exists to detect.
/// A healthy tree measured 48–63 ms and a refusal 3.8 ms, so five
/// seconds is silence rather than slowness.
const SESSION_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Ask the runner on `port` whether its session still works.
///
/// The question goes to `/tree` rather than to some cheaper purpose-built
/// route, because the thing worth knowing is whether the next real call
/// will succeed — and `/tree` *is* that call. A route that only read
/// `app.state` would be a proxy, and a proxy can answer "fine" while
/// `/tree` still returns 500, which is a new way to be wrong about the
/// same thing.
pub fn probe_session(port: u16) -> SessionProbe {
    // unnamed-probe: this is the unnamed face itself. Callers that know
    // which app they mean should say so; this one exists for the callers
    // that do not, and it answers about whatever the runner is bound to.
    probe_session_for(port, None)
}

/// [`probe_session`], about a named app rather than whichever one the
/// runner happens to be bound to.
///
/// Naming it matters where the two can differ — after a fallback that
/// re-attached, the runner may be answering about something other than
/// the app that was asked for, and a probe that does not say a name
/// cannot tell those apart. Measured on 2026-08-14: a runner bound to
/// `jp.golia.smix.fixture` answers `/tree` 200 for that name and 500
/// (`snapshot_unavailable` / `not-running`) for one that is not running,
/// so the named question does discriminate.
pub fn probe_session_for(port: u16, bundle: Option<&str>) -> SessionProbe {
    // Enough to carry a refusal whole (401 bytes when reproduced) and to
    // recognise a tree without reading all 21 KB of one.
    let named: [(&str, &str); 1];
    // No name means no header, rather than an empty one. The runner reads
    // an empty `App-Bundle-Id` as absent, so both behave the same on the
    // wire — but an implementation that always sends the header makes
    // "did it name the app" true for free, and the question stops being
    // asked.
    let headers: &[(&str, &str)] = match bundle {
        Some(id) => {
            named = [("App-Bundle-Id", id)];
            &named
        }
        None => &[],
    };
    let (status, body) = match read_get(port, "/tree", headers, 2048, SESSION_PROBE_TIMEOUT) {
        Ok(pair) => pair,
        Err(detail) => return SessionProbe::Silent { detail },
    };
    if status == 200 {
        return SessionProbe::Usable;
    }
    let json = body
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| i + 4)
        .and_then(|start| serde_json::from_slice::<serde_json::Value>(&body[start..]).ok());
    let field = |name: &str| {
        json.as_ref()
            .and_then(|v| v.get(name))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    SessionProbe::Gone {
        reason: field("reason")
            .or_else(|| field("error"))
            .unwrap_or_else(|| format!("/tree answered {status}")),
        hint: field("hint").unwrap_or_else(|| String::from_utf8_lossy(&body).into_owned()),
    }
}

/// How long `/health` may take to answer.
const HEALTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// `GET /health`, in the shape the health readers above want.
fn read_health_bytes(port: u16, cap: usize) -> Result<(bool, Vec<u8>), ()> {
    read_get(port, "/health", &[], cap, HEALTH_TIMEOUT)
        .map(|(status, body)| (status == 200, body))
        .map_err(|_| ())
}

/// Shared bare-HTTP GET primitive. Returns `(status, raw_response_bytes)`
/// on a parseable response, `Err(why)` when the socket, the deadline or
/// the status line gave nothing to go on. Callers pick apart the byte
/// buffer to answer specific questions.
///
/// The status comes from the status line rather than from searching the
/// buffer for `" 200"` — with a body in the buffer, that search answers
/// yes for a 500 whose text happens to contain the digits, which is the
/// same family of mistake as the one this checkpoint is about.
fn read_get(
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    cap: usize,
    timeout: std::time::Duration,
) -> Result<(u16, Vec<u8>), String> {
    let stream =
        connect(port).map_err(|e| format!("could not connect to 127.0.0.1:{port}: {e}"))?;
    exchange(stream, port, path, headers, cap, timeout)
}

fn connect(port: u16) -> std::io::Result<std::net::TcpStream> {
    smix_lease::reach::may_ask(port)?;
    std::net::TcpStream::connect_timeout(
        &([127, 0, 0, 1], port).into(),
        std::time::Duration::from_secs(1),
    )
}

/// One GET over a connection already made; see [`read_get`].
fn exchange(
    mut s: std::net::TcpStream,
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    cap: usize,
    timeout: std::time::Duration,
) -> Result<(u16, Vec<u8>), String> {
    use std::io::{Read, Write};
    s.set_read_timeout(Some(timeout))
        .map_err(|e| format!("could not set a read deadline: {e}"))?;
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    s.write_all(request.as_bytes())
        .map_err(|e| format!("could not send GET {path}: {e}"))?;
    let mut buf = vec![0u8; cap];
    let mut total = 0usize;
    while total < cap {
        match s.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(_) => break,
        }
    }
    buf.truncate(total);
    let status = std::str::from_utf8(&buf)
        .ok()
        .and_then(|text| text.lines().next())
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| {
            format!("connected to 127.0.0.1:{port} but GET {path} produced no status line within {timeout:?}")
        })?;
    Ok((status, buf))
}
