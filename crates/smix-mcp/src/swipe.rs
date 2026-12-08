//! What a `smix_swipe` call asks for, as the path the finger travels.

use smix_input::SwipeDirection;
use smix_sdk::ExpectationFailure;
use smix_sdk::tv_swipe::{SwipeEntry, swipe_failure_for};

/// A direction word the way an agent writes one, in any case.
pub fn direction_of(word: &str) -> Result<SwipeDirection, String> {
    word.to_ascii_lowercase()
        .parse()
        .map_err(|_| format!("unknown direction `{word}`; accepted: up, down, left, right"))
}

/// Where the finger goes down and where it lifts, as shares of the screen.
pub type Path = ((f64, f64), (f64, f64));

/// The two normalised points a swipe travels between: a direction's
/// finger path, or the pair the caller gave. A direction and a pair of
/// points are two different asks, and answering one when both arrived is
/// how a flow does something nobody wrote.
pub fn swipe_path(
    direction: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<Path, String> {
    match (direction, from, to) {
        (Some(word), None, None) => Ok(direction_of(word)?.finger_path()),
        (None, Some(from), Some(to)) => Ok((
            smix_selector::point_from_str(from).map_err(|why| format!("swipe_from: {why}"))?,
            smix_selector::point_from_str(to).map_err(|why| format!("swipe_to: {why}"))?,
        )),
        (None, None, None) => {
            Err("swipe needs either a direction or both swipe_from and swipe_to".to_string())
        }
        (None, _, _) => {
            Err("a coordinate swipe needs both ends: swipe_from and swipe_to".to_string())
        }
        (Some(_), _, _) => {
            Err("swipe takes a direction or a swipe_from/swipe_to pair, not both".to_string())
        }
    }
}

/// A swipe's failure as the tool reports it: an Apple TV's refusal names
/// the `smix_press_key` call to make instead.
pub fn swipe_refused(e: ExpectationFailure, from: (f64, f64), to: (f64, f64)) -> String {
    swipe_failure_for(e, SwipeEntry::Mcp, from, to).to_prompt()
}
