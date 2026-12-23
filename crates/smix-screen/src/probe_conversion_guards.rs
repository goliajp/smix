use super::probe_tree_to_a11y;

/// The payload a row clipped by the screen edge produces.
///
/// Two rectangles, because the host asks two things of them: where
/// the row is — which is what "how much of it could be seen" divides
/// by — and how much of it shows. Answer both with the clipped one
/// and that division is one over one, so every row showing a sliver
/// reads as wholly visible and the scroll stops with the tap target
/// off screen.
fn clipped_row() -> String {
    r#"{"screen":[1080,2400],"roots":[{"id":1,"testTag":"list",
            "bounds":[0,0,1080,2400],"visibleBounds":[0,0,1080,2400],
            "visible":true,"enabled":true,"children":[
              {"id":2,"testTag":"scroll_row_9","text":"row 9",
               "bounds":[0,2112,1080,2387],"visibleBounds":[0,2112,1080,2400],
               "visible":true,"enabled":true,"children":[]}]}]}"#
        .to_string()
}

#[test]
fn a_clipped_node_reports_the_rectangle_it_occupies_and_the_part_that_shows() {
    let root = probe_tree_to_a11y(&clipped_row()).expect("a tree");
    let row = &root.children[0].children[0];
    assert_eq!(
        row.bounds.h, 275.0,
        "the row's own height, not the part of it on screen"
    );
    let seen = row
        .visible_bounds
        .expect("how much of it shows is its own answer");
    assert_eq!(seen.h, 288.0, "clipped at the screen edge");
}

#[test]
fn a_probe_that_does_not_send_the_second_rectangle_has_none_invented_for_it() {
    // Absence is not "all of it shows". A probe built before this
    // field cannot be asked the question, and a reader has to be
    // able to tell that apart from a measurement.
    let payload = r#"[{"id":1,"testTag":"a","bounds":[0,0,100,40],
            "visible":true,"enabled":true,"children":[]}]"#;
    let root = probe_tree_to_a11y(payload).expect("a tree");
    assert!(root.children[0].visible_bounds.is_none());
}

#[test]
fn an_empty_payload_is_not_a_tree() {
    // The probe answers `[]` for a moment after the app restarts: its
    // process is new and no Compose root has registered yet. Returning
    // an empty tree there let it SHADOW the accessibility tree, and a
    // fill that had always worked reported ELEMENT_NOT_FOUND against a
    // field plainly on screen.
    //
    // That is the silent downgrade §9 #1 forbids, written by the same
    // hand that wrote the rule. "Nothing to say yet" has to be absence,
    // so the caller falls back to the reader that does have something.
    assert!(probe_tree_to_a11y("[]").is_none());
}

#[test]
fn a_payload_whose_roots_carry_nothing_is_not_a_tree_either() {
    // A root with no identifiers anywhere is the same situation one
    // frame later: registered, not yet composed. Shadowing on that is
    // the same defect with a bigger payload.
    let empty_roots = r#"[{"id":1,"bounds":[0,0,100,100],"focused":false,
            "enabled":true,"actions":[],"children":[]}]"#;
    assert!(probe_tree_to_a11y(empty_roots).is_none());
}

#[test]
fn a_payload_with_something_in_it_converts() {
    // The paired half: a rule that refused everything would also make
    // both tests above pass.
    let real = r#"[{"id":1,"bounds":[0,0,100,100],"focused":false,
            "enabled":true,"actions":[],"children":[
              {"id":2,"testTag":"a","bounds":[0,0,10,10],"focused":false,
               "enabled":true,"actions":[],"children":[]}]}]"#;
    assert!(probe_tree_to_a11y(real).is_some());
}

#[test]
fn a_roots_window_frame_is_read_and_its_absence_kept() {
    // a Compose root below an app bar, in a window at rest at the left edge
    let payload = r#"{"screen":[1080,2400],"roots":[{"id":1,
            "bounds":[0,132,1080,2337],"windowFrame":[0,0,1080,2400],
            "visible":true,"enabled":true,"children":[
              {"id":2,"testTag":"a","bounds":[0,1741,1080,1859],
               "visible":true,"enabled":true,"children":[]}]}]}"#;
    let root = probe_tree_to_a11y(payload).expect("a tree");
    let frame = root.children[0].window_frame.expect("the window's frame");
    assert_eq!(
        (frame.x, frame.y, frame.w, frame.h),
        (0.0, 0.0, 1080.0, 2400.0)
    );
    assert_eq!(root.children[0].children[0].window_frame, None);
    assert_eq!(root.window_frame, None);
    // a probe older than the field says nothing, and nothing is invented
    let old = payload.replace(r#""windowFrame":[0,0,1080,2400],"#, "");
    let root = probe_tree_to_a11y(&old).expect("a tree");
    assert_eq!(root.children[0].window_frame, None);
}
