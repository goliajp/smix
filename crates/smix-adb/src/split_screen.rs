//! Split screen: what `am stack list` says about the tasks on screen, and
//! the Window Manager Shell commands that put two of them side by side.
//!
//! The shell (`dumpsys activity service SystemUIService WMShell`) has had
//! `splitscreen moveToSideStage` / `exitSplitScreen` since Android 12L. It
//! has no command for the split's ratio: the divider is dragged like a
//! finger does, and it settles on the stops the device allows.

use crate::{AdbClient, AdbError};

/// A rectangle in screen pixels, edges as Android prints them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Bounds {
    #[must_use]
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    #[must_use]
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// One task line of `am stack list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackTask {
    pub task_id: u32,
    /// The package of the task's base activity.
    pub package: String,
    pub bounds: Bounds,
    pub visible: bool,
    /// The task sits in the launcher's root task.
    pub home: bool,
}

/// What `am stack list` says, front task first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stacks {
    /// The launcher's root task bounds: the whole screen as it is turned
    /// now (`wm size` keeps the natural orientation).
    pub screen: Option<Bounds>,
    pub tasks: Vec<StackTask>,
}

/// `[l,t][r,b]` at the start of `s`.
fn bounds_at(s: &str) -> Option<Bounds> {
    let (a, b) = s.strip_prefix('[')?.split_once("][")?;
    let b = b.split(']').next()?;
    let pair = |p: &str| {
        let (x, y) = p.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    };
    let ((left, top), (right, bottom)) = (pair(a)?, pair(b)?);
    Some(Bounds {
        left,
        top,
        right,
        bottom,
    })
}

fn bounds_after(line: &str) -> Option<Bounds> {
    bounds_at(&line[line.find("bounds=")? + "bounds=".len()..])
}

/// Read `am stack list`.
///
/// A root task's line carries its bounds, the line after it its
/// configuration with `mActivityType=`, and its tasks follow as
/// `taskId=<n>: <pkg>/<activity> bounds=[…][…] … visible=<bool> …`.
#[must_use]
pub fn parse_stack_list(text: &str) -> Stacks {
    let mut out = Stacks::default();
    let mut root: Option<Bounds> = None;
    let mut home = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with("RootTask id=") {
            root = bounds_after(line);
            home = false;
        } else if line.starts_with("configuration=") {
            home = line.contains("mActivityType=home");
            if home && out.screen.is_none() {
                out.screen = root;
            }
        } else if let Some(rest) = line.strip_prefix("taskId=") {
            let Some((id, rest)) = rest.split_once(':') else {
                continue;
            };
            let (Ok(task_id), Some(bounds)) = (id.trim().parse(), bounds_after(rest)) else {
                continue;
            };
            let package = rest
                .trim()
                .split('/')
                .next()
                .unwrap_or_default()
                .to_string();
            out.tasks.push(StackTask {
                task_id,
                package,
                bounds,
                visible: rest.contains("visible=true"),
                home,
            });
        }
    }
    out
}

/// The two apps sharing the screen, left (or top) first; `None` when the
/// screen is not split.
#[must_use]
pub fn split_pair(stacks: &Stacks) -> Option<(StackTask, StackTask)> {
    let screen = stacks.screen?;
    let shown: Vec<&StackTask> = stacks
        .tasks
        .iter()
        .filter(|t| t.visible && !t.home && t.bounds != screen)
        .filter(|t| t.bounds.width() > 0 && t.bounds.height() > 0)
        .collect();
    let [a, b] = shown.as_slice() else {
        return None;
    };
    let (a, b) = if (a.bounds.left, a.bounds.top) <= (b.bounds.left, b.bounds.top) {
        (a, b)
    } else {
        (b, a)
    };
    Some(((*a).clone(), (*b).clone()))
}

/// The density apps are given, from `wm density`: an `Override` line
/// follows the `Physical` one and wins.
#[must_use]
pub fn parse_density(text: &str) -> Option<u32> {
    text.lines()
        .filter_map(|l| l.split_once("density:").map(|(_, v)| v.trim()))
        .next_back()?
        .parse()
        .ok()
        .filter(|d| *d > 0)
}

/// Whether the split divider takes a touch yet, from `dumpsys input`.
///
/// The divider is drawn before it is touchable. Its input window first
/// appears `NOT_VISIBLE` with its region off screen, then visible with an
/// empty region, and only then with the handle's region; a drag before
/// that moves nothing. The region is in the display's natural
/// orientation, not the one it is turned to, so it says when to drag and
/// not where.
#[must_use]
pub fn divider_takes_touch(dumpsys_input: &str) -> bool {
    let Some(line) = dumpsys_input
        .lines()
        .find(|l| l.contains("name=Embedded{") && l.contains("SplitDivider"))
    else {
        return false;
    };
    let config = line
        .split("inputConfig=")
        .nth(1)
        .and_then(|c| c.split(',').next())
        .unwrap_or("NOT_VISIBLE");
    if config.contains("NOT_VISIBLE") || config.contains("NOT_TOUCHABLE") {
        return false;
    }
    line.split("touchableRegion=")
        .nth(1)
        .and_then(bounds_at)
        .is_some_and(|r| r.width() > 0 && r.height() > 0)
}

const WM_SHELL: [&str; 5] = [
    "dumpsys",
    "activity",
    "service",
    "SystemUIService",
    "WMShell",
];

impl AdbClient {
    /// `am stack list`, read.
    pub async fn stacks(&self, serial: &str) -> Result<Stacks, AdbError> {
        Ok(parse_stack_list(
            &self.shell(serial, &["am", "stack", "list"]).await?,
        ))
    }

    /// Put `task_id` into split screen, on the left (or top) when `first`.
    /// The task that was in front before it takes the other side.
    pub async fn move_to_side_stage(
        &self,
        serial: &str,
        task_id: u32,
        first: bool,
    ) -> Result<(), AdbError> {
        let id = task_id.to_string();
        let side = if first { "0" } else { "1" };
        let mut argv = WM_SHELL.to_vec();
        argv.extend(["splitscreen", "moveToSideStage", &id, side]);
        self.shell(serial, &argv).await.map(drop)
    }

    /// Leave split screen with `task_id` filling the screen.
    pub async fn exit_split_screen(&self, serial: &str, task_id: u32) -> Result<(), AdbError> {
        let id = task_id.to_string();
        let mut argv = WM_SHELL.to_vec();
        argv.extend(["splitscreen", "exitSplitScreen", &id]);
        self.shell(serial, &argv).await.map(drop)
    }

    /// A finger from `from` to `to` over `ms` milliseconds.
    pub async fn drag_touch(
        &self,
        serial: &str,
        from: (i32, i32),
        to: (i32, i32),
        ms: u32,
    ) -> Result<(), AdbError> {
        let n = [from.0, from.1, to.0, to.1].map(|v| v.to_string());
        let ms = ms.to_string();
        let argv = [
            "input",
            "touchscreen",
            "swipe",
            &n[0],
            &n[1],
            &n[2],
            &n[3],
            &ms,
        ];
        self.shell(serial, &argv).await.map(drop)
    }

    /// Whether the split divider takes a touch yet.
    pub async fn divider_takes_touch(&self, serial: &str) -> Result<bool, AdbError> {
        Ok(divider_takes_touch(
            &self.shell(serial, &["dumpsys", "input"]).await?,
        ))
    }

    /// The density apps are given; `None` when `wm density` names none.
    pub async fn density(&self, serial: &str) -> Result<Option<u32>, AdbError> {
        Ok(parse_density(
            &self.shell(serial, &["wm", "density"]).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `am stack list` from an API 36.1 tablet emulator (2560x1600, 320 dpi)
    // with Chrome and Settings split, configuration lines shortened.
    const SPLIT: &str = "\
RootTask id=2 bounds=[0,0][2560,1600] displayId=0 userId=0
 configuration={1.0 winConfig={ mBounds=Rect(0, 0 - 2560, 1600) mWindowingMode=fullscreen mActivityType=standard mAlwaysOnTop=undefined}}
  taskId=68: com.android.chrome/org.chromium.chrome.browser.firstrun.FirstRunActivity bounds=[0,0][1270,1600] userId=0 visible=true topActivity=ComponentInfo{com.android.settings/com.android.settings.Settings}
  taskId=67: com.android.settings/com.android.settings.Settings bounds=[1290,0][2560,1600] userId=0 visible=true topActivity=ComponentInfo{com.android.settings/com.android.settings.Settings}
RootTask id=1 bounds=[0,0][2560,1600] displayId=0 userId=0
 configuration={1.0 winConfig={ mBounds=Rect(0, 0 - 2560, 1600) mWindowingMode=fullscreen mActivityType=home mAlwaysOnTop=undefined}}
  taskId=5: com.google.android.apps.nexuslauncher/com.google.android.apps.nexuslauncher.NexusLauncherActivity bounds=[0,0][2560,1600] userId=0 visible=false topActivity=ComponentInfo{com.google.android.apps.nexuslauncher/com.google.android.apps.nexuslauncher.NexusLauncherActivity}
";

    const FULL: &str = "\
RootTask id=67 bounds=[0,0][2560,1600] displayId=0 userId=0
 configuration={1.0 winConfig={ mWindowingMode=fullscreen mActivityType=standard}}
  taskId=67: com.android.settings/com.android.settings.Settings bounds=[0,0][2560,1600] userId=0 visible=true topActivity=ComponentInfo{com.android.settings/com.android.settings.Settings}
RootTask id=68 bounds=[0,0][2560,1600] displayId=0 userId=0
 configuration={1.0 winConfig={ mWindowingMode=fullscreen mActivityType=standard}}
  taskId=68: com.android.chrome/com.google.android.apps.chrome.Main bounds=[0,0][2560,1600] userId=0 visible=false topActivity=ComponentInfo{com.android.chrome/com.google.android.apps.chrome.Main}
RootTask id=1 bounds=[0,0][2560,1600] displayId=0 userId=0
 configuration={1.0 winConfig={ mWindowingMode=fullscreen mActivityType=home}}
  taskId=5: com.google.android.apps.nexuslauncher/com.google.android.apps.nexuslauncher.NexusLauncherActivity bounds=[0,0][2560,1600] userId=0 visible=false topActivity=ComponentInfo{x/y}
";

    fn b(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
        Bounds {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_stack_list_gives_tasks_in_order_and_the_screen() {
        let s = parse_stack_list(SPLIT);
        assert_eq!(s.screen, Some(b(0, 0, 2560, 1600)));
        let ids: Vec<(u32, &str, bool, bool)> = s
            .tasks
            .iter()
            .map(|t| (t.task_id, t.package.as_str(), t.visible, t.home))
            .collect();
        assert_eq!(
            ids,
            [
                (68, "com.android.chrome", true, false),
                (67, "com.android.settings", true, false),
                (5, "com.google.android.apps.nexuslauncher", false, true),
            ]
        );
        assert_eq!(s.tasks[1].bounds, b(1290, 0, 2560, 1600));
    }

    #[test]
    fn a_split_is_two_shown_tasks_short_of_the_screen_left_first() {
        let (a, c) = split_pair(&parse_stack_list(SPLIT)).expect("split");
        assert_eq!((a.task_id, c.task_id), (68, 67));
        // listed right first, still read left first
        let mut s = parse_stack_list(SPLIT);
        s.tasks.swap(0, 1);
        let (a, _) = split_pair(&s).expect("split");
        assert_eq!(a.task_id, 68);
    }

    #[test]
    fn a_full_screen_app_is_not_a_split() {
        let s = parse_stack_list(FULL);
        assert_eq!(s.tasks.len(), 3);
        assert_eq!(split_pair(&s), None);
    }

    #[test]
    fn top_and_bottom_is_a_split_too() {
        let mut s = parse_stack_list(SPLIT);
        s.screen = Some(b(0, 0, 1600, 2560));
        s.tasks[0].bounds = b(0, 1290, 1600, 2560);
        s.tasks[1].bounds = b(0, 0, 1600, 1270);
        let (a, _) = split_pair(&s).expect("split");
        assert_eq!(a.package, "com.android.settings");
    }

    // the divider's input window as `dumpsys input` lists it on the API
    // 36.1 tablet, in the order it passes through after a split starts
    const SHOWN_UNTOUCHABLE: &str = "      6: name=Embedded{StageCoordinatorSplitDivider}, id=882, displayId=0, inputConfig=NOT_VISIBLE | NOT_FOCUSABLE | TRUSTED_OVERLAY | WATCH_OUTSIDE_TOUCH, alpha=1, frame=[0,0][96,1600], globalScale=0, touchableRegion=[-25600,-25600][25600,25600], ownerPid=1004";
    const EMPTY_REGION: &str = "      6: name=Embedded{StageCoordinatorSplitDivider}, id=882, displayId=0, inputConfig=NOT_FOCUSABLE | TRUSTED_OVERLAY | WATCH_OUTSIDE_TOUCH, alpha=1, frame=[1232,0][1328,1600], globalScale=0, touchableRegion=<empty>, ownerPid=1004";
    const TOUCHABLE: &str = "      6: name=Embedded{StageCoordinatorSplitDivider}, id=882, displayId=0, inputConfig=NOT_FOCUSABLE | TRUSTED_OVERLAY | WATCH_OUTSIDE_TOUCH, alpha=1, frame=[796,0][892,1600], globalScale=0, touchableRegion=[796,720][892,880], ownerPid=1004";

    #[test]
    fn the_divider_takes_a_touch_only_once_its_handle_has_a_region() {
        assert!(!divider_takes_touch(""));
        assert!(!divider_takes_touch(SHOWN_UNTOUCHABLE));
        assert!(!divider_takes_touch(EMPTY_REGION));
        assert!(divider_takes_touch(TOUCHABLE));
    }

    #[test]
    fn the_override_density_wins() {
        assert_eq!(parse_density("Physical density: 320\n"), Some(320));
        assert_eq!(
            parse_density("Physical density: 440\nOverride density: 320\n"),
            Some(320)
        );
        assert_eq!(parse_density("Physical density: 0\n"), None);
        assert_eq!(parse_density(""), None);
    }
}
