use super::*;

/// The list is a claim about how much of the corpus this gate really
/// judges, so it has to stay small enough to be worth having.
///
/// Three today: settings to change and put back on a real device, and two
/// pictures a vision model is asked about.
#[test]
fn the_unjudged_list_is_three_examples() {
    assert_eq!(KNOWN_BROKEN.len(), 3);
}

/// Every yaml example in the guides must reach the device.
///
/// "Reach" is the whole claim: with a mock that says yes, and a screen
/// that changes where a step waits for a change, the way to fail is for
/// the runtime itself to refuse — an
/// unsupported verb, a step shape the parser takes and the runtime does
/// not, a fixture path that does not exist. That is exactly the class
/// the parse gate cannot see, because a block that parses can still
/// have nowhere to go.
#[test]
fn every_yaml_example_reaches_a_route() {
    let mut judged = 0usize;
    let mut broken: Vec<String> = Vec::new();
    let mut fixed: Vec<String> = Vec::new();
    for (page, blocks) in guide_blocks() {
        let page = page.as_str();
        for (i, block) in blocks.iter().enumerate() {
            if !looks_like_a_flow(block) {
                continue;
            }
            judged += 1;
            let listed = known_broken(page, i + 1);
            match (run_example(page, block), listed) {
                (Verdict::Refused(why), None) => {
                    broken.push(format!("{page} block #{}: {why}\n{block}", i + 1))
                }
                (Verdict::Reached(_), Some(why)) => fixed.push(format!(
                    "{page} block #{} now reaches a route — drop its \
                     KNOWN_BROKEN entry:\n  {why}",
                    i + 1
                )),
                _ => {}
            }
        }
    }
    assert!(
        fixed.is_empty(),
        "{} listed-as-broken examples work now:\n\n{}",
        fixed.len(),
        fixed.join("\n\n")
    );
    // 69 today. The floor is close under it rather than comfortably
    // below: a floor with slack in it is a floor that would not have
    // noticed the extraction quietly losing a page.
    assert!(
        judged >= 65,
        "only {judged} flow examples extracted from the guides — the \
         extraction stopped matching and this would pass by knowing \
         nothing"
    );
    assert!(
        broken.is_empty(),
        "{} documented examples do not reach a route:\n\n{}",
        broken.len(),
        broken.join("\n\n")
    );
}

/// Every tap a guide documents must survive the driver's boundary rule.
///
/// The mock is not the driver, so reaching a call proves nothing about
/// whether the real one would take it. This re-judges each recorded
/// selector through the guard the driver actually applies — by calling
/// it, not by restating it. Restating is how the actions guide came to
/// print `dispatch: daemonProxy` with an `id` for as long as it did:
/// the prose said one thing and the function said another, and nothing
/// asked them the same question.
#[test]
fn every_documented_tap_is_admissible_at_the_driver_boundary() {
    let mut checked = 0usize;
    let mut refused: Vec<String> = Vec::new();
    for (page, blocks) in guide_blocks() {
        let page = page.as_str();
        for (i, block) in blocks.iter().enumerate() {
            if !looks_like_a_flow(block) {
                continue;
            }
            let Verdict::Reached(calls) = run_example(page, block) else {
                continue;
            };
            for call in calls {
                let (selector, route) = match &call {
                    MockCall::TapWithMode(s, _) => (s, "/tap"),
                    // The default tap, double-tap and long-press resolve
                    // host-side against the full tree; no runner-side
                    // form applies to them.
                    MockCall::Tap(_)
                    | MockCall::DoubleTap(_)
                    | MockCall::LongPress(_)
                    | MockCall::TapXcui(_)
                    | MockCall::Launch(_) => continue,
                };
                checked += 1;
                if let Err(e) = smix_driver::require_runner_resolvable_selector(selector, route) {
                    refused.push(format!(
                        "{page} block #{}: {}\n  → {}",
                        i + 1,
                        call.describe(),
                        e.message
                    ));
                }
            }
        }
    }
    assert!(
        checked > 0,
        "no runner-side tap reached the boundary check — either the \
         guides stopped showing one or the recording stopped working, \
         and this would pass by knowing nothing"
    );
    assert!(
        refused.is_empty(),
        "{} documented taps the driver refuses on every call:\n\n{}",
        refused.len(),
        refused.join("\n\n")
    );
}

/// The negative control: does the judge actually judge?
///
/// A gate written after the thing it guards tends to come out the
/// shape of what already passes. This feeds it an example in exactly
/// the form the guides use — well-formed yaml, real verb, parses
/// cleanly — carrying a selector the driver refuses, and requires both
/// arms to notice. If either stops noticing, the corpus runs are
/// meaningless and this says so.
#[test]
fn the_gate_catches_a_documented_example_the_driver_would_refuse() {
    // A regex pattern: resolvable host-side, and deliberately not on
    // the runner-side routes, which have no pattern semantics.
    //
    // An alternation, because `|` is the only character that actually
    // promotes a string to a pattern. 03-selectors says "auto-detected
    // if string contains regex meta chars" and shows `^Help$` and
    // `Row #[0-9]+`; both of those come out of the parser as literals
    // and match by string equality, which is its own finding and not
    // this test's subject.
    let block = "- tapOn:\n    text: \"Sign In|Log In\"\n    dispatch: daemonProxy\n";
    let Verdict::Reached(calls) = run_example("synthetic", block) else {
        panic!("the injected example did not even reach a route — it was meant to reach one");
    };
    let taps: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            MockCall::TapWithMode(s, _) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(
        taps.len(),
        1,
        "expected one runner-side tap from the injected example, got {calls:?}"
    );
    assert!(
        smix_driver::require_runner_resolvable_selector(taps[0], "/tap").is_err(),
        "the boundary check admitted a regex on a runner-side route — \
         the corpus arm is no longer judging anything"
    );
}

// --------------------------------------------------------------------
// Probes — one per claim a guide makes that the two arms above cannot judge.
//
// The two arms above judge every example the same way. A probe asks a
// question about one specific claim a guide makes, in the terms that
// claim is written in.
// --------------------------------------------------------------------

/// Find the block a probe is about by a string it contains, so that
/// re-ordering a page does not silently point a probe at a different
/// example.
pub(super) fn block_containing(page: &str, needle: &str) -> String {
    guide_blocks()
        .remove(page)
        .unwrap_or_else(|| panic!("{page} is not in the corpus"))
        .into_iter()
        .find(|b| b.contains(needle))
        .unwrap_or_else(|| panic!("{page} no longer prints a block containing {needle:?}"))
}

/// The mock answers `when:` one way; what stands under it is judged both
/// ways.
#[test]
fn a_step_under_a_condition_that_is_false_is_judged() {
    let gated = "when: { true: \"${output.never == 'yes'}\" }";
    let inline = format!("- runFlow: {{ {gated}, commands: [tapOn: Skip] }}");
    let Verdict::Reached(calls) = run_example("page", &inline) else {
        panic!("the example runs");
    };
    let taps = calls.iter().filter(|c| matches!(c, MockCall::Tap(_)));
    assert_eq!(taps.count(), 1);
    let file = format!("- runFlow: {{ {gated}, file: ../subflows/not-there.yaml }}");
    let Verdict::Refused(why) = run_example("page", &file) else {
        panic!("the file is not there");
    };
    assert!(why.contains("not-there.yaml"), "{why}");
}

#[test]
fn a_loop_the_mock_never_enters_is_refused() {
    for condition in [
        "{ platform: iOS, visible: A }",
        "{ notVisible: { ocrText: A } }",
        "{ notVisible: { fallback: [{ id: a }, { text: A }] } }",
        "\"${output.never == 'yes'}\"",
    ] {
        let block = format!("- repeat: {{ while: {condition}, commands: [back] }}");
        let ran = std::panic::catch_unwind(|| run_example("page", &block));
        let said = ran.expect_err(condition);
        let said = said.downcast_ref::<String>().expect("a sentence");
        assert!(
            said.contains("made no pass of this loop"),
            "{condition}: {said}"
        );
    }
}
