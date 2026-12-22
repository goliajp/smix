//! Typing, keys and the clipboard, and the locale a selector is read in.

use crate::runtime::typed_into_mask::KeyEventsLeft;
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

    pub(crate) async fn run_input_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::InputSecret(args) => {
                let text = self.secret_value(&args.env)?;
                self.keep_secret(&text);
                let reads = args
                    .reads_secret
                    .as_deref()
                    .map(|env| self.secret_value(env))
                    .transpose()?;
                if let Some(reads) = &reads {
                    self.keep_secret(reads);
                }
                let into = args
                    .selector
                    .as_ref()
                    .map(|sel| self.desugar_localized_text(sel).into_owned());
                let ask = smix_sdk::TypedAsk {
                    reads,
                    secret: true,
                    key_events: args.force_key_events,
                };
                self.input_text(&text, into.as_ref(), "inputSecret", args.set, ask, warnings)
                    .await
            }
            Step::InputText(text) => {
                self.run_plain_input(text, None, None, false, false, warnings)
                    .await
            }
            Step::InputTextInto(args) => {
                self.run_plain_input(
                    &args.text,
                    args.reads.as_deref(),
                    Some(&args.selector),
                    false,
                    args.force_key_events,
                    warnings,
                )
                .await
            }
            Step::SetText(args) => {
                self.run_plain_input(
                    &args.text,
                    args.reads.as_deref(),
                    args.selector.as_ref(),
                    true,
                    false,
                    warnings,
                )
                .await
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
                let expanded = self.expand_template(text, "setClipboard", warnings)?;
                self.app.set_clipboard(&expanded).await?;
                Ok(RunStepReport::Ok)
            }
            Step::PasteText(args) => {
                let text = self.expand_typing_text(args.text.as_deref(), "pasteText", warnings)?;
                let reads =
                    self.expand_typing_text(args.reads.as_deref(), "pasteText.reads", warnings)?;
                let ask = self.typed_ask(text.as_deref(), reads, args.force_key_events);
                let done = self.app.paste_text(text.as_deref(), &ask).await;
                let left = KeyEventsLeft::of_paste(text.as_deref(), &ask);
                self.finish_typing(done, text.as_deref(), &ask, left, warnings)
                    .await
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
    async fn run_plain_input(
        &mut self,
        text: &str,
        reads: Option<&str>,
        selector: Option<&Selector>,
        set: bool,
        key_events: bool,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let text = self.expand_template(text, "inputText", warnings)?;
        let reads = self.expand_typing_text(reads, "inputText.reads", warnings)?;
        let ask = self.typed_ask(Some(&text), reads, key_events);
        let into = selector.map(|sel| self.desugar_localized_text(sel).into_owned());
        let verb = if set { "setText" } else { "inputText" };
        self.input_text(&text, into.as_ref(), verb, set, ask, warnings)
            .await
    }
}
