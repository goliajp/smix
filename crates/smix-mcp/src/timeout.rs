//! Selector slots, defaults, and point rules for each tool that takes a selector.

use crate::point_of;
use rmcp::ErrorData as McpError;
use smix_driver::{DEFAULT_SCROLL_TIMEOUT, TargetLook, chain};
use smix_sdk::Selector;
use std::time::Duration;

const POINT: &str = "a point is touched where it is, so there is nothing to look for; timeoutMs takes a selector that names an element";
const DIFFERENT: &str = "a drag has one bound for finding both ends; give timeoutMs on from or on to, or the same value on both";

#[derive(Clone, Copy)]
enum Unsaid {
    Target,
    Scroll,
}

#[derive(Clone, Copy)]
enum Points {
    RefusedWithABound,
    RefusedByTheTool,
}

/// A tool that honours a caller's bound.
pub struct Honouring {
    /// The tool name advertised over MCP.
    pub tool: &'static str,
    /// Selector slots, where the empty string names the root.
    pub slots: &'static [&'static str],
    unsaid: Unsaid,
    points: Points,
}

/// A tool that refuses a caller's bound.
pub struct Refusing {
    /// The tool name advertised over MCP.
    pub tool: &'static str,
    /// Selector slots, where the empty string names the root.
    pub slots: &'static [&'static str],
    /// The tool that can take the same bound.
    pub instead: &'static Honouring,
    /// What the refusal says.
    pub sentence: &'static str,
}

/// One tool's bound rule.
pub enum Row {
    /// The tool takes a bound.
    Honours(&'static Honouring),
    /// The tool names a tool that can take the bound.
    Refuses(&'static Refusing),
}

const fn target(tool: &'static str, slots: &'static [&'static str], points: Points) -> Honouring {
    Honouring {
        tool,
        slots,
        unsaid: Unsaid::Target,
        points,
    }
}

/// The bound for a tap.
pub const TAP: Honouring = target("smix_tap", &[""], Points::RefusedWithABound);
/// The bound for the tap before a frame.
pub const TAP_THEN_SCREENSHOT: Honouring =
    target("smix_tap_then_screenshot", &[""], Points::RefusedByTheTool);
/// The bound for finding something visible.
pub const ASSERT_VISIBLE: Honouring =
    target("smix_assert_visible", &[""], Points::RefusedByTheTool);
/// The bound for waiting until something is no longer visible.
pub const ASSERT_NOT_VISIBLE: Honouring =
    target("smix_assert_not_visible", &[""], Points::RefusedByTheTool);
/// The bound for looking and scrolling together.
pub const SCROLL: Honouring = Honouring {
    tool: "smix_scroll",
    slots: &["target"],
    unsaid: Unsaid::Scroll,
    points: Points::RefusedByTheTool,
};
/// The bound for finding what to double tap.
pub const DOUBLE_TAP: Honouring = target("smix_double_tap", &[""], Points::RefusedWithABound);
/// The bound for finding what to press.
pub const LONG_PRESS: Honouring = target("smix_long_press", &["target"], Points::RefusedWithABound);
/// One bound for finding both ends of a drag.
pub const DRAG: Honouring = target("smix_drag", &["from", "to"], Points::RefusedWithABound);
/// The bound for finding the field to fill.
pub const FILL: Honouring = target("smix_fill", &["target"], Points::RefusedByTheTool);
/// Finding what is on screen now takes no bound.
pub const FIND: Refusing = Refusing {
    tool: "smix_find",
    slots: &[""],
    instead: &ASSERT_VISIBLE,
    sentence: "smix_find looks once and takes no timeoutMs; to wait for an element use smix_assert_visible with timeoutMs",
};

/// Every MCP tool that takes a selector, sorted by tool name.
pub const TABLE: [Row; 10] = [
    Row::Honours(&ASSERT_NOT_VISIBLE),
    Row::Honours(&ASSERT_VISIBLE),
    Row::Honours(&DOUBLE_TAP),
    Row::Honours(&DRAG),
    Row::Honours(&FILL),
    Row::Refuses(&FIND),
    Row::Honours(&LONG_PRESS),
    Row::Honours(&SCROLL),
    Row::Honours(&TAP),
    Row::Honours(&TAP_THEN_SCREENSHOT),
];

/// The duration agreed with the caller, including whether the caller supplied it.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    bound: Duration,
    said: bool,
}

impl Look {
    /// How long to look. Zero means one look.
    pub fn bound(self) -> Duration {
        self.bound
    }

    /// Whether the caller supplied a bound.
    pub fn said(self) -> bool {
        self.said
    }
}

impl Honouring {
    /// The default for a named element.
    pub fn usual(&self) -> Duration {
        match self.unsaid {
            Unsaid::Target => TargetLook::usual(),
            Unsaid::Scroll => DEFAULT_SCROLL_TIMEOUT,
        }
    }

    /// Append the default to the advertised tool description.
    pub fn describe(&self, description: &str) -> String {
        let secs = self.usual().as_secs();
        format!("{description} The default bound is {secs} s; set timeoutMs to choose it.")
    }

    /// Validate a caller's bound or use the default for the selector.
    pub fn bound(&self, given: Option<u64>, selector: &Selector) -> Result<Look, McpError> {
        self.choose(given, point_of(selector).is_some(), || {
            self.unsaid_for(selector)
        })
    }

    /// Find the single bound for both ends of a drag.
    pub fn bound_of_two(
        &self,
        from: (Option<u64>, &Selector),
        to: (Option<u64>, &Selector),
    ) -> Result<Look, McpError> {
        if let (Some(a), Some(b)) = (from.0, to.0)
            && a != b
        {
            return Err(McpError::invalid_params(DIFFERENT, None));
        }
        self.choose(
            from.0.or(to.0),
            point_of(from.1).is_some() && point_of(to.1).is_some(),
            || self.unsaid_for(from.1).max(self.unsaid_for(to.1)),
        )
    }

    fn choose(
        &self,
        given: Option<u64>,
        only_points: bool,
        default: impl FnOnce() -> Duration,
    ) -> Result<Look, McpError> {
        if given.is_some() && only_points && matches!(self.points, Points::RefusedWithABound) {
            return Err(McpError::invalid_params(POINT, None));
        }
        Ok(Look {
            bound: given.map_or_else(default, Duration::from_millis),
            said: given.is_some(),
        })
    }

    fn unsaid_for(&self, selector: &Selector) -> Duration {
        match self.unsaid {
            Unsaid::Scroll => DEFAULT_SCROLL_TIMEOUT,
            Unsaid::Target if matches!(selector, Selector::Fallback { .. }) => chain::usual(),
            Unsaid::Target => {
                TargetLook::of(selector).map_or(Duration::ZERO, TargetLook::default_bound)
            }
        }
    }
}

impl Refusing {
    /// Refuse a supplied bound before binding an app.
    pub fn refused(&self, given: Option<u64>) -> Result<(), McpError> {
        match given {
            Some(_) => Err(McpError::invalid_params(self.sentence, None)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_bound_follows_the_target_row_and_distinguishes_zero_from_unsaid() {
        let id = smix_sdk::id("a");
        let ocr = Selector::OcrText {
            ocr_text: "a".into(),
            locales: Vec::new(),
            modifiers: smix_selector::Modifiers::default(),
        };
        let point = Selector::Point { nx: 0.5, ny: 0.5 };
        let chain = Selector::Fallback {
            fallback: vec![id.clone(), id.clone()],
        };
        let point_chain = Selector::Fallback {
            fallback: vec![id.clone(), point.clone()],
        };
        let accepted = [
            (&TAP, None, &id, TargetLook::Tree.default_bound()),
            (&TAP, None, &ocr, TargetLook::Ocr.default_bound()),
            (&TAP, None, &chain, chain::usual()),
            (&SCROLL, None, &id, DEFAULT_SCROLL_TIMEOUT),
            (&TAP, Some(0), &id, Duration::ZERO),
            (&TAP, Some(1500), &id, Duration::from_millis(1500)),
            (&TAP, None, &point, Duration::ZERO),
            (&LONG_PRESS, None, &point, Duration::ZERO),
            (&TAP, Some(1500), &point_chain, Duration::from_millis(1500)),
            (&TAP, Some(0), &point_chain, Duration::ZERO),
        ];
        for (row, given, sel, expected) in accepted {
            let look = row.bound(given, sel).expect("accepted bound");
            assert_eq!(look.bound(), expected, "{}: {sel:?}", row.tool);
            assert_eq!(look.said(), given.is_some());
        }
        let refused = [&TAP, &DOUBLE_TAP, &LONG_PRESS];
        for row in refused {
            let error = row.bound(Some(1), &point).expect_err("a single point");
            assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
            assert_eq!(error.message, POINT);
        }
        assert_eq!(accepted.len() + refused.len(), 13);
        assert_eq!(
            TABLE
                .iter()
                .filter(|row| matches!(row, Row::Honours(_)))
                .count(),
            9
        );
        assert_eq!(
            TABLE
                .iter()
                .filter(|row| matches!(row, Row::Refuses(_)))
                .count(),
            1
        );
    }

    #[test]
    fn a_drag_has_one_bound_for_its_named_ends() {
        let id = smix_sdk::id("a");
        let point = Selector::Point { nx: 0.5, ny: 0.5 };
        for (from, to, expected) in [
            ((Some(5), &id), (None, &id), 5),
            ((None, &id), (Some(7), &id), 7),
            ((Some(5), &id), (Some(5), &id), 5),
            ((Some(5), &point), (None, &id), 5),
        ] {
            let look = DRAG.bound_of_two(from, to).expect("one bound");
            assert_eq!(look.bound(), Duration::from_millis(expected));
            assert!(look.said());
        }
        let conflict = DRAG
            .bound_of_two((Some(5), &id), (Some(7), &id))
            .unwrap_err();
        assert_eq!(conflict.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert_eq!(conflict.message, DIFFERENT);

        let no_target = DRAG
            .bound_of_two((Some(5), &point), (None, &point))
            .unwrap_err();
        assert_eq!(no_target.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert_eq!(no_target.message, POINT);
        let no_bound = DRAG.bound_of_two((None, &point), (None, &point)).unwrap();
        assert_eq!(no_bound.bound(), Duration::ZERO);
        assert!(!no_bound.said());
    }

    #[test]
    fn a_refusal_names_an_honouring_tool() {
        assert!(FIND.refused(None).is_ok());
        let error = FIND.refused(Some(0)).expect_err("refusal");
        assert!(error.message.contains(FIND.tool));
        assert!(error.message.contains(FIND.instead.tool));
    }
}
