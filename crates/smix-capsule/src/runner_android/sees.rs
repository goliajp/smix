//! Whether the automation of a runner that answers `/health` sees an
//! application window at all.

use super::{WINDOW_TYPE_APPLICATION, get_body};

/// Does the runner's automation see any application window at all?
///
/// Read from `/windows`, which is the route that exists to tell "not
/// attached" from "attached but unreadable" apart. A runner too old to
/// serve it is not judged — an unknown answer is not a failing one.
pub(super) fn automation_sees_an_app(port: u16) -> Result<(), NoApp> {
    // The crate's own socket read rather than an HTTP client crate:
    // `read_health_bytes` does exactly this, and a dependency
    // for one GET is a dependency for something already written.
    //
    // A runner too old to serve the route, or any transport hiccup,
    // answers nothing — and an unknown answer is not a failing one.
    let Ok(body) = get_body(port, "/windows") else {
        return Ok(());
    };
    let Some(windows) = crate::android_foreground::parse_windows(&body) else {
        return Ok(());
    };
    sees_an_app(&windows)
}

/// Whether `windows` hold an application window the automation can read.
pub(super) fn sees_an_app(windows: &[crate::android_foreground::Window]) -> Result<(), NoApp> {
    if windows
        .iter()
        .any(|w| w.kind == WINDOW_TYPE_APPLICATION && w.readable)
    {
        return Ok(());
    }
    Err(NoApp {
        why: format!(
            "no readable application window is attached — the windows are {}. \
             Every tree it serves would carry those and nothing else",
            crate::android_foreground::describe(windows)
        ),
        in_front: windows
            .iter()
            .find(|w| w.focused)
            .map(|w| w.package.clone())
            .filter(|p| !p.is_empty() && p != "com.android.systemui"),
    })
}

/// Why the automation sees no application, and what holds the focus
/// instead when the runner could name it.
pub(super) struct NoApp {
    pub(super) why: String,
    pub(super) in_front: Option<String>,
}
