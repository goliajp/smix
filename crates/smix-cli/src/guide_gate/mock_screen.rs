use super::*;
use smix_adapter_maestro::{Condition, ConditionPlatform, Shown, ShownBound, Span, Step};
use smix_driver::Platform;

/// A second frame beside [`ONE_PIXEL_PNG`]: the same pixel, white.
const WHITE_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// How many times a loop finds its condition holding before the screen
/// moves on.
const PASSES: usize = 2;

/// A screen that changes while an example runs, for the steps that ask
/// for a change: it is set for each step in turn, and moves on as that
/// step reads it.
#[derive(Default)]
pub struct MockScreen(Mutex<Scene>);

#[derive(Default)]
struct Scene {
    ios: bool,
    part: Option<Part>,
    playing: bool,
    /// The element a loop waits on, and whether the loop goes on while it
    /// is there.
    waited_on: Option<(String, bool)>,
    /// How often the loop's element was asked for.
    looks: usize,
    /// How many screenshots were taken.
    frames: usize,
}

/// The element a step asks how much of is showing: how much is at the first
/// look, and from the second on.
#[derive(Clone)]
struct Part {
    id: String,
    first: f64,
    then: f64,
}

impl MockScreen {
    /// The screen as `step`, one of the example's own, finds it.
    pub(super) fn set_for(&self, step: &Step) {
        let step = match step {
            Step::Optional(step) => step,
            _ => step,
        };
        for inner in within(step) {
            refuse_nested(inner);
        }
        let (stays, wait) = match step {
            Step::Stays(stays) => match &stays.condition {
                Condition::Shown(shown) => (Some(shown), None),
                Condition::Visible(_) | Condition::NotVisible(_) => (None, None),
            },
            Step::ExtendedWaitUntilShown(wait) => (None, Some(&wait.shown)),
            _ => (None, None),
        };
        let waited_on = match step {
            Step::Repeat(repeat) => repeat.while_.as_ref().and_then(|w| {
                assert!(
                    w.visible.is_none() || w.not_visible.is_none(),
                    "the mock screen moves one element of a loop, and this one waits on two: {w:?}"
                );
                let there = w.visible.as_ref().map(|s| (s, true));
                there.or(w.not_visible.as_ref().map(|s| (s, false)))
            }),
            _ => None,
        };
        *self.0.lock().expect("mock lock") = Scene {
            ios: only_for_android(step),
            // a wait has something to wait for; a `stays` has not
            part: stays
                .map(|shown| part(shown, false))
                .or(wait.map(|shown| part(shown, true))),
            playing: matches!(step, Step::AssertVideo(video) if video.playing),
            waited_on: waited_on.map(|(s, there)| (smix_sdk::describe_selector(s), there)),
            looks: 0,
            frames: 0,
        };
    }

    /// A loop that never asked this screen for its element made no pass, and
    /// its body would count as judged.
    pub(super) fn refuse_unentered(&self, step: &Step) {
        let on_a_condition = matches!(step, Step::Repeat(repeat)
            if repeat.while_.is_some() || repeat.while_expr.is_some());
        assert!(
            !on_a_condition || self.0.lock().expect("mock lock").looks > 0,
            "the mock screen made no pass of this loop, so its body is not judged: {step:?}"
        );
    }

    pub(super) fn platform(&self) -> Platform {
        match self.0.lock().expect("mock lock").ios {
            true => Platform::Ios,
            false => Platform::Android,
        }
    }

    /// Whether the element a loop waits on is there; `None` for any other.
    pub(super) fn has(&self, selector: &Selector) -> Option<bool> {
        let mut scene = self.0.lock().expect("mock lock");
        let (waited_on, there) = scene.waited_on.clone()?;
        if waited_on != smix_sdk::describe_selector(selector) {
            return None;
        }
        scene.looks += 1;
        Some((scene.looks <= PASSES) == there)
    }

    /// The id of the element partly on a screen `width` wide, and where
    /// its left edge is.
    pub(super) fn part(&self, width: f64) -> Option<(String, f64)> {
        let mut scene = self.0.lock().expect("mock lock");
        let part = scene.part.as_mut()?;
        let share = std::mem::replace(&mut part.first, part.then);
        Some((part.id.clone(), width - width * share))
    }

    pub(super) fn frame(&self) -> Vec<u8> {
        let mut scene = self.0.lock().expect("mock lock");
        scene.frames += 1;
        match scene.playing && scene.frames.is_multiple_of(2) {
            true => WHITE_PIXEL_PNG.to_vec(),
            false => ONE_PIXEL_PNG.to_vec(),
        }
    }
}

fn part(shown: &Shown, moves: bool) -> Part {
    let Selector::Id { id, .. } = &shown.selector else {
        panic!("the mock screen shows a part of an element named by its id only: {shown:?}");
    };
    let (met, missed) = match shown.bound {
        ShownBound::AtLeast(_) => (1.0, 0.0),
        ShownBound::Below(limit) => (limit / 2.0, 1.0),
    };
    Part {
        id: id.clone(),
        first: if moves { missed } else { met },
        then: met,
    }
}

/// A script for Android alone is skipped on iOS; where its condition
/// holds it fails, as the guide says: smix has no script runtime.
fn only_for_android(step: &Step) -> bool {
    matches!(step, Step::RunScript(script)
        if script.when.as_ref().and_then(|w| w.platform) == Some(ConditionPlatform::Android))
}

/// The steps written inside `step`.
fn within(step: &Step) -> &[Step] {
    match step {
        Step::Optional(step) => std::slice::from_ref(step),
        Step::UntilEffect(tap) => std::slice::from_ref(&tap.action),
        Step::Repeat(block) => &block.commands,
        Step::Retry(block) => &block.commands,
        Step::RunFlowInline(block) => &block.steps,
        Step::NeverVisible(watch) => &watch.during,
        Step::Stays(stays) => match &stays.span {
            Span::During(steps) => steps,
            Span::For(_) => &[],
        },
        _ => &[],
    }
}

/// The screen is set for an example's own steps. One that needs a screen
/// inside another would be judged against the outer step's.
fn refuse_nested(step: &Step) {
    let needs_its_own = only_for_android(step)
        || match step {
            Step::Stays(stays) => matches!(stays.condition, Condition::Shown(_)),
            Step::ExtendedWaitUntilShown(_) | Step::AssertVideo(_) => true,
            Step::Repeat(repeat) => repeat.while_.is_some() || repeat.while_expr.is_some(),
            // only an example's own block is run again without its condition
            Step::RunFlowInline(block) => block.when.is_some(),
            Step::RunFlowConditional(block) => block.when.is_some(),
            _ => false,
        };
    assert!(
        !needs_its_own,
        "the mock screen is not set for a step inside another: {step:?}"
    );
    for inner in within(step) {
        refuse_nested(inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(yaml: &str) -> Step {
        let flow = smix_adapter_maestro::parse_flow_yaml(&format!("appId: a\n---\n{yaml}"))
            .expect("a flow");
        flow.steps.into_iter().next().expect("a step")
    }

    #[test]
    fn a_wait_finds_its_element_short_of_the_bound_first() {
        let screen = MockScreen::default();
        let shown = "{ shown: { id: fab, below: 0.7 }, timeout: 900, optional: true }";
        screen.set_for(&step(&format!("- extendedWaitUntil: {shown}")));
        let edges: Vec<f64> = (0..3)
            .map(|_| screen.part(100.0).expect("shown").1)
            .collect();
        assert_eq!(edges, [0.0, 65.0, 65.0]);
    }

    #[test]
    fn a_screenshot_does_not_use_up_a_pass_of_a_loop() {
        let screen = MockScreen::default();
        screen.set_for(&step(
            "- repeat: { while: { visible: More }, commands: [back] }",
        ));
        let more = Selector::Text {
            text: smix_selector::Pattern::text("More"),
            modifiers: Default::default(),
        };
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(screen.has(&more));
            screen.frame();
        }
        assert_eq!(seen, [Some(true), Some(true), Some(false)]);
    }

    #[test]
    #[should_panic(expected = "not set for a step inside another")]
    fn a_step_that_needs_a_screen_inside_another_is_refused() {
        MockScreen::default().set_for(&step(
            "- retry: { maxRetries: 1, commands: [{ assertVideoPlaying: { id: player } }] }",
        ));
    }

    #[test]
    #[should_panic(expected = "not set for a step inside another")]
    fn a_condition_inside_another_step_is_refused() {
        MockScreen::default().set_for(&step(
            "- retry: { maxRetries: 1, commands: [{ runFlow: { when: { visible: A }, commands: [back] } }] }",
        ));
    }
}
