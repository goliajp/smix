use crate::*;

/// Extended `GET /health` response body.
///
/// The body is purely additive over the legacy bare-200 response.
/// Wire schema versions this build speaks.
///
/// The schema is versioned apart from the runner, because they are not the
/// same thing. A runner that has been up since before a CLI upgrade, and an
/// SDK released on its own cadence, both talk to a wire whose shape may not
/// have moved at all. Tying them to the runner's semver made every version
/// difference an error, including the ones that did not matter.
///
/// Add a version here when the shape changes, and keep the old one for as
/// long as it is still spoken.
pub const WIRE_SCHEMA_SUPPORTED: &[u32] = &[1, 2];

/// The newest schema both ends speak, or `None` when they share none.
///
/// Highest-common rather than exact-match: two builds that both know schema
/// 2 agree on schema 2, whatever their versions say.
#[must_use]
pub fn negotiate_wire_schema(ours: &[u32], theirs: &[u32]) -> Option<u32> {
    ours.iter().filter(|v| theirs.contains(v)).copied().max()
}

/// What a runner says about the wire it speaks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireSchemaInfo {
    /// Every schema the runner speaks.
    #[serde(default)]
    pub supports: Vec<u32>,
    /// The one it settled on with the client that asked, when the client
    /// said what it speaks. Absent from a runner too old to have been asked.
    #[serde(default)]
    pub negotiated: Option<u32>,
}

/// Consumers that ignore the body get identical behavior; consumers
/// that parse the JSON gain liveness observability.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    /// Runner alive.
    pub ok: bool,
    /// Runner semver (matches the smix-cli that shipped it).
    #[serde(default)]
    pub runner_version: String,
    /// Runner uptime in milliseconds.
    #[serde(default)]
    pub uptime_ms: u64,
    /// Epoch millis at which the runner's HTTP service began serving. A
    /// restart of the service inside the same process changes it. `None`
    /// from a runner that does not say.
    #[serde(default)]
    pub started_at_ms: Option<u64>,
    /// Epoch millis of the runner's most recent processed request
    /// (any route). 0 if the runner has served no requests yet.
    #[serde(default)]
    pub last_request_at_ms: u64,
    /// Currently-open session count.
    #[serde(default)]
    pub sessions_open: u32,
    /// Total `.activate()` calls issued since runner boot.
    #[serde(default)]
    pub activations_total: u64,
    /// SimRenderServer pid + alive flag observed by the runner's
    /// sim-health sensor. `alive = false` after
    /// `com.apple.display.captureservice` internal assertion trips.
    #[serde(default)]
    pub sim_render_server: HealthProcessInfo,
    /// xcodebuild test-host pid + alive flag + total restart count
    /// (auto-restart on `** TEST INTERRUPTED **`).
    #[serde(default)]
    pub xcodebuild_test_host: HealthTestHostInfo,
    /// The wire this runner speaks. Empty from a runner that predates the
    /// question — which means "unknown", not "none".
    #[serde(default)]
    pub wire_schema: WireSchemaInfo,
}

/// Pid + alive flag for a watched process. Additive to
/// [`HealthResponse`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthProcessInfo {
    /// True when the runner last observed the process alive.
    #[serde(default)]
    pub alive: bool,
    /// Last-known pid (0 if never observed).
    #[serde(default)]
    pub pid: u32,
}

/// xcodebuild test-host health with restart accounting.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthTestHostInfo {
    /// True when the runner-side supervisor last saw xcodebuild alive.
    #[serde(default)]
    pub alive: bool,
    /// Last-known pid (0 if unrecorded).
    #[serde(default)]
    pub pid: u32,
    /// Number of times the supervisor has restarted the test-host.
    #[serde(default)]
    pub restart_count: u32,
}
