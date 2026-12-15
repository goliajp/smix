//! Typing, keys and the clipboard, and the locale a selector is read in.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// Desugar `Selector::LocalizedText` → `Selector::Text` using
    /// the adapter's `last_locale` state (updated by the last `launchApp`
    /// step's `-AppleLanguages` argument). Returns the picked text via
    /// `Cow::Owned(Selector::Text { ... })` when input is LocalizedText;
    /// borrows the original selector otherwise. Per debug/decomposition-
    /// before-attack: this is a deterministic transform with no fallback
    /// silent dropping — empty table is rejected at parse time, missing
    /// locale falls back to "en", missing "en" falls back to first table
    /// entry by BTreeMap iteration order (alphabetic, deterministic).
    pub(crate) fn desugar_localized_text<'sel>(
        &self,
        selector: &'sel Selector,
    ) -> std::borrow::Cow<'sel, Selector> {
        use std::borrow::Cow;
        if let Selector::LocalizedText {
            localized_text,
            modifiers,
        } = selector
        {
            let text = localized_text
                .get(&self.last_locale)
                .or_else(|| localized_text.get("en"))
                .or_else(|| localized_text.values().next())
                .cloned()
                .unwrap_or_default();
            return Cow::Owned(Selector::Text {
                text: Pattern::Text(text),
                modifiers: modifiers.clone(),
            });
        }
        // Chains too. A `fallback: [{localizedText: …}, {id: …}]` used
        // to leave the first layer un-desugared, so it matched nothing
        // and the chain quietly fell through to the second — the locale
        // the author wrote was never consulted.
        if let Selector::Fallback { fallback } = selector {
            let desugared: Vec<Selector> = fallback
                .iter()
                .map(|layer| self.desugar_localized_text(layer).into_owned())
                .collect();
            if desugared != *fallback {
                return Cow::Owned(Selector::Fallback {
                    fallback: desugared,
                });
            }
        }
        Cow::Borrowed(selector)
    }

    /// `sel` with the session's locale on every `ocrText` that named
    /// none — the locale the last `launchApp` set. Standalone or inside a
    /// chain.
    pub(crate) fn with_session_locale(&self, sel: &Selector) -> Selector {
        fn fill(sel: &mut Selector, locale: &str) {
            match sel {
                Selector::OcrText { locales, .. } if locales.is_empty() => {
                    *locales = vec![locale.to_string()];
                }
                Selector::Fallback { fallback } => {
                    for sub in fallback {
                        fill(sub, locale);
                    }
                }
                _ => {}
            }
        }
        let mut out = sel.clone();
        fill(&mut out, &self.last_locale);
        out
    }

    pub(crate) async fn run_input_step(&mut self, step: &Step) -> Result<RunStepReport, RunError> {
        match step {
            Step::InputSecret(crate::InputSecretArgs { selector, env, set }) => {
                let value = self.secret_value(env)?;
                if !self.secrets.contains(&value) {
                    self.secrets.push(value.clone());
                }
                let into = selector
                    .as_ref()
                    .map(|sel| self.desugar_localized_text(sel).into_owned());
                let target = self
                    .place_then_target(into.as_ref(), "inputSecret")
                    .await
                    .map_err(|e| match e {
                        RunError::Sdk(e) => RunError::Sdk(e.without_secret(&value)),
                        other => other,
                    })?;
                let ask = smix_sdk::TypedAsk {
                    reads: None,
                    secret: true,
                };
                let done = if *set {
                    self.app.set_text(&target, &value, &ask).await
                } else {
                    self.app.fill(&target, &value, &ask).await
                };
                done.map_err(|e| e.without_secret(&value))?;
                Ok(RunStepReport::Ok)
            }
            Step::InputText(s) => self.input_text(s, None, false).await,
            Step::InputTextInto(crate::InputTextIntoArgs { selector, text }) => {
                let into = self.desugar_localized_text(selector).into_owned();
                self.input_text(text, Some(&into), false).await
            }
            Step::SetText(crate::SetTextArgs { selector, text }) => {
                let into = selector
                    .as_ref()
                    .map(|s| self.desugar_localized_text(s).into_owned());
                self.input_text(text, into.as_ref(), true).await
            }
            Step::Back(opts) => {
                let result = self.app.go_back().await.map(|()| RunStepReport::Ok);
                block_outcome("back", opts, result.map_err(RunError::from))
            }
            Step::PressKeyCombo(combo) => {
                self.app.press_key_combo(combo).await?;
                Ok(RunStepReport::Ok)
            }
            Step::PressKey(key) => {
                // Every key goes to the device, the hardware buttons
                // included. Whether a device has a button is its own to
                // say: an Android runner presses lock and both volume
                // keys, and an iOS simulator's runner refuses them by
                // name. This used to skip the three for every device
                // with the simulator's reason.
                self.app.press_key(*key).await?;
                Ok(RunStepReport::Ok)
            }
            Step::EraseText(n) => {
                for _ in 0..*n {
                    self.app.press_key(KeyName::Delete).await?;
                }
                Ok(RunStepReport::Ok)
            }
            Step::HideKeyboard => {
                self.app.hide_keyboard().await?;
                Ok(RunStepReport::Ok)
            }
            Step::SetClipboard(text) => {
                let expanded = self.expand_template(text)?;
                self.app.set_clipboard(&expanded).await?;
                Ok(RunStepReport::Ok)
            }
            Step::PasteText(crate::PasteTextArgs { text }) => {
                let expanded = match text {
                    Some(t) => Some(self.expand_template(t)?),
                    None => None,
                };
                self.app
                    .paste_text(expanded.as_deref(), &smix_sdk::TypedAsk::default())
                    .await?;
                Ok(RunStepReport::Ok)
            }
            Step::CopyTextFrom(crate::CopyTextFromArgs { selector }) => {
                self.app
                    .copy_text_from(&self.desugar_localized_text(selector))
                    .await?;
                Ok(RunStepReport::Ok)
            }
            _ => unreachable!("run_step routes only input steps here"),
        }
    }
}
