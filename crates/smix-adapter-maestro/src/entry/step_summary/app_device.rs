use super::*;

pub(super) fn summarize_app_device_step(step: &Step) -> String {
    match step {
        Step::Optional(inner) => format!("{} (optional)", summarize_step(inner)),
        Step::UntilEffect(crate::UntilEffectArgs {
            action,
            until,
            until_visible,
            within_ms,
            retries,
        }) => format!(
            "{} until {} {} within {within_ms} ms, retries {retries}",
            summarize_step(action),
            if *until_visible {
                "visible"
            } else {
                "notVisible"
            },
            smix_sdk::describe_selector(until)
        ),
        Step::RunFlow(p) => format!("runFlow {p}"),
        Step::RunFlowConditional(crate::RunFlowConditionalArgs {
            file, when, opts, ..
        }) => format!(
            "runFlow {file}{}{}",
            if when.is_some() { " (conditional)" } else { "" },
            block_label(opts)
        ),
        Step::RunFlowInline(crate::RunFlowInlineArgs {
            steps, when, opts, ..
        }) => {
            let cond = if when.is_some() { " (conditional)" } else { "" };
            format!(
                "runFlow inline ({} cmds){cond}{}",
                steps.len(),
                block_label(opts)
            )
        }
        Step::LaunchApp(crate::LaunchAppArgs { app_id, .. }) => format!("launchApp {app_id}"),
        Step::OpenLink(url) => format!("openLink {url}"),
        Step::SendPush(p) => p.summary(),
        Step::StopApp => "stopApp".into(),
        Step::ClearAppData(..) => "clearAppData".into(),
        Step::ResetAppData(..) => "resetAppData".into(),
        Step::ClearUserDefaults(crate::ClearUserDefaultsArgs { keys, .. }) => format!(
            "clearUserDefaults ({} key{})",
            keys.len(),
            if keys.len() == 1 { "" } else { "s" }
        ),
        Step::SetWindowSize(crate::SetWindowSizeArgs { size }) => format!("setWindowSize {size}"),
        Step::KillApp(crate::KillAppArgs { app_id }) => match app_id {
            Some(id) => format!("killApp {id}"),
            None => "killApp (current)".to_string(),
        },
        Step::ClearState(crate::ClearStateArgs { app_id }) => match app_id {
            Some(id) => format!("clearState {id}"),
            None => "clearState (current)".to_string(),
        },
        Step::ClearKeychain => "clearKeychain".into(),
        Step::TakeScreenshot(crate::TakeScreenshotArgs {
            path,
            annotations,
            crop_on,
            window,
        }) => {
            let mut s = match path {
                Some(p) => format!("takeScreenshot {p}"),
                None => "takeScreenshot".into(),
            };
            if !annotations.is_empty() {
                s.push_str(&format!(" +{} annotate", annotations.len()));
            }
            if let Some(sel) = crop_on {
                s.push_str(&format!(
                    " cropOn={}",
                    smix_selector::describe_selector(sel)
                ));
            }
            if *window {
                s.push_str(" window");
            }
            s
        }
        Step::AssertVideo(crate::AssertVideoArgs {
            playing: true,
            within_ms,
            ..
        }) => format!("assertVideoPlaying (within {within_ms}ms)"),
        Step::AssertVideo(crate::AssertVideoArgs { within_ms, .. }) => {
            format!("assertVideoFrozen (for {within_ms}ms)")
        }
        Step::Repeat(crate::RepeatArgs {
            times,
            while_,
            while_expr,
            commands,
            opts,
        }) => {
            // Both halves when both are there: "× 3 while condition" is
            // a different loop from either alone, and a summary that
            // named one would describe a loop the flow did not write.
            let how = [
                times.map(|n| format!("× {n}")),
                while_.as_ref().map(|_| "while condition".to_string()),
                while_expr.as_ref().map(|_| "while".to_string()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
            format!(
                "repeat {how} ({} cmds){}",
                commands.len(),
                block_label(opts)
            )
        }
        Step::Retry(crate::RetryArgs {
            max_retries,
            commands,
        }) => format!("retry (max {max_retries}, {} cmds)", commands.len()),
        Step::RunScript(..) => "runScript".into(),
        Step::EvalScript(..) => "evalScript".into(),
        Step::SetLocation(crate::SetLocationArgs {
            latitude,
            longitude,
        }) => format!("setLocation ({latitude}, {longitude})"),
        Step::ClearLocation => "clearLocation".into(),
        Step::Travel(crate::TravelArgs { points, .. }) => {
            format!("travel ({} waypoints)", points.len())
        }
        Step::SetPermissions(crate::SetPermissionsArgs { permissions, .. }) => {
            format!("setPermissions ({} entries)", permissions.len())
        }
        Step::AddMedia(crate::AddMediaArgs { paths }) => {
            format!("addMedia ({} paths)", paths.len())
        }
        Step::SetOrientation(crate::SetOrientationArgs { orientation }) => {
            format!("setOrientation {orientation:?}")
        }
        Step::SetPosture(crate::SetPostureArgs { posture }) => {
            format!("setPosture {}", posture.name())
        }
        Step::SetEnvironment(crate::SetEnvironmentArgs { settings }) => {
            let s: Vec<String> = settings.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("setEnvironment {}", s.join(" "))
        }
        Step::RotateCrown(crate::RotateCrownArgs { rotations, .. }) => {
            format!("rotateCrown {rotations}")
        }
        Step::StartRecording(crate::StartRecordingArgs { path }) => {
            format!("startRecording {path}")
        }
        Step::StopRecording => "stopRecording".into(),
        Step::AssertScreenshot(crate::AssertScreenshotArgs {
            path,
            threshold,
            mask,
            crop_on,
        }) => {
            let mut s = format!("assertScreenshot {path}");
            match threshold {
                crate::ScreenshotThreshold::Hash(Some(c)) => s.push_str(&format!(" threshold={c}")),
                crate::ScreenshotThreshold::Hash(None) => {}
                crate::ScreenshotThreshold::Percentage(p) => {
                    s.push_str(&format!(" thresholdPercentage={p}"))
                }
            }
            if let Some(sel) = crop_on {
                s.push_str(&format!(
                    " cropOn={}",
                    smix_selector::describe_selector(sel)
                ));
            }
            if !mask.is_empty() {
                s.push_str(&format!(" mask={}regions", mask.len()));
            }
            s
        }
        Step::Fixture(crate::FixtureArgs { id, timeout_ms }) => match timeout_ms {
            Some(t) => format!("fixture {id} (timeoutMs={t})"),
            None => format!("fixture {id}"),
        },
        _ => unreachable!("summarize_app_device_step routed a step it does not take"),
    }
}
