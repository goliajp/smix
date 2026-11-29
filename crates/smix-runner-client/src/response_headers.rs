//! What a runner says in its response headers besides the answer: the
//! simulator's health, and what each stage of the request took.
/// The stages a runner timed for one request (`X-Smix-Stages:
/// aim=12 touch=40 idle=498`), into this process's `SMIX_TIMING` report.
pub(crate) fn record_stages(endpoint: &str, headers: &reqwest::header::HeaderMap) {
    if !smix_timing::enabled() {
        return;
    }
    let Some(stages) = headers.get("X-Smix-Stages").and_then(|v| v.to_str().ok()) else {
        return;
    };
    smix_timing::sequence_ending_now(|| {
        parse(stages)
            .map(|(name, ms)| {
                (
                    format!("runner {endpoint} {name}"),
                    std::time::Duration::from_millis(ms),
                )
            })
            .collect()
    });
}

/// The simulator's health from `X-Sim-Health`, as the session's state
/// byte (0 healthy, 1 degraded, 2 cycling, 3 dead); `None` when absent or
/// unknown, which leaves the state as it was.
pub(crate) fn sim_health(headers: &reqwest::header::HeaderMap) -> Option<u8> {
    use smix_runner_wire::SimHealthWireState as S;
    let value = headers.get("X-Sim-Health")?.to_str().ok()?;
    match S::from_header(value)? {
        S::Healthy => Some(0),
        S::Degraded => Some(1),
        S::Cycling => Some(2),
        S::Dead => Some(3),
        _ => None,
    }
}

/// What a runner says it checks itself the moment before a touch
/// (`X-Smix-Aim: frame, space`), so the host need not ask first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AimChecks(u8);

impl AimChecks {
    const FRAME: u8 = 1;
    const SPACE: u8 = 2;

    /// It refuses a touch aimed at an element that is not where the host
    /// saw it, which stands in for a second reading of the tree.
    #[must_use]
    pub fn frame(self) -> bool {
        self.0 & Self::FRAME != 0
    }

    /// It refuses a touch whose point would be read in another space than
    /// the tree's, which stands in for asking `/coordinate-space` first.
    #[must_use]
    pub fn space(self) -> bool {
        self.0 & Self::SPACE != 0
    }

    pub(crate) fn bits(self) -> u8 {
        self.0
    }

    pub(crate) fn from_bits(bits: u8) -> Self {
        Self(bits)
    }
}

/// What the runner says it checks before a touch, from `X-Smix-Aim`.
pub(crate) fn aim_checks(headers: &reqwest::header::HeaderMap) -> AimChecks {
    let said = headers
        .get("X-Smix-Aim")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    AimChecks(said.split(',').fold(0, |bits, w| match w.trim() {
        "frame" => bits | AimChecks::FRAME,
        "space" => bits | AimChecks::SPACE,
        _ => bits,
    }))
}

/// `name=ms` pairs, a pair that does not parse left out.
fn parse(stages: &str) -> impl Iterator<Item = (&str, u64)> {
    stages
        .split_whitespace()
        .filter_map(|s| s.split_once('='))
        .filter_map(|(n, ms)| Some((n, ms.parse().ok()?)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_health_the_runner_names_has_its_own_state_and_others_change_nothing() {
        let with = |v: &str| {
            let mut h = reqwest::header::HeaderMap::new();
            h.insert("X-Sim-Health", v.parse().unwrap());
            super::sim_health(&h)
        };
        let states: Vec<_> = ["healthy", "degraded", "cycling", "dead"].map(with).into();
        assert_eq!(states, [Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!(with("sparkling"), None);
        assert_eq!(super::sim_health(&reqwest::header::HeaderMap::new()), None);
    }

    #[test]
    fn a_runner_says_what_it_checks_and_an_older_one_says_nothing() {
        let with = |v: Option<&str>| {
            let mut h = reqwest::header::HeaderMap::new();
            if let Some(v) = v {
                h.insert("X-Smix-Aim", v.parse().unwrap());
            }
            let c = super::aim_checks(&h);
            (c.frame(), c.space())
        };
        assert_eq!(with(Some("frame")), (true, false));
        assert_eq!(with(Some("frame, space")), (true, true));
        assert_eq!(with(Some("point")), (false, false));
        assert_eq!(with(None), (false, false));
    }

    #[test]
    fn a_runners_stages_are_read_and_a_malformed_one_is_left_out() {
        let mut h = reqwest::header::HeaderMap::new();
        h.insert(
            "X-Smix-Stages",
            "aim=12 touch=40 bad idle=x".parse().unwrap(),
        );
        let parsed: Vec<_> =
            super::parse(h.get("X-Smix-Stages").unwrap().to_str().unwrap()).collect();
        assert_eq!(parsed, [("aim", 12), ("touch", 40)]);
    }
}
