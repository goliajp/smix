//! `GET /windows` — the windows the Android runner's accessibility
//! connection lists, one entry per window, the unreadable ones included.

use serde::Deserialize;
use serde_json::Value;

/// `AccessibilityWindowInfo.TYPE_APPLICATION`.
pub const APPLICATION: u64 = 1;

/// The package the shade, the status bar and the lock screen belong to.
pub const SYSTEM_UI: &str = "com.android.systemui";

/// One window as the runner's `/windows` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// `AccessibilityWindowInfo.getType()`: 1 is an application window,
    /// 3 a system one.
    pub kind: u64,
    /// The package whose window this is.
    pub package: String,
    /// Whether the runner could read the window's root.
    pub readable: bool,
    /// Whether the window holds the input focus.
    pub focused: bool,
}

impl Window {
    /// An application window whose root the runner could read.
    #[must_use]
    pub fn is_readable_app(&self) -> bool {
        self.kind == APPLICATION && self.readable
    }
}

/// The runner's answer to `GET /windows`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(try_from = "Value")]
pub struct Windows {
    /// Every window listed, in the runner's order.
    pub windows: Vec<Window>,
}

impl Windows {
    /// A `/windows` body as the window list; `None` when it is not one.
    /// Anything ahead of the first `{` is not read.
    #[must_use]
    pub fn parse(body: &str) -> Option<Self> {
        let start = body.find('{')?;
        let doc: Value = serde_json::from_str(&body[start..]).ok()?;
        Self::try_from(doc).ok()
    }

    /// Whether system UI holds the focus while no application window can
    /// be read: the shade, or a lock screen, over whatever is behind it.
    #[must_use]
    pub fn only_system_ui_focused(&self) -> bool {
        !self.windows.iter().any(Window::is_readable_app)
            && self
                .windows
                .iter()
                .find(|w| w.focused)
                .is_some_and(|w| w.package == SYSTEM_UI)
    }
}

impl TryFrom<Value> for Windows {
    type Error = String;

    /// A window whose root cannot be read has no package: the runner reads
    /// the package off the root.
    fn try_from(doc: Value) -> Result<Self, String> {
        let listed = doc
            .get("windows")
            .and_then(Value::as_array)
            .ok_or_else(|| "the answer has no `windows` list".to_string())?;
        let windows = listed
            .iter()
            .map(|w| Window {
                kind: w.get("type").and_then(Value::as_u64).unwrap_or(0),
                package: w
                    .get("package")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                readable: w.get("rootReadable").and_then(Value::as_bool) == Some(true),
                focused: w.get("focused").and_then(Value::as_bool) == Some(true),
            })
            .collect();
        Ok(Self { windows })
    }
}

/// Every window the runner reported, including the ones whose root it
/// could not read: those carry no package, and leaving them out made a
/// covered app read as an app that was not there.
#[must_use]
pub fn describe(windows: &[Window]) -> String {
    if windows.is_empty() {
        return "none at all".to_string();
    }
    windows
        .iter()
        .map(|w| {
            let kind = kind_name(w.kind);
            let focus = if w.focused { ", focused" } else { "" };
            if w.package.is_empty() {
                format!("{kind} whose root cannot be read{focus}")
            } else {
                format!("{} ({kind}{focus})", w.package)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `AccessibilityWindowInfo.TYPE_*`, in words.
fn kind_name(kind: u64) -> String {
    match kind {
        1 => "an app window".to_string(),
        2 => "an input method window".to_string(),
        3 => "a system window".to_string(),
        4 => "an accessibility overlay".to_string(),
        5 => "a split-screen divider".to_string(),
        6 => "a magnification overlay".to_string(),
        other => format!("a window of type {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = r#"{"status":"ok","count":2,"windows":[{"index":0,"type":3,"focused":false,"rootReadable":true,"package":"com.android.systemui"},{"index":1,"type":1,"focused":true,"rootReadable":false,"package":null}]}"#;

    #[test]
    fn a_window_list_is_read_including_unreadable_windows() {
        let w = Windows::parse(LISTED).expect("a window list").windows;
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].package, SYSTEM_UI);
        assert!(w[1].focused && !w[1].readable && w[1].package.is_empty());
        assert_eq!(Windows::parse("not json"), None);
        assert_eq!(Windows::parse(r#"{"status":"ok"}"#), None);
    }

    #[test]
    fn the_answer_deserializes_through_the_same_reader() {
        let w: Windows = serde_json::from_str(LISTED).expect("a window list");
        assert_eq!(Some(w), Windows::parse(LISTED));
        assert!(serde_json::from_str::<Windows>(r#"{"windows":3}"#).is_err());
    }

    #[test]
    fn system_ui_in_front_is_its_focus_with_no_app_readable() {
        let systemui = |focused| Window {
            kind: 3,
            package: SYSTEM_UI.into(),
            readable: true,
            focused,
        };
        let app = Window {
            kind: APPLICATION,
            package: "dev.smix.fixture".into(),
            readable: true,
            focused: false,
        };
        let of = |windows: Vec<Window>| Windows { windows };
        assert!(of(vec![systemui(false), systemui(true)]).only_system_ui_focused());
        assert!(
            !of(vec![systemui(false), systemui(false)]).only_system_ui_focused(),
            "nothing holds the focus: a screen between two apps"
        );
        assert!(
            !of(vec![systemui(true), app]).only_system_ui_focused(),
            "an app window can be read"
        );
    }
}
