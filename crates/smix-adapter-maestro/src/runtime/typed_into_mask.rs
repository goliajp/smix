//! What is typed into a masked field is kept like a secret, named or not.
//!
//! `inputText: { secret: … }` keeps a value out of everything a run writes.
//! A password typed as plain `inputText` did not get that, and it still
//! surfaced: a keyboard offered it back in its suggestion strip, and the
//! tree saved with the next failure carried it. The field says it masks —
//! by its role, or by showing only bullets — so the run can tell without
//! being told.

use smix_sdk::{A11yNode, ExpectationFailure, FailureCode, FailureInit, Role};

use super::{Adapter, RunError, RunStepReport, names_a_point_off_the_tree};
use crate::AppLike;
use smix_sdk::{Selector, TypedAsk};
use smix_selector_resolver::failure::typed_holds_secret;

/// What a masked field shows for each character: UIKit and Compose draw
/// `•`, some Android keyboards' fields `●`.
const BULLETS: [char; 2] = ['\u{2022}', '\u{25CF}'];

fn masks(n: &A11yNode) -> bool {
    n.role == Some(Role::SecureTextField)
        || [n.text.as_deref(), n.value.as_deref()]
            .into_iter()
            .flatten()
            .any(|t| !t.is_empty() && t.chars().all(|c| BULLETS.contains(&c)))
}

/// Whether the field holding the focus in `tree` masks what it holds.
pub(super) fn focus_masks(tree: &A11yNode) -> bool {
    (tree.has_focus && masks(tree)) || tree.children.iter().any(focus_masks)
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// The selector to type into for a step that names `into`, or nothing.
    ///
    /// A target the tree cannot read is a place rather than an element:
    /// tapped to take the focus, then typed where the focus went. One that
    /// is not there by the bound ends the step with nothing typed; the
    /// focus may be in any other field.
    pub(super) async fn place_then_target(
        &mut self,
        into: Option<&Selector>,
        verb: &str,
    ) -> Result<Selector, RunError> {
        let Some(named) = into else {
            return Ok(smix_sdk::focused());
        };
        if !names_a_point_off_the_tree(named) {
            return Ok(named.clone());
        }
        let bound = smix_driver::TargetLook::usual();
        let Some((nx, ny)) = self.point_for_unreadable(named, bound).await? else {
            return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!(
                    "{verb}: {} was not found ({}); nothing was typed",
                    smix_sdk::describe_selector(named),
                    smix_sdk::target_looked::for_how_long(bound)
                ),
                selector: Some(named.clone()),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            })));
        };
        self.app.tap_at_coord(nx, ny).await?;
        Ok(smix_sdk::focused())
    }

    pub(crate) fn typed_ask(&self, text: Option<&str>, reads: Option<String>) -> TypedAsk {
        let secret = [text, reads.as_deref()]
            .into_iter()
            .flatten()
            .any(|value| self.secrets.iter().any(|s| s == value));
        TypedAsk {
            reads,
            secret,
            ..Default::default()
        }
    }

    pub(crate) fn expand_typing_text(
        &self,
        value: Option<&str>,
    ) -> Result<Option<String>, RunError> {
        value.map(|value| self.expand_template(value)).transpose()
    }

    /// `inputText` and `setText`: into the focused field, or into `into`.
    pub(crate) async fn input_text(
        &mut self,
        text: &str,
        into: Option<&Selector>,
        verb: &str,
        set: bool,
        ask: TypedAsk,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let target = self.place_then_target(into, verb).await?;
        let done = if set {
            self.app.set_text(&target, text, &ask).await
        } else {
            self.app.fill(&target, text, &ask).await
        };
        self.finish_typing(done, Some(text), &ask, warnings).await
    }

    pub(crate) async fn finish_typing(
        &mut self,
        done: super::app_like::Typed,
        text: Option<&str>,
        ask: &TypedAsk,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        self.keep_if_masked([text, ask.reads.as_deref()]).await;
        let read = done.map_err(|e| {
            let e =
                smix_sdk::key_events_hint(e, self.app.platform(), "run with --force-key-events");
            let e = match text {
                Some(text) => e.without_typed(text),
                None => e,
            };
            self.without_secrets(e)
        })?;
        let read = if ask.secret || self.secrets.iter().any(|s| typed_holds_secret(&read, s)) {
            read.without_text()
        } else {
            read
        };
        if let Some(warning) = read.warning()
            && !self.typing_warnings.iter().any(|w| w == warning)
        {
            self.typing_warnings.push(warning.to_string());
            warnings.push(warning.to_string());
        }
        Ok(RunStepReport::Typed(read))
    }

    /// Keep the typed and expected texts as secrets if the focused field masks.
    async fn keep_if_masked(&mut self, values: [Option<&str>; 2]) {
        let has_new = values
            .into_iter()
            .flatten()
            .any(|value| !value.is_empty() && !self.secrets.iter().any(|s| s == value));
        if has_new && self.app.tree().await.is_ok_and(|t| focus_masks(&t)) {
            for value in values.into_iter().flatten().filter(|s| !s.is_empty()) {
                self.keep_secret(value);
            }
        }
    }

    pub(super) fn keep_secret(&mut self, value: &str) {
        if !self.secrets.iter().any(|s| s == value) {
            self.secrets.push(value.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(json: serde_json::Value) -> A11yNode {
        let mut base = serde_json::json!({
            "rawType": "other", "elementTypeRaw": 0,
            "bounds": {"x": 0, "y": 0, "w": 10, "h": 10},
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "children": [],
        });
        base.as_object_mut()
            .expect("object")
            .extend(json.as_object().expect("object").clone());
        serde_json::from_value(base).expect("a node")
    }

    fn screen(field: serde_json::Value) -> A11yNode {
        let mut root = node(serde_json::json!({}));
        root.children = vec![node(serde_json::json!({"text": "Sign in"})), node(field)];
        root
    }

    #[test]
    fn a_focused_field_showing_only_bullets_masks() {
        assert!(focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "text": "•••••••"})
        )));
        assert!(focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "value": "●●●●"})
        )));
    }

    #[test]
    fn a_focused_secure_field_masks_even_empty() {
        assert!(focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "role": "secureTextField"})
        )));
    }

    #[test]
    fn a_plain_focused_field_does_not() {
        assert!(!focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "text": "alice"})
        )));
        assert!(!focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "text": ""})
        )));
    }

    #[test]
    fn a_masked_field_without_the_focus_does_not() {
        // the value typed went to the focused field, not to this one
        assert!(!focus_masks(&screen(serde_json::json!({"text": "•••"}))));
    }
}
