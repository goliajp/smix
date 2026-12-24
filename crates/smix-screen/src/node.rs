use serde::{Deserialize, Serialize};

/// A rectangle in the tree's own units (origin top-left, +x right, +y
/// down): logical points on iOS, where XCUITest reports points, and
/// physical pixels on Android, where accessibility does. A driver's
/// `pixels_per_point` says which; `rect_in_points` converts. All fields
/// `f64` because the runners emit fractional values.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    /// Top-left x coordinate.
    pub x: f64,
    /// Top-left y coordinate.
    pub y: f64,
    /// Width (zero or negative = invisible).
    pub w: f64,
    /// Height (zero or negative = invisible).
    pub h: f64,
}

/// Bounds alias — `Bounds` and `Rect` are used interchangeably.
/// Downstream code may prefer one name or the other.
pub type Bounds = Rect;

/// Accessibility role enum.
///
/// `serde(rename_all = "camelCase")` keeps the JSON wire identical to the
/// Swift-side `/tree` route output ("staticText" not "static_text").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Tappable button (UIButton / SwiftUI Button).
    Button,
    /// Hyperlink (anchor-like target).
    Link,
    /// Plain editable text input (UITextField / TextInput).
    TextField,
    /// Password / sensitive text input (input masked).
    SecureTextField,
    /// Search-style text input (UISearchBar).
    SearchField,
    /// On/off toggle (UISwitch).
    Switch,
    /// Generic toggle button (two-state).
    Toggle,
    /// Multi-state checkbox.
    CheckBox,
    /// Radio button (one-of-many select).
    Radio,
    /// Image element (UIImageView).
    Image,
    /// Read-only display label (UILabel).
    StaticText,
    /// Tab element inside a tab bar.
    Tab,
    /// Tab bar container (UITabBar).
    TabBar,
    /// Top navigation bar (UINavigationBar).
    NavigationBar,
    /// List / collection cell (UITableViewCell / UICollectionViewCell).
    Cell,
    /// System alert popup (UIAlertController .alert style).
    Alert,
    /// Modal dialog (UIAlertController .dialog / custom modal).
    Dialog,
    /// Continuous slider input (UISlider).
    Slider,
    /// Progress indicator (UIProgressView).
    ProgressBar,
    /// Date / wheel-style picker (UIPickerView).
    Picker,
    /// Drop-down or action menu.
    Menu,
    /// Single menu item inside a Menu.
    MenuItem,
    /// Scrollable container (UIScrollView).
    ScrollView,
    /// Segmented control (UISegmentedControl).
    SegmentedControl,
    /// Table view (UITableView).
    Table,
    /// Collection view (UICollectionView).
    CollectionView,
    /// Embedded web view (WKWebView).
    WebView,
    /// On-screen software keyboard.
    Keyboard,
}

impl Role {
    /// camelCase string name matching the wire `roleSchema` enum variants.
    /// Used by error / log / describe_selector renderers that need the
    /// wire form without pulling in serde_json.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Button => "button",
            Role::Link => "link",
            Role::TextField => "textField",
            Role::SecureTextField => "secureTextField",
            Role::SearchField => "searchField",
            Role::Switch => "switch",
            Role::Toggle => "toggle",
            Role::CheckBox => "checkBox",
            Role::Radio => "radio",
            Role::Image => "image",
            Role::StaticText => "staticText",
            Role::Tab => "tab",
            Role::TabBar => "tabBar",
            Role::NavigationBar => "navigationBar",
            Role::Cell => "cell",
            Role::Alert => "alert",
            Role::Dialog => "dialog",
            Role::Slider => "slider",
            Role::ProgressBar => "progressBar",
            Role::Picker => "picker",
            Role::Menu => "menu",
            Role::MenuItem => "menuItem",
            Role::ScrollView => "scrollView",
            Role::SegmentedControl => "segmentedControl",
            Role::Table => "table",
            Role::CollectionView => "collectionView",
            Role::WebView => "webView",
            Role::Keyboard => "keyboard",
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Derive the curated [`Role`] from the raw XCUIElement type name (e.g.
/// `"button"`, `"radioButton"`, `"progressIndicator"`).
///
/// The Swift `/tree` route only emits `rawType` on the wire — it never
/// fills `role` — so the Rust-side `A11yNode.role` is `None` for every
/// real-sim payload. This function gives the sense layer a single
/// canonical place to lift `rawType` strings into semantic [`Role`]
/// values, matching the reverse direction of the swift
/// `TreeRoute.elementTypeName(_:)` table.
///
/// Returns `None` when the raw type has no curated semantic (`"any"`,
/// `"other"`, `"window"`, `"group"`, …) — Selector::Role still won't
/// match those, which is the intended behaviour.
#[must_use]
pub fn role_from_raw_type(raw_type: &str) -> Option<Role> {
    Some(match raw_type {
        "button" => Role::Button,
        "link" => Role::Link,
        "textField" => Role::TextField,
        // a multi-line field; Android reports its multi-line EditText as
        // textField too, so one role selector picks a field on both
        "textView" => Role::TextField,
        "secureTextField" => Role::SecureTextField,
        "searchField" => Role::SearchField,
        "switch" => Role::Switch,
        "toggle" => Role::Toggle,
        "checkBox" => Role::CheckBox,
        // Swift wire uses "radioButton"; Rust enum uses Radio.
        "radioButton" => Role::Radio,
        "image" => Role::Image,
        "staticText" => Role::StaticText,
        "tabBar" => Role::TabBar,
        "navigationBar" => Role::NavigationBar,
        "cell" => Role::Cell,
        "alert" => Role::Alert,
        "dialog" => Role::Dialog,
        "slider" => Role::Slider,
        // Swift wire uses "progressIndicator"; Rust enum uses ProgressBar.
        "progressIndicator" => Role::ProgressBar,
        "picker" => Role::Picker,
        "menu" => Role::Menu,
        "menuItem" => Role::MenuItem,
        "scrollView" => Role::ScrollView,
        "segmentedControl" => Role::SegmentedControl,
        "table" => Role::Table,
        "collectionView" => Role::CollectionView,
        "webView" => Role::WebView,
        "keyboard" => Role::Keyboard,
        // Role::Tab has no corresponding swift elementTypeName case —
        // tabs come through as their containing element type. Leave None.
        _ => return None,
    })
}

/// Recursively fill `node.role` from `node.raw_type` whenever it is
/// currently `None`. Host-set roles (test fixtures, recorder output) are
/// left untouched.
///
/// Call once on the root after a wire deserialize (runner /tree response,
/// recorder snapshot replay, ...) to make `Selector::Role` work against
/// real-sim payloads where the wire only carries `rawType`.
///
/// iOS `UITabBar` items are `button`s nested inside a `tabBar` subtree
/// — there is NO distinct tab `XCUIElement.ElementType` (the swift
/// `elementTypeName` table has no "tab" case), so `rawType` alone can
/// never yield [`Role::Tab`]. A button that lives anywhere inside a
/// `tabBar` subtree is structurally a tab item, so it derives
/// [`Role::Tab`] instead of [`Role::Button`]. The inference is ancestor-
/// based (the real tree nests the tab buttons under wrapper `other`
/// nodes), the only locale-invariant way to make
/// `Selector::Role { Role::Tab }` match real tab-bar items.
pub fn derive_roles_recursive(node: &mut A11yNode) {
    derive_roles_inner(node, false);
}

fn derive_roles_inner(node: &mut A11yNode, inside_tab_bar: bool) {
    if node.role.is_none() {
        node.role = if inside_tab_bar && node.raw_type == "button" {
            Some(Role::Tab)
        } else {
            role_from_raw_type(&node.raw_type)
        };
    }
    let child_inside = inside_tab_bar || node.raw_type == "tabBar";
    for child in &mut node.children {
        derive_roles_inner(child, child_inside);
    }
}

/// Older wire payloads predate the `elementTypeRaw` field; default to
/// 1 (`.other`), which is the safest fallback and matches how Swift
/// `elementTypeName` treats unknown raw values.
fn default_element_type_raw() -> u64 {
    1
}

/// Accessibility tree node — a single-node snapshot as returned by `/tree`,
/// mirroring the Swift-side `TreeRoute.nodeToDict` shape.
///
/// `rawType` carries the underlying Apple `XCUIElement.ElementType` raw
/// name (e.g. "any", "other", "staticText"); `role` is the curated semantic
/// mapping (None when XCUIElement type doesn't map to a known [`Role`]).
///
/// Each optional string field maps to a single Apple a11y attribute, in
/// the order the standard iOS a11y drivers scan them.
///
/// `#[serde(default)]` on the recursive `children: Vec<A11yNode>` allows
/// terminal nodes in JSON to omit the field entirely (`/tree` route emits
/// `"children":[]` consistently but we accept both for forward-compat).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A11yNode {
    /// Raw Apple `XCUIElement.ElementType` name (e.g. `"any"`, `"other"`).
    pub raw_type: String,
    /// Raw numeric `XCUIElement.ElementType.rawValue`.
    /// `raw_type` above is a string form derived by `elementTypeName`,
    /// but consumers debugging a degraded a11y tree (RN Fabric on iOS
    /// 26.5 is the motivating case) need the numeric form to spot
    /// "iOS types this as .button (9) but identifier / label empty"
    /// — the signature of an app-side accessibility-bridge drop. The
    /// numeric form also disambiguates the alert/dialog button
    /// promotion (rawType is lifted to "button" for consumer
    /// selectors, but the original ElementType number stays here).
    /// Defaults to 1 (`.other`) for wire payloads that omit it.
    #[serde(default = "default_element_type_raw")]
    pub element_type_raw: u64,
    /// Curated semantic role; None when the raw type doesn't map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// Accessibility identifier (Apple `accessibilityIdentifier`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    /// Accessibility label (Apple `accessibilityLabel`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Element title (Apple `title`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Placeholder text shown when the field is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder_value: Option<String>,
    /// Element value (Apple `value`). On Android, what a Compose text field
    /// holds, or the `stateDescription` of an element that is no text field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Visible text content (Apple `text`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Geometric bounds in logical points.
    pub bounds: Rect,
    /// The part of `bounds` that is not hidden by a scroll container or
    /// the screen edge; `None` from a reader that cannot say.
    ///
    /// Separate from `bounds` because "where is it" and "how much of it
    /// shows" are two questions, and a scroll's stop rule divides one by
    /// the other. A reader answering both with the clipped rectangle
    /// makes that division one over one, so a row showing a sliver reads
    /// as wholly visible — which is how a consumer's tap landed on the
    /// filter chips two versions after that was fixed host-side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_bounds: Option<Rect>,
    /// Where touches reach this element when another view hands it a
    /// larger area with a `TouchDelegate` (Android), in the same units as
    /// `bounds` and cut to the view that hands it out; `None` when nothing
    /// does or the reader cannot say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touch_bounds: Option<Rect>,
    /// Its place among its siblings as drawn (Android): of two children of
    /// one node, the higher is drawn over the lower and is offered a touch
    /// first. It says nothing beside a node under another parent. Two
    /// siblings can carry the same place, and then neither is over the
    /// other. `None` from a reader that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing_order: Option<u32>,
    /// Whether a touch on it stops there instead of going on to what is
    /// drawn under it (Android). `None` when the reader cannot say, as for
    /// a View whose own code decides each touch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takes_touches: Option<bool>,
    /// Whether the element is currently interactable.
    pub enabled: bool,
    /// Whether the element is currently selected.
    pub selected: bool,
    /// Whether it is checked, from a reader that says (Android); `None`
    /// where it cannot be checked or the reader does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// Whether the element currently has keyboard focus.
    pub has_focus: bool,
    /// Whether Apple's accessibility runtime reports this element as visible.
    pub visible: bool,
    /// Whether a touch aimed here would actually reach it.
    ///
    /// Three-valued on purpose. `None` is a runner that did not say, which
    /// is not the same as `Some(false)` — a modal leaves what is behind it
    /// in the tree and blocks touches to it, and smix reported those taps
    /// as successes. Reading an older runner's silence as "cannot" would
    /// take tapping away from everyone who has not upgraded, so absence
    /// proceeds and only an explicit no refuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hittable: Option<bool>,
    /// Whose window this node is the root of, when it is one.
    ///
    /// Android serves each window as its own subtree under a synthetic
    /// root, and the status bar comes first. Without this a reader of the
    /// tree cannot tell the app's nodes from the system's, and a failure
    /// that listed "the first ten visible elements" listed the clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowInfo>,
    /// On a tree's root: how many windows the reader could not read.
    ///
    /// A window whose root came back empty is counted rather than left
    /// out, because "the app is not in this tree" and "the app's window
    /// could not be read" look the same without it — and only one of
    /// them is the app's fault.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable_windows: Option<u32>,
    /// On a tree's root: how many of the unreadable windows are an app's.
    ///
    /// Only an application window can hold the app's elements, so only
    /// one of those leaves "is it absent" unanswered. `None` from a runner
    /// that does not say, which leaves every unreadable window possibly
    /// the app's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable_application_windows: Option<u32>,
    /// On a root the Android probe lists: the frame of the window the root
    /// is drawn in, where it is drawn (moved up with its nodes when the
    /// keyboard pans the window), in the units of `bounds`. A root can be part
    /// of a window, one row of a list, and this says which window. `None`
    /// on every other node and from a probe too old to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_frame: Option<Rect>,
    /// Child nodes in stable DFS pre-order.
    #[serde(default)]
    pub children: Vec<A11yNode>,
}

/// What kind of window a subtree is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowKind {
    /// An app's own window.
    Application,
    /// The software keyboard.
    InputMethod,
    /// System chrome: status bar, navigation bar, notification shade.
    System,
    /// Anything the platform types otherwise (overlays, dividers).
    Other,
}

/// Whose window a subtree is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// The package (Android) or bundle id (iOS) that owns it. `None` when
    /// the reader did not say — rendered as such, not guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// What kind of window it is.
    pub kind: WindowKind,
    /// Whether it holds the input focus.
    #[serde(default)]
    pub focused: bool,
    /// Its place in the stack: a window with a higher layer is drawn over,
    /// and takes the touches for, the part of a lower one it covers.
    /// `None` from a reader that does not say; the order windows are listed
    /// in is not the order on screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<i32>,
    /// The smallest rectangle around where it takes touches, which is not
    /// its bounds: the keyboard's window spans the screen below the status
    /// bar and takes touches only where the keys are. `None` from a reader
    /// that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touchable: Option<Rect>,
    /// Each rectangle where it takes touches. The area can be in pieces —
    /// the keyboard in handwriting mode takes them on a toolbar by the
    /// field and a strip at the bottom — and then the rectangle around it
    /// holds screen where touches go to the window below. Empty from a
    /// reader that does not say; see [`WindowInfo::takes_touches`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touchable_rects: Vec<Rect>,
}

impl WindowInfo {
    /// Where it takes touches: each piece when the reader listed them,
    /// else the one rectangle around them, else nowhere known.
    #[must_use]
    pub fn takes_touches(&self) -> Vec<Rect> {
        if self.touchable_rects.is_empty() {
            self.touchable.into_iter().collect()
        } else {
            self.touchable_rects.clone()
        }
    }
}

/// The character a masked field shows for each one it holds.
pub(super) const BULLET: char = '\u{2022}';

/// `node` as it may be written out: a secure text field's value and text
/// replaced by one bullet per character, at every depth. Matching reads
/// the node as it is; reports, failure files and printed trees read this.
#[must_use]
pub fn masked(node: &A11yNode) -> A11yNode {
    let mut n = node.clone();
    mask_in_place(&mut n);
    n
}

fn mask_in_place(n: &mut A11yNode) {
    if n.role == Some(Role::SecureTextField) {
        let bullets = |s: &String| BULLET.to_string().repeat(s.chars().count());
        n.value = n.value.as_ref().map(bullets);
        n.text = n.text.as_ref().map(bullets);
    }
    for c in &mut n.children {
        mask_in_place(c);
    }
}
