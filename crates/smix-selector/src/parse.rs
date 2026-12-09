use crate::{CompiledPattern, Pattern, Role, quotes};
use smix_screen::A11yNode;

/// Read a point the way a person writes one: `"50%,80%"` or `"0.5,0.8"`.
///
/// The second vocabulary every surface has to share. It lives here for the
/// same reason [`role_from_name`] does, and it arrives here having already
/// cost what drift costs: `%` was stripped and the number divided by a
/// hundred either way, so `"0.5,0.8"` meant (0.005, 0.008) — a hundredth of
/// the point every guide says it is, landing a tap eight pixels from the
/// corner instead of in the middle of the screen. The test that covered it
/// asked whether the string parsed, and both forms parse; it never asked
/// what they parsed to.
///
/// So `%` decides the reading, and nothing else does. With it, the number is
/// a percentage. Without it, the number is already the fraction — which
/// makes a bare `"1"` mean the full width, not one percent of it. That is
/// the only reading under which the two written forms are the same point,
/// and being the same point is what the guides promise.
///
/// Pixels are refused rather than unimplemented: a flow written in device
/// pixels runs on one screen size, and portability is the whole reason a
/// coordinate escape hatch is allowed at all (§9 #3).
///
/// `Err` carries the sentence a reader should see. Each surface wraps it in
/// its own error type, because the field names differ and the reason does
/// not.
pub fn point_from_str(s: &str) -> Result<(f64, f64), String> {
    let parts: Vec<&str> = s.split(',').map(str::trim).collect();
    if parts.len() != 2 {
        return Err(format!("expected `X%,Y%`, got `{s}`"));
    }
    let mut out = [0.0_f64; 2];
    for (i, (raw, axis)) in parts.iter().zip(["x", "y"]).enumerate() {
        let is_percent = raw.ends_with('%');
        let n: f64 = raw
            .trim_end_matches('%')
            .parse()
            .map_err(|e| format!("{axis} is not a number ({e}): `{raw}`"))?;
        let v = if is_percent { n / 100.0 } else { n };
        if !(0.0..=1.0).contains(&v) {
            return Err(format!(
                "`{raw}` is {:.0}% of the viewport, which is off screen. \
                 point takes a fraction of the viewport, not pixels — \
                 `\"50%,80%\"` or `\"0.5,0.8\"`. Pixels are not accepted \
                 because a flow written in them runs on one screen size; \
                 divide by the viewport's width or height",
                v * 100.0
            ));
        }
        out[i] = v;
    }
    Ok((out[0], out[1]))
}

/// Read a role the way a person writes one.
///
/// Every surface a human or an agent types a role into — yaml, MCP — needs
/// the same vocabulary, or the surfaces drift and `role: heading` starts
/// working in one and failing in the other. So the vocabulary lives here,
/// next to `Role` itself, and each surface wraps it in its own error type.
///
/// Distinct from [`smix_screen::role_from_raw_type`], which reads the wire's
/// own `rawType` strings. This one reads what people write: case is ignored,
/// separators are ignored (`text_field`, `textField`, `TextField`), and the
/// aliases people reach for are accepted (`heading` → `StaticText`, since
/// iOS has no header element type and heading semantics land on static text
/// with a trait).
///
/// Returns `None` for anything not in the vocabulary; callers report it with
/// [`ROLE_NAMES`] so the writer sees what was on offer.
#[must_use]
pub fn role_from_name(name: &str) -> Option<Role> {
    let normalized: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    Some(match normalized.as_str() {
        "button" => Role::Button,
        "link" => Role::Link,
        "textfield" => Role::TextField,
        "securetextfield" => Role::SecureTextField,
        "searchfield" => Role::SearchField,
        "switch" => Role::Switch,
        "toggle" => Role::Toggle,
        "checkbox" => Role::CheckBox,
        "radio" | "radiobutton" => Role::Radio,
        "image" => Role::Image,
        "heading" | "statictext" => Role::StaticText,
        "tab" => Role::Tab,
        "tabbar" => Role::TabBar,
        "navigationbar" => Role::NavigationBar,
        "cell" => Role::Cell,
        "alert" => Role::Alert,
        "dialog" => Role::Dialog,
        "slider" => Role::Slider,
        "progressbar" | "progressindicator" => Role::ProgressBar,
        "picker" => Role::Picker,
        "menu" => Role::Menu,
        "menuitem" => Role::MenuItem,
        "scrollview" => Role::ScrollView,
        "segmentedcontrol" => Role::SegmentedControl,
        "table" => Role::Table,
        "collectionview" => Role::CollectionView,
        "webview" => Role::WebView,
        "keyboard" => Role::Keyboard,
        _ => return None,
    })
}

/// The role vocabulary, spelled the way docs spell it — for the "unknown
/// role" message every surface owes its writer.
pub const ROLE_NAMES: &str = "button, link, textField, secureTextField, searchField, switch, toggle, checkBox, radio, image, staticText (or heading), tab, tabBar, navigationBar, cell, alert, dialog, slider, progressBar, picker, menu, menuItem, scrollView, segmentedControl, table, collectionView, webView, keyboard";

// -------------------- match_text -----------------------------------------

/// Text matching against an [`A11yNode`].
///
/// Scans 6 candidate fields in priority order — `label`, `title`, `value`,
/// `placeholder_value`, `identifier`, `text`. The first five mirror the
/// fields maestro scans (`IOSDriver.kt:192-210`); `text` is smix's own
/// backward-compatible addition.
///
/// Case handling:
/// - `Pattern::Text("")` returns false (empty pattern matches nothing).
/// - `Pattern::Text("X")` does ASCII-case-insensitive strict equal
///   against each candidate — `eq_ignore_ascii_case`, chosen because RN
///   labels are ASCII-dominant.
/// - `Pattern::Regex {regex, flags}` compiles the regex; if `flags` lacks
///   `i`, injects it.
///
/// Regex compile errors short-circuit to `false` — a deliberate choice
/// to keep `match_text` infallible at the stone layer; the resolver
/// layer can wrap with explicit error reporting.
///
/// Pure / branch-only / one Vec scan — should be 5-50 ns text path, 50-200
/// ns regex path after compile-once amortization.
/// Hot-path match using a pre-compiled pattern. Use this inside any
/// resolver / DFS loop after calling [`Pattern::compile`] once.
///
/// Pure / branch-only / one Vec scan. Regex variant runs cached DFA, so
/// per-call cost is ~10-50 ns (vs ~17 μs for the compile-on-call
/// [`match_text`]).
#[must_use]
pub fn match_text_compiled(node: &A11yNode, pattern: &CompiledPattern) -> bool {
    let candidates: [Option<&str>; 6] = [
        node.label.as_deref(),
        node.title.as_deref(),
        node.value.as_deref(),
        node.placeholder_value.as_deref(),
        node.identifier.as_deref(),
        node.text.as_deref(),
    ];
    candidates
        .iter()
        .flatten()
        .any(|said| text_is(said, pattern))
}

/// Whether one string an element carries is what `pattern` asks for: the
/// comparison [`match_text_compiled`] makes of each of a node's six.
#[must_use]
pub fn text_is(said: &str, pattern: &CompiledPattern) -> bool {
    // The pattern was folded when it was compiled; see `quotes`.
    let said = quotes::fold(said);
    match pattern {
        CompiledPattern::Text(p) => !p.is_empty() && said.eq_ignore_ascii_case(p),
        CompiledPattern::Regex(re) => re.is_match(&said),
    }
}

/// Match a [`Pattern`] against the six text-bearing fields of a node
/// (`label`, `title`, `value`, `placeholderValue`, `identifier`, `text`)
/// — OR semantics, case-insensitive. SDK convenience wrapper that
/// compiles the pattern on every call; for hot loops prefer
/// [`Pattern::compile`] once + [`match_text_compiled`] per node.
#[must_use]
pub fn match_text(node: &A11yNode, pattern: &Pattern) -> bool {
    pattern
        .compile()
        .is_ok_and(|compiled| match_text_compiled(node, &compiled))
}
