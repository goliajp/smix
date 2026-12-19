//! A fill of a named field through a language binding, the same on both
//! platforms: the field is emptied, the text typed, the reading returned.

use smix_error::{Cause, FailureCode, mask_declared_secret, mask_secret};
use smix_runner_client::typed_answer::{FOCUS_NOT_IN_TARGET, FOCUS_NOT_SEEN, TypedAnswer};
use smix_runner_client::{FILL_PACE, input_text_fits};
use smix_runner_wire::typed::{
    ClearRead, Cleared, Held, Tapped, TappedSaid, TypedAsk, TypedFacts, TypedRead,
};
use smix_selector::{Selector, True};
use smix_selector_resolver::failure::{ExpectationFailure, typed_without_secret};

use super::{BindingDriver, BindingFailure};
use crate::cleared_first::ClearedFirst;
use crate::looked::TYPED;
use crate::{Platform, focus_not_taken, typed};

const VERB: &str = "fill";
/// Android types only into a focused field, so inputText is no way round it.
const ANDROID_NOT_FOCUSED: &str = "check that nothing covers the field and that it is editable";
const IOS_NOT_FOCUSED: &str = "check that nothing covers the field and that it is editable. To type \
                               into a field whose focus the accessibility tree does not report, tap \
                               it and call inputText; that types after what the field holds. The \
                               bindings have no --force-key-events.";

/// What a binding names its field by; an empty identifier names nothing, and
/// nothing is sent for it.
pub(super) fn named(tapped_id: &str) -> Result<Tapped, BindingFailure> {
    Tapped::of(tapped_id, "", None).ok_or_else(|| BindingFailure {
        message:
            "fill: the element that matched has no identifier, and this binding names a field \
                  by its identifier. To type where the keyboard focus is, use inputText"
                .to_string(),
        code: FailureCode::ElementNotFound,
        cause: Cause::Flow,
        hint: None,
    })
}

pub(super) fn by_id(id: &str) -> Selector {
    Selector::Id {
        id: id.to_string(),
        modifiers: Default::default(),
    }
}

struct Fill<'a> {
    field: Selector,
    tapped: Tapped,
    text: &'a str,
    ask: &'a TypedAsk,
}

/// `e`, a failure of typing `text` for `ask`, with a declared secret masked.
pub(super) fn secret_unsaid(
    e: ExpectationFailure,
    text: &str,
    ask: &TypedAsk,
) -> ExpectationFailure {
    ask.secrets(text)
        .fold(e, |e, secret| e.without_secret(secret))
}

/// [`secret_unsaid`] for `f`, a runner error in its own words.
pub(super) fn secret_unsaid_in_words(
    f: BindingFailure,
    text: &str,
    ask: &TypedAsk,
) -> BindingFailure {
    let unsaid = |words: &str| {
        ask.secrets(text).fold(words.to_string(), |words, secret| {
            mask_declared_secret(&words, secret)
        })
    };
    BindingFailure {
        message: unsaid(&f.message),
        hint: f.hint.as_deref().map(unsaid),
        ..f
    }
}

impl Fill<'_> {
    fn failed(&self, e: ExpectationFailure) -> BindingFailure {
        secret_unsaid(e.without_typed(self.text), self.text, self.ask).into()
    }

    /// `f`, a runner error in its own words.
    fn runner_failed(&self, f: BindingFailure) -> BindingFailure {
        let unsaid = |words: &str| mask_secret(words, self.text);
        let f = BindingFailure {
            message: unsaid(&f.message),
            hint: f.hint.as_deref().map(unsaid),
            ..f
        };
        secret_unsaid_in_words(f, self.text, self.ask)
    }

    fn reads_empty(&self) -> bool {
        self.text.is_empty() && self.ask.reads.as_deref().is_none_or(str::is_empty)
    }
}

/// A focus refusal with the advice a binding's caller can follow.
fn not_focused(mut e: ExpectationFailure, on: Platform) -> ExpectationFailure {
    let advice = match on {
        Platform::Ios => IOS_NOT_FOCUSED,
        Platform::Android => ANDROID_NOT_FOCUSED,
    };
    e.hint = Some(advice.to_string());
    e
}

impl BindingDriver {
    /// Empty the field the caller tapped, type `text` into it, and say what
    /// it read back.
    ///
    /// `tapped_id` names that field; with an empty one nothing is sent.
    /// Nothing is typed when the runner still saw text in the field after
    /// clearing it, or did not see the keyboard focus in it. A runner older
    /// than this library can type without seeing it there: unless the
    /// reading's focus judgment is `in` or `inBox`, the text may then have
    /// gone to another field, and the reading is not `matched`.
    pub async fn fill(
        &self,
        tapped_id: &str,
        text: &str,
        ask: &TypedAsk,
    ) -> Result<TypedRead, BindingFailure> {
        let fill = Fill {
            tapped: named(tapped_id)?,
            field: by_id(tapped_id),
            text,
            ask,
        };
        match self.platform().await? {
            Platform::Ios => self.fill_in_one(&fill).await,
            Platform::Android => self.clear_then_type(&fill).await,
        }
    }

    /// Which platform's runner answers, asked once a session.
    async fn platform(&self) -> Result<Platform, BindingFailure> {
        self.platform
            .get_or_try_init(|| async {
                let said = self.told(self.runner.identity().await).await;
                let runner = said.map_err(|f| BindingFailure {
                    message: format!("{VERB}: nothing was cleared or typed: {}", f.message),
                    ..f
                })?;
                Ok(if runner.is_android() {
                    Platform::Android
                } else {
                    Platform::Ios
                })
            })
            .await
            .copied()
    }

    async fn fill_in_one(&self, fill: &Fill<'_>) -> Result<TypedRead, BindingFailure> {
        let focused = Selector::Focused {
            focused: True(true),
        };
        let sent = self
            .runner
            .fill_paced(
                &focused,
                fill.text,
                fill.ask,
                &TYPED,
                None,
                true,
                FILL_PACE,
                Some(&fill.tapped),
            )
            .await;
        if let Err(e) = &sent
            && let Some(saw) = focus_not_taken::runner_saw(e)
        {
            let now = self.screen(fill.ask).await;
            let e = focus_not_taken::failure(&fill.field, &saw, now.as_ref(), "typed");
            return Err(fill.failed(not_focused(e, Platform::Ios)));
        }
        let answer = self.told(sent).await.map_err(|f| fill.runner_failed(f))?;
        if let Some(e) = self.focus_refused(fill, &answer, Platform::Ios).await {
            return Err(fill.failed(e));
        }
        self.read(fill, "/fill", answer).map_err(|e| fill.failed(e))
    }

    async fn clear_then_type(&self, fill: &Fill<'_>) -> Result<TypedRead, BindingFailure> {
        // once the clear is sent, what the field held is gone
        self.told(input_text_fits(fill.text, &TYPED, Some(&fill.tapped)))
            .await?;
        let (first, masked) = self.clear_first(fill).await?;
        if fill.reads_empty() {
            return Ok(emptied(&first.cleared, masked, fill.ask));
        }
        let refused = |e| fill.failed(first.told_in(VERB, e, fill.ask.secret));
        let sent = self
            .runner
            .input_text(fill.text, fill.ask, &TYPED, Some(&fill.tapped))
            .await;
        if let Err(e) = &sent
            && let Some(saw) = focus_not_taken::no_focused_field(e)
        {
            let now = self.screen(fill.ask).await;
            let e = focus_not_taken::failure(&fill.field, saw, now.as_ref(), "typed");
            return Err(refused(not_focused(e, Platform::Android)));
        }
        let answer = self.told(sent).await.map_err(|f| {
            let message = first.told_after(f.message);
            fill.runner_failed(BindingFailure { message, ..f })
        })?;
        if let Some(e) = self.focus_refused(fill, &answer, Platform::Android).await {
            return Err(refused(e));
        }
        self.read(fill, "/input-text", first.carried_into(answer))
            .map_err(|e| fill.failed(first.told_beside(e)))
    }

    /// The clear, read, and whether the field masks; a failure where nothing
    /// may be typed after it.
    async fn clear_first(&self, fill: &Fill<'_>) -> Result<(ClearedFirst, bool), BindingFailure> {
        let sent = self
            .runner
            .clear_text(fill.ask, &TYPED, Some(&fill.tapped))
            .await;
        let answer = self.told(sent).await.map_err(|f| fill.runner_failed(f))?;
        if let Some(e) = self.focus_refused(fill, &answer, Platform::Android).await {
            return Err(fill.failed(e));
        }
        if answer.no_field_to_clear() {
            let now = self.screen(fill.ask).await;
            let e = focus_not_taken::no_field_to_clear("clear", &fill.field, &answer, now.as_ref());
            return Err(fill.failed(not_focused(e, Platform::Android)));
        }
        let masked = answer.masked == Some(true);
        let (route, said) = ("/clear-text", TappedSaid::Sent);
        let field = Some(&fill.field);
        typed::cleared_of(VERB, route, field, answer.clone(), fill.ask, said)
            .map(|cleared| ClearedFirst::of(cleared, answer, said))
            .and_then(|first| first.typing_goes_on(VERB, &fill.field))
            .map(|first| (first, masked))
            .map_err(|e| fill.failed(e))
    }

    async fn focus_refused(
        &self,
        fill: &Fill<'_>,
        answer: &TypedAnswer,
        on: Platform,
    ) -> Option<ExpectationFailure> {
        if !matches!(
            answer.error.as_deref(),
            Some(FOCUS_NOT_IN_TARGET | FOCUS_NOT_SEEN)
        ) {
            return None;
        }
        let now = self.screen(fill.ask).await;
        let e = focus_not_taken::refused(VERB, &fill.field, answer, now.as_ref());
        if answer.shared_name == Some(true) {
            return Some(e);
        }
        Some(not_focused(e, on))
    }

    fn read(
        &self,
        fill: &Fill<'_>,
        route: &str,
        answer: TypedAnswer,
    ) -> Result<TypedRead, ExpectationFailure> {
        let field = Some(&fill.field);
        typed::read_of(VERB, route, field, answer, fill.ask, TappedSaid::Sent)
            .map(|read| fill.ask.secrets(fill.text).fold(read, typed_without_secret))
    }
}

/// The reading of a fill with no text, made of its clear.
fn emptied(cleared: &Cleared, masked: bool, ask: &TypedAsk) -> TypedRead {
    let facts = |after| TypedFacts {
        before: cleared.before.clone(),
        after,
        secret: ask.secret,
        ..TypedFacts::default()
    };
    let read = match &cleared.after {
        ClearRead::Matched => TypedRead::matched(facts(Some(Held::shown(0, masked, None)))),
        ClearRead::Unread { reason, why } => {
            TypedRead::unread_for(facts(None), reason, why.clone())
        }
    };
    match cleared.focus_judged {
        Some(judged) => read.with_focus_judged(judged),
        None => read,
    }
}
