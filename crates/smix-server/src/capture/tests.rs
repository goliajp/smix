
use super::*;

#[test]
fn frame_target_tracks_wall_clock() {
    // 3.13s of wall time at 15fps → 46 frames (floor), not the 45 a
    // 3.00s media segment yields — the +1 is the drift compensation.
    assert_eq!(
        wall_locked_frame_target(Duration::from_millis(3130), 15),
        46
    );
    assert_eq!(wall_locked_frame_target(Duration::from_secs(60), 15), 900);
    assert_eq!(wall_locked_frame_target(Duration::ZERO, 15), 0);
}

#[test]
fn yuv420p_frame_bytes_handles_odd_dims() {
    assert_eq!(yuv420p_frame_bytes(4, 4), 24);
    // odd dims: chroma planes use ceil(w/2) x ceil(h/2)
    assert_eq!(yuv420p_frame_bytes(5, 3), 15 + 2 * (3 * 2));
}
