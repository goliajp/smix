//! A route the runner does not serve: the runner is older than the smix
//! asking, and the failure says so.

use crate::RunnerTransportError;

/// The Apple runner's server answers a path it does not serve with a bare
/// 404; the Android runner's with a 501 whose body names the route. An
/// answer a route itself gave carries that route's own body.
fn route_is_absent(status: u16, body: &str) -> bool {
    match status {
        404 => body.is_empty(),
        501 => body.contains(r#""error":"not_implemented""#),
        _ => false,
    }
}

/// What to do about `e` when it is a runner answering that it has no such
/// route; `None` for every other error.
pub(crate) fn hint(e: &RunnerTransportError) -> Option<String> {
    let RunnerTransportError::NonSuccessStatus {
        endpoint,
        status,
        body,
    } = e
    else {
        return None;
    };
    route_is_absent(*status, body).then(|| {
        format!(
            "this runner has no `{endpoint}` route, so it is older than this smix.              Bring up the runner this smix ships: `smix runner down --device <device>`,              then `smix runner up --device <device>`, and run the step again."
        )
    })
}
