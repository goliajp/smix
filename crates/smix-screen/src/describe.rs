#[cfg(doc)]
use crate::is_visible_enough;
use crate::{A11yNode, Rect, Role, WindowInfo, WindowKind, collect_visible_summaries_with, masked};
use serde::{Deserialize, Serialize};

/// Element summary — projected view of an [`A11yNode`] used in
/// AI-readable failure prompts and `driver.describe()` output.
///
/// `role` is `Some(Role)` for known XCUIElement types, `None` otherwise
/// (serde serializes `None` as null and omits via `skip_serializing_if`;
/// readers must accept both shapes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementSummary {
    /// Semantic role (None when the underlying XCUIElement type doesn't map).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// Primary display name (label → title → text → value → placeholder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Accessibility identifier (`node.identifier`), if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Visible text, only when distinct from `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Geometric bounds in logical points.
    pub bounds: Rect,
    /// Whether the element is currently enabled (interactable).
    pub enabled: bool,
}

/// Aggregate screen description. `elements` is a DFS-collected ordered
/// list of the visible+enabled [`ElementSummary`] entries a reader could
/// name (anonymous layout containers are skipped); `screenshot` is an
/// optional base64 PNG.
///
/// `frontApp` and `capturedAt` are filled at capture. Only `summary` is
/// caller-populated. This comment used to call all three of them that,
/// which is how two fields stayed unconditionally empty while a CLI
/// help string promised a title and a status bar.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenDescription {
    /// What the tree it was taken from did not read ([`crate::unread_note`]):
    /// when set, an element missing from `elements` may still be on screen.
    /// First, so a reader meets it before the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<String>,
    /// Optional base64-encoded PNG screenshot of the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
    /// Nameable visible+enabled elements in DFS pre-order.
    pub elements: Vec<ElementSummary>,
    /// Bundle id of the app this description was taken from, read from
    /// the a11y tree root's identifier.
    ///
    /// Deliberately not called "frontmost": the runner reports the app
    /// it resolved for the request, which is what a caller can act on.
    /// `None` when the root carried no identifier — distinct from an
    /// empty string, which would claim knowledge of an empty answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_app: Option<String>,
    /// Free-form one-line summary. The caller writes this; nothing in
    /// smix produces it.
    pub summary: String,
    /// Wall-clock capture timestamp (Unix epoch milliseconds).
    pub captured_at: f64,
}

/// Collect up to `limit` visible+enabled nodes a reader could name (DFS
/// pre-order), projecting each via [`summarize_node`]. Default limit = 1000.
///
/// Anonymous layout scaffolding is skipped: a node with no role, name,
/// id or text is left out, because it cannot be recognized or acted on.
///
/// "Visible" here means what the resolver means by it: Apple's flag *and*
/// [`is_visible_enough`]. Filtering on the flag alone let a node with zero
/// bounds be listed as visible in the same failure message that said the
/// selector matching it was not visible — one message, two definitions,
/// and the reader left to guess which one the tool believed.
#[must_use]
pub fn collect_visible_summaries(tree: &A11yNode, limit: usize) -> Vec<ElementSummary> {
    collect_visible_summaries_with(tree, limit, false)
}

/// Is this the software keyboard?
///
/// Apple's own element type (19), not a guess from the label — the
/// keys under it are type 20. Nothing else in a tree is typed this way.
#[must_use]
pub fn is_keyboard(n: &A11yNode) -> bool {
    n.raw_type == "keyboard" || matches!(n.role, Some(Role::Keyboard))
}

/// Count every node in this subtree, the node itself included.
#[must_use]
pub fn subtree_len(n: &A11yNode) -> usize {
    1 + n.children.iter().map(subtree_len).sum::<usize>()
}

/// Where a window sorts when a reader has to pick what to show first:
/// the app that holds the focus, then other apps, then the keyboard, then
/// system chrome. A subtree that is not a window keeps its place after
/// the windows — a tree with no window information is left as it came.
fn window_rank(n: &A11yNode) -> u8 {
    match &n.window {
        Some(WindowInfo {
            kind: WindowKind::Application,
            focused: true,
            ..
        }) => 0,
        Some(WindowInfo {
            kind: WindowKind::Application,
            ..
        }) => 1,
        Some(WindowInfo {
            kind: WindowKind::InputMethod,
            ..
        }) => 2,
        Some(WindowInfo {
            kind: WindowKind::System,
            ..
        }) => 3,
        Some(WindowInfo {
            kind: WindowKind::Other,
            ..
        }) => 4,
        None => 5,
    }
}

pub(super) fn in_window_order(children: &[A11yNode]) -> Vec<&A11yNode> {
    let mut v: Vec<&A11yNode> = children.iter().collect();
    // Stable: equal ranks keep the order the reader gave.
    v.sort_by_key(|n| window_rank(n));
    v
}

/// Whether a summary tells a reader anything.
///
/// A node with no role, name, id, or text renders as the bare word "unknown"
/// — it cannot be recognized or acted on. Real app trees are mostly these:
/// on a stock Settings screen, 120 of 166 visible nodes are anonymous
/// layout scaffolding, and they sit at the top in DFS order. A failure
/// showing its ten "visible elements" would spend nine of them on
/// `Application → Window → other → other …` and tell the reader nothing,
/// which defeats the point of putting the screen in the failure at all.
pub(super) fn has_identity(s: &ElementSummary) -> bool {
    s.role.is_some() || s.name.is_some() || s.id.is_some() || s.text.is_some()
}

/// Default visible-summary limit.
pub const DEFAULT_VISIBLE_LIMIT: usize = 1000;

/// Project an [`A11yNode`] to an [`ElementSummary`].
///
/// `name` priority scan: label → title → text → value → placeholderValue.
/// `text` is only set when distinct from `name`.
#[must_use]
pub fn summarize_node(node: &A11yNode) -> ElementSummary {
    let shown;
    let node = if node.role == Some(Role::SecureTextField) {
        shown = masked(node);
        &shown
    } else {
        node
    };
    let name = node
        .label
        .clone()
        .or_else(|| node.title.clone())
        .or_else(|| node.text.clone())
        .or_else(|| node.value.clone())
        .or_else(|| node.placeholder_value.clone());
    let text = match (&node.text, &name) {
        (Some(t), Some(n)) if t != n => Some(t.clone()),
        _ => None,
    };
    ElementSummary {
        role: node.role,
        name,
        id: node.identifier.clone(),
        text,
        bounds: node.bounds,
        enabled: node.enabled,
    }
}
