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

/// Whether the runner says it checks an aimed-at element's frame before
/// a touch (`X-Smix-Aim: frame`).
pub(crate) fn aim_checks_frame(headers: &reqwest::header::HeaderMap) -> bool {
    headers
        .get("X-Smix-Aim")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|w| w.trim() == "frame"))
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
    fn a_runner_says_it_checks_the_aimed_frame_and_an_older_one_says_nothing() {
        let with = |v: Option<&str>| {
            let mut h = reqwest::header::HeaderMap::new();
            if let Some(v) = v {
                h.insert("X-Smix-Aim", v.parse().unwrap());
            }
            super::aim_checks_frame(&h)
        };
        assert!(with(Some("frame")));
        assert!(with(Some("point, frame")));
        assert!(!with(Some("point")));
        assert!(!with(None));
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
