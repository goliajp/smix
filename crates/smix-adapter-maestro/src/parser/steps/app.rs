//! Launching, stopping, linking to and resetting the app.

use crate::parser::*;

pub(crate) fn parse_launch_app(v: &Value) -> Result<Step, ParseError> {
    // Bare `- launchApp` (Null) inherits the flow header appId
    // (filled in by parse_flow_yaml post-pass). Matches maestro CLI semantics.
    if v.is_null() {
        return Ok(Step::LaunchApp(crate::LaunchAppArgs {
            app_id: String::new(),
            clear_state: false,
            clear_keychain: false,
            permissions: Vec::new(),
            arguments: Vec::new(),
            stop_app: true,
            wait_for_interactive_ms: None,
        }));
    }
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "launchApp".into(),
        reason: "expected a mapping".into(),
    })?;
    let app_id = map
        .get(Value::String("appId".into()))
        .and_then(Value::as_str)
        .map_or_else(String::new, str::to_string);
    let clear_state = map
        .get(Value::String("clearState".into()))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let clear_keychain = map
        .get(Value::String("clearKeychain".into()))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // StopApp default true (explicit in the maestro docs).
    let stop_app = map
        .get(Value::String("stopApp".into()))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    // Arguments: sequence form `[a, b, c]` (default).
    // Also accept mapping form `{ key: value, ... }` (maestro CLI
    // accepts the mapping form syntactically but does NOT forward it to the
    // launched app's argv because its IDB path drops them silently; smix
    // bypasses IDB and uses simctl launch directly so mapping form can now
    // actually fire `-key value` pairs through to the app — fixes a real
    // capability gap in maestro on iOS sim).
    let arguments = match map.get(Value::String("arguments".into())) {
        None => Vec::new(),
        Some(Value::Sequence(seq)) => seq
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| ParseError::InvalidValue {
                        field: "launchApp.arguments[]".into(),
                        reason: format!("expected string, got {v:?}"),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(Value::Mapping(m)) => {
            let mut argv = Vec::with_capacity(m.len() * 2);
            for (k, v) in m {
                let key = k.as_str().ok_or_else(|| ParseError::InvalidValue {
                    field: "launchApp.arguments".into(),
                    reason: format!("mapping key must be string, got {k:?}"),
                })?;
                // Mapping value coerces to argv string. Booleans / numbers
                // turn into their literal text (mirrors maestro's docs for
                // how a yaml scalar gets written to argv).
                let val = match v {
                    Value::String(s) => s.clone(),
                    Value::Bool(b) => {
                        if *b {
                            "YES".into()
                        } else {
                            "NO".into()
                        }
                    }
                    Value::Number(n) => n.to_string(),
                    Value::Null => String::new(),
                    other => {
                        return Err(ParseError::InvalidValue {
                            field: format!("launchApp.arguments.{key}"),
                            reason: format!(
                                "mapping value must be a scalar (string/bool/number/null), got {other:?}"
                            ),
                        });
                    }
                };
                argv.push(key.to_string());
                argv.push(val);
            }
            argv
        }
        Some(other) => {
            return Err(ParseError::InvalidValue {
                field: "launchApp.arguments".into(),
                reason: format!("expected array of strings or mapping (key→scalar), got {other:?}"),
            });
        }
    };
    // Permissions: map<string, "allow"|"deny"|"unset">, default empty.
    let permissions = match map.get(Value::String("permissions".into())) {
        None => Vec::new(),
        Some(Value::Mapping(m)) => m
            .iter()
            .map(|(k, v)| {
                let name = k
                    .as_str()
                    .ok_or_else(|| ParseError::InvalidValue {
                        field: "launchApp.permissions".into(),
                        reason: format!("permission name must be string, got {k:?}"),
                    })?
                    .to_string();
                let action = match v.as_str() {
                    Some("allow") => MaestroPermissionAction::Allow,
                    Some("deny") => MaestroPermissionAction::Deny,
                    Some("unset") => MaestroPermissionAction::Unset,
                    Some(other) => {
                        return Err(ParseError::InvalidValue {
                            field: format!("launchApp.permissions.{name}"),
                            reason: format!("expected 'allow'|'deny'|'unset', got {other:?}"),
                        });
                    }
                    None => {
                        return Err(ParseError::InvalidValue {
                            field: format!("launchApp.permissions.{name}"),
                            reason: "action must be string".into(),
                        });
                    }
                };
                Ok((name, action))
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(other) => {
            return Err(ParseError::InvalidValue {
                field: "launchApp.permissions".into(),
                reason: format!("expected map, got {other:?}"),
            });
        }
    };
    // Accept `waitForInteractiveMs: <ms>` on the map form.
    // Threads through to the runner's `SessionAppLifecycleRequest`
    // when `stop_app == true` (cooperative launch pathway). The bare
    // form (`launchApp: null`) can't carry opts, so it never gets an
    // interactive wait.
    let wait_for_interactive_ms = map
        .get(Value::String("waitForInteractiveMs".into()))
        .and_then(Value::as_u64);
    Ok(Step::LaunchApp(crate::LaunchAppArgs {
        app_id,
        clear_state,
        clear_keychain,
        permissions,
        arguments,
        stop_app,
        wait_for_interactive_ms,
    }))
}

pub(crate) fn parse_open_link(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::OpenLink(s.to_string())),
        // `openLink: { link: <url> }` — the mapping spelling the guides
        // use. maestro's `browser:` / `autoVerify:` options are NOT
        // implemented; refusing them loudly beats silently opening the
        // link some other way than the flow asked for.
        Value::Mapping(map) => {
            let link = map
                .get(Value::String("link".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::InvalidValue {
                    field: "openLink".into(),
                    reason: "mapping form requires `link:`".into(),
                })?;
            for key in map.keys() {
                if let Some(k) = key.as_str().filter(|k| *k != "link") {
                    return Err(ParseError::InvalidValue {
                        field: "openLink".into(),
                        reason: format!(
                            "`{k}` is not supported; only `link:` — use the plain \
                             string form for a bare url"
                        ),
                    });
                }
            }
            Ok(Step::OpenLink(link.to_string()))
        }
        other => Err(ParseError::InvalidValue {
            field: "openLink".into(),
            reason: format!("expected a string url or {{link}} mapping, got {other:?}"),
        }),
    }
}

// KillApp accepts `killApp: "com.x"` (string short form) or
// `killApp: { appId: "com.x" }` (full form, for forward-compat with
// future scope fields). maestro currently only documents the bare
// string form but accepts either at parser level.
// Accept either bare `- clearAppData` (unit) or the
// map form with `launchArgs` / `launchEnv`. Bare form is a valid
// yaml value in serde_norway sense: the parent step-list entry is
// `- clearAppData` where the value under the step-name key is
// `null`. Map form is `- clearAppData: { launchArgs: [...], ... }`.
pub(crate) fn parse_clear_app_data(v: &Value) -> Result<Step, ParseError> {
    let mut launch_args: Vec<String> = Vec::new();
    let mut launch_env: std::collections::BTreeMap<String, String> = Default::default();
    match v {
        Value::Null => {}
        Value::Mapping(_) => {
            let map = v.as_mapping().expect("just matched");
            if let Some(args_v) = map
                .get(Value::String("launchArgs".into()))
                .or_else(|| map.get(Value::String("args".into())))
            {
                let arr = args_v
                    .as_sequence()
                    .ok_or_else(|| ParseError::InvalidValue {
                        field: "clearAppData.launchArgs".into(),
                        reason: format!("expected sequence, got {args_v:?}"),
                    })?;
                for item in arr {
                    let s = item.as_str().ok_or_else(|| ParseError::InvalidValue {
                        field: "clearAppData.launchArgs[]".into(),
                        reason: format!("expected string, got {item:?}"),
                    })?;
                    launch_args.push(s.to_string());
                }
            }
            if let Some(env_v) = map
                .get(Value::String("launchEnv".into()))
                .or_else(|| map.get(Value::String("env".into())))
            {
                let em = env_v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
                    field: "clearAppData.launchEnv".into(),
                    reason: format!("expected mapping, got {env_v:?}"),
                })?;
                for (k, v) in em {
                    let ks = k.as_str().ok_or_else(|| ParseError::InvalidValue {
                        field: "clearAppData.launchEnv key".into(),
                        reason: format!("expected string key, got {k:?}"),
                    })?;
                    let vs = v.as_str().ok_or_else(|| ParseError::InvalidValue {
                        field: format!("clearAppData.launchEnv.{ks}"),
                        reason: format!("expected string value, got {v:?}"),
                    })?;
                    launch_env.insert(ks.to_string(), vs.to_string());
                }
            }
        }
        other => {
            return Err(ParseError::InvalidValue {
                field: "clearAppData".into(),
                reason: format!("expected null (bare) or mapping, got {other:?}"),
            });
        }
    }
    Ok(Step::ClearAppData(crate::ClearAppDataArgs {
        launch_args,
        launch_env,
    }))
}

// ResetAppData shape:
//   - resetAppData: 'myapp://dev-mutate?action=reset'   # short
//   - resetAppData:                                        # map
//       via: url-scheme          # future-proofing; only 'url-scheme' today
//       url: 'myapp://dev-mutate?action=reset'
//       waitFor:
//         logLinePattern: '\[myapp-dev\] reset-complete token='
//         # OR: sleepMs: 500
//       timeoutMs: 5000

// `clearUserDefaults: { keys: [k1, k2], bundleId?: <id> }`.
// Deletes keys from the target app's NSUserDefaults (iOS). `bundleId`
// absent ⇒ the flow's resolved app id at runtime. Motivating case:
// neutralizing expo-dev-launcher's persisted deep-link replay.
pub(crate) fn parse_clear_user_defaults(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "clearUserDefaults".into(),
        reason: "expected a mapping with a `keys` list".into(),
    })?;
    let keys_val = map
        .get(Value::String("keys".into()))
        .ok_or_else(|| ParseError::MissingField("clearUserDefaults.keys".into()))?;
    let seq = keys_val
        .as_sequence()
        .ok_or_else(|| ParseError::InvalidValue {
            field: "clearUserDefaults.keys".into(),
            reason: "expected a list of key strings".into(),
        })?;
    let mut keys = Vec::with_capacity(seq.len());
    for item in seq {
        let s = item.as_str().ok_or_else(|| ParseError::InvalidValue {
            field: "clearUserDefaults.keys".into(),
            reason: format!("expected string key, got {item:?}"),
        })?;
        if s.is_empty() {
            return Err(ParseError::InvalidValue {
                field: "clearUserDefaults.keys".into(),
                reason: "empty key string".into(),
            });
        }
        keys.push(s.to_string());
    }
    if keys.is_empty() {
        return Err(ParseError::InvalidValue {
            field: "clearUserDefaults.keys".into(),
            reason: "keys list must not be empty".into(),
        });
    }
    let bundle_id = map
        .get(Value::String("bundleId".into()))
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(Step::ClearUserDefaults(crate::ClearUserDefaultsArgs {
        keys,
        bundle_id,
    }))
}

pub(crate) fn parse_reset_app_data(v: &Value) -> Result<Step, ParseError> {
    use smix_sdk::ResetAppDataWaitFor;
    match v {
        Value::String(url) => Ok(Step::ResetAppData(crate::ResetAppDataArgs {
            url: url.clone(),
            wait_for: None,
            timeout_ms: 5000,
        })),
        Value::Mapping(_) => {
            let map = v.as_mapping().expect("just matched");
            let url = map
                .get(Value::String("url".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::MissingField("resetAppData.url".into()))?
                .to_string();
            let timeout_ms = map
                .get(Value::String("timeoutMs".into()))
                .and_then(Value::as_u64)
                .unwrap_or(5000);
            let wait_for = if let Some(wf_v) = map.get(Value::String("waitFor".into())) {
                let wf_map = wf_v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
                    field: "resetAppData.waitFor".into(),
                    reason: format!("expected mapping, got {wf_v:?}"),
                })?;
                if let Some(pattern) = wf_map
                    .get(Value::String("logLinePattern".into()))
                    .and_then(Value::as_str)
                {
                    Some(ResetAppDataWaitFor::LogLinePattern(pattern.to_string()))
                } else if let Some(sleep_ms) = wf_map
                    .get(Value::String("sleepMs".into()))
                    .and_then(Value::as_u64)
                {
                    Some(ResetAppDataWaitFor::Sleep(sleep_ms))
                } else {
                    return Err(ParseError::InvalidValue {
                        field: "resetAppData.waitFor".into(),
                        reason: "expected either `logLinePattern` or `sleepMs`".into(),
                    });
                }
            } else {
                None
            };
            Ok(Step::ResetAppData(crate::ResetAppDataArgs {
                url,
                wait_for,
                timeout_ms,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "resetAppData".into(),
            reason: format!("expected string (short-form URL) or map, got {other:?}"),
        }),
    }
}

pub(crate) fn parse_kill_app(v: &Value) -> Result<Step, ParseError> {
    match v {
        // bare `- killApp` — the current app.
        Value::Null => Ok(Step::KillApp(crate::KillAppArgs { app_id: None })),
        Value::String(s) => Ok(Step::KillApp(crate::KillAppArgs {
            app_id: Some(s.clone()),
        })),
        Value::Mapping(_) => {
            let map = v.as_mapping().expect("just matched");
            let app_id = map
                .get(Value::String("appId".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::MissingField("killApp.appId".into()))?
                .to_string();
            Ok(Step::KillApp(crate::KillAppArgs {
                app_id: Some(app_id),
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "killApp".into(),
            reason: format!("expected string or map, got {other:?}"),
        }),
    }
}

// ClearState as an independent command (vs the launchApp child
// field that already exists). Accepts `clearState: { appId: "com.x" }`.
// maestro variant also accepts a bare `- clearState` when used inside
// `launchApp` (handled by parse_launch_app); the top-level form requires
// the appId.
pub(crate) fn parse_clear_state(v: &Value) -> Result<Step, ParseError> {
    // bare `- clearState` — the current app.
    if v.is_null() {
        return Ok(Step::ClearState(crate::ClearStateArgs { app_id: None }));
    }
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "clearState".into(),
        reason: "expected bare form or a mapping with `appId`".into(),
    })?;
    let app_id = map
        .get(Value::String("appId".into()))
        .and_then(Value::as_str)
        .ok_or_else(|| ParseError::MissingField("clearState.appId".into()))?
        .to_string();
    Ok(Step::ClearState(crate::ClearStateArgs {
        app_id: Some(app_id),
    }))
}

// Top-level `setPermissions: { camera: allow, location: deny, ... }`.
// Same inner parse as the launchApp.permissions sub-parameter.
// app_id is left None for the runtime to resolve from last_bundle.
pub(crate) fn parse_set_permissions(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "setPermissions".into(),
        reason: "expected a mapping (permission name → allow|deny|unset)".into(),
    })?;
    let mut permissions: Vec<(String, MaestroPermissionAction)> = Vec::with_capacity(map.len());
    for (k, val) in map.iter() {
        let name = k
            .as_str()
            .ok_or_else(|| ParseError::InvalidValue {
                field: "setPermissions".into(),
                reason: format!("permission name must be string, got {k:?}"),
            })?
            .to_string();
        let action = match val.as_str() {
            Some("allow") => MaestroPermissionAction::Allow,
            Some("deny") => MaestroPermissionAction::Deny,
            Some("unset") => MaestroPermissionAction::Unset,
            Some(other) => {
                return Err(ParseError::InvalidValue {
                    field: format!("setPermissions.{name}"),
                    reason: format!("expected 'allow'|'deny'|'unset', got {other:?}"),
                });
            }
            None => {
                return Err(ParseError::InvalidValue {
                    field: format!("setPermissions.{name}"),
                    reason: "action must be string".into(),
                });
            }
        };
        permissions.push((name, action));
    }
    if permissions.is_empty() {
        return Err(ParseError::InvalidValue {
            field: "setPermissions".into(),
            reason: "expected at least one permission entry".into(),
        });
    }
    Ok(Step::SetPermissions(crate::SetPermissionsArgs {
        app_id: None,
        permissions,
    }))
}
