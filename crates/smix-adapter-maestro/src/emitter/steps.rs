use super::*;

pub(super) fn emit_touch_step(step: &Step) -> Result<Value, EmitError> {
    match step {
        Step::TapOn(crate::TapOnArgs {
            selector,
            optional,
            dispatch,
        }) => {
            if *optional || dispatch.is_some() {
                return Err(EmitError::Unsupported { verb: "tapOn" });
            }
            Ok(single("tapOn", selector_to_maestro(selector)?))
        }
        Step::Swipe(crate::SwipeArgs { from, to }) => {
            let mut inner = Mapping::new();
            inner.insert(Value::String("from".into()), xy(*from));
            inner.insert(Value::String("to".into()), xy(*to));
            Ok(single("swipe", Value::Mapping(inner)))
        }
        Step::ScrollUntilVisible(crate::ScrollUntilVisibleArgs {
            selector,
            direction,
            until,
            opts,
        }) => {
            let mut inner = Mapping::new();
            inner.insert(
                Value::String("element".into()),
                selector_to_maestro(selector)?,
            );
            inner.insert(
                Value::String("direction".into()),
                Value::String(direction.clone()),
            );
            // Only what differs from the default, so an ordinary step
            // emits the two keys it always did.
            let defaults = smix_driver::ScrollUntil::default();
            if until.reach.visibility != defaults.reach.visibility {
                let percent = (until.reach.visibility * 100.0).round() as u64;
                inner.insert(
                    Value::String("visibilityPercentage".into()),
                    Value::Number(Number::from(percent)),
                );
            }
            if until.reach.center_element != defaults.reach.center_element {
                inner.insert(
                    Value::String("centerElement".into()),
                    Value::Bool(until.reach.center_element),
                );
            }
            if until.timeout != defaults.timeout {
                let ms = u64::try_from(until.timeout.as_millis()).unwrap_or(u64::MAX);
                inner.insert(
                    Value::String("timeout".into()),
                    Value::Number(Number::from(ms)),
                );
            }
            if let Some(label) = &opts.label {
                inner.insert(Value::String("label".into()), Value::String(label.clone()));
            }
            if opts.optional {
                inner.insert(Value::String("optional".into()), Value::Bool(true));
            }
            Ok(single("scrollUntilVisible", Value::Mapping(inner)))
        }
        Step::Scroll => Ok(Value::String("scroll".into())),
        _ => unreachable!("emit_touch_step routed a step it does not take"),
    }
}

pub(super) fn emit_input_step(step: &Step) -> Result<Value, EmitError> {
    match step {
        Step::InputText(s) => Ok(single("inputText", Value::String(s.clone()))),
        Step::InputTextInto(crate::InputTextIntoArgs { selector, text }) => {
            let id = match selector {
                Selector::Id { id, modifiers } if is_default_modifiers(modifiers) => id.clone(),
                _ => return Err(EmitError::Unsupported { verb: "inputText" }),
            };
            let mut inner = Mapping::new();
            inner.insert(Value::String("id".into()), Value::String(id));
            inner.insert(Value::String("text".into()), Value::String(text.clone()));
            Ok(single("inputText", Value::Mapping(inner)))
        }
        Step::SetText(..) => Err(EmitError::Unsupported { verb: "inputText" }),
        Step::Back(opts) if opts.is_default() => Ok(Value::String("back".into())),
        Step::Back(opts) => {
            let mut inner = Mapping::new();
            if let Some(label) = &opts.label {
                inner.insert(Value::String("label".into()), Value::String(label.clone()));
            }
            if opts.optional {
                inner.insert(Value::String("optional".into()), Value::Bool(true));
            }
            Ok(single("back", Value::Mapping(inner)))
        }
        Step::PressKey(k) => Ok(single("pressKey", Value::String(k.as_str().into()))),
        Step::PressKeyCombo(c) => Ok(single("pressKey", Value::String(c.to_string()))),
        Step::EraseText(n) => Ok(single("eraseText", Value::Number(Number::from(*n)))),
        Step::HideKeyboard => Ok(Value::String("hideKeyboard".into())),
        _ => unreachable!("emit_input_step routed a step it does not take"),
    }
}

pub(super) fn emit_assert_step(step: &Step) -> Result<Value, EmitError> {
    match step {
        Step::AssertVisible(crate::AssertVisibleArgs { selector }) => {
            Ok(single("assertVisible", selector_to_maestro(selector)?))
        }
        Step::RememberBounds(crate::RememberBoundsArgs { selector, name }) => {
            let mut inner = selector_mapping(selector)?;
            inner.insert(Value::String("as".into()), Value::String(name.clone()));
            Ok(single("rememberBounds", Value::Mapping(inner)))
        }
        Step::NeverVisible(crate::NeverVisibleArgs {
            selector,
            during,
            opts,
        }) => {
            let mut inner = selector_mapping(selector)?;
            let steps = during
                .iter()
                .map(emit_step)
                .collect::<Result<Vec<_>, _>>()?;
            inner.insert(Value::String("during".into()), Value::Sequence(steps));
            if opts.optional {
                inner.insert(Value::String("optional".into()), Value::Bool(true));
            }
            Ok(single("neverVisible", Value::Mapping(inner)))
        }
        Step::Stays(crate::StaysArgs {
            condition,
            span,
            opts,
        }) => stays::emit_stays(condition, span, opts),
        Step::ExtendedWaitUntilShown(crate::ExtendedWaitUntilShownArgs { shown, timeout_ms }) => {
            stays::emit_wait_shown(shown, *timeout_ms)
        }
        Step::AssertBoundsUnchanged(crate::AssertBoundsUnchangedArgs {
            selector,
            was,
            within_dp,
        }) => {
            let mut inner = selector_mapping(selector)?;
            inner.insert(Value::String("was".into()), Value::String(was.clone()));
            if *within_dp != 0.0 {
                inner.insert(
                    Value::String("within".into()),
                    Value::Number(Number::from(*within_dp)),
                );
            }
            Ok(single("assertBoundsUnchanged", Value::Mapping(inner)))
        }
        Step::AssertVideo(crate::AssertVideoArgs {
            selector,
            playing,
            within_ms,
        }) => {
            let mut inner = selector_mapping(selector)?;
            inner.insert(
                Value::String("within".into()),
                Value::Number(Number::from(*within_ms)),
            );
            Ok(single(video_verb(*playing), Value::Mapping(inner)))
        }
        Step::AssertNotVisible(crate::AssertNotVisibleArgs { selector }) => {
            Ok(single("assertNotVisible", selector_to_maestro(selector)?))
        }
        Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
            selector,
            timeout_ms,
            expect_visible,
        }) => {
            let arm = if *expect_visible {
                "visible"
            } else {
                "notVisible"
            };
            let mut inner = Mapping::new();
            inner.insert(Value::String(arm.into()), selector_to_maestro(selector)?);
            inner.insert(
                Value::String("timeout".into()),
                Value::Number(Number::from(*timeout_ms)),
            );
            Ok(single("extendedWaitUntil", Value::Mapping(inner)))
        }
        Step::WaitForAnimationToEnd(crate::WaitForAnimationToEndArgs { ceiling_ms }) => {
            let mut inner = Mapping::new();
            inner.insert(
                Value::String("timeout".into()),
                Value::Number(Number::from(*ceiling_ms)),
            );
            Ok(single("waitForAnimationToEnd", Value::Mapping(inner)))
        }
        _ => unreachable!("emit_assert_step routed a step it does not take"),
    }
}

pub(super) fn emit_app_step(step: &Step) -> Result<Value, EmitError> {
    match step {
        Step::Optional(inner) => {
            let Value::Mapping(mut step) = emit_step(inner)? else {
                return Err(EmitError::Unsupported {
                    verb: step_verb(inner),
                });
            };
            for (_, body) in step.iter_mut() {
                if let Value::String(text) = body {
                    let mut m = Mapping::new();
                    m.insert(Value::String("text".into()), Value::String(text.clone()));
                    *body = Value::Mapping(m);
                }
                let Value::Mapping(m) = body else {
                    return Err(EmitError::Unsupported {
                        verb: step_verb(inner),
                    });
                };
                m.insert(Value::String("optional".into()), Value::Bool(true));
            }
            Ok(Value::Mapping(step))
        }
        Step::StopApp => Ok(Value::String("stopApp".into())),
        Step::LaunchApp(crate::LaunchAppArgs {
            app_id,
            clear_state,
            clear_keychain,
            permissions,
            arguments,
            stop_app,
            wait_for_interactive_ms,
        }) => {
            let mut inner = Mapping::new();
            inner.insert(Value::String("appId".into()), Value::String(app_id.clone()));
            inner.insert(
                Value::String("clearState".into()),
                Value::Bool(*clear_state),
            );
            inner.insert(
                Value::String("clearKeychain".into()),
                Value::Bool(*clear_keychain),
            );
            inner.insert(Value::String("stopApp".into()), Value::Bool(*stop_app));
            if !arguments.is_empty() {
                inner.insert(
                    Value::String("arguments".into()),
                    Value::Sequence(arguments.iter().map(|a| Value::String(a.clone())).collect()),
                );
            }
            if !permissions.is_empty() {
                let mut perms = Mapping::new();
                for (name, action) in permissions {
                    perms.insert(
                        Value::String(name.clone()),
                        Value::String(permission_action(*action).into()),
                    );
                }
                inner.insert(Value::String("permissions".into()), Value::Mapping(perms));
            }
            if let Some(ms) = wait_for_interactive_ms {
                inner.insert(
                    Value::String("waitForInteractiveMs".into()),
                    Value::Number(Number::from(*ms)),
                );
            }
            Ok(single("launchApp", Value::Mapping(inner)))
        }
        _ => unreachable!("emit_app_step routed a step it does not take"),
    }
}
