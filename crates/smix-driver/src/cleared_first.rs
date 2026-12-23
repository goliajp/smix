//! The clear an Android fill makes before it types: a request of its own,
//! whose judgement and counts the fill's result has to keep.

use smix_runner_client::typed_answer::{FOCUS_LEFT, TypedAnswer};
use smix_runner_wire::ReadOutcome;
use smix_runner_wire::typed::{
    ClearRead, Cleared, ClearedBy, FOCUS_NOT_JUDGED, TappedSaid, TypedRead,
};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::android_aim::FocusRect;
use crate::typed::target_unjudged;

/// A clear that was made, and what its runner said of it.
pub(crate) struct ClearedFirst {
    pub(crate) cleared: Cleared,
    /// a target was sent and the runner did not say the focus was in it
    unjudged: bool,
    /// the runner's word for the focus, known to this host or not
    word: Option<String>,
    clears: u32,
    /// the runner's word for how the field was emptied
    by: Option<String>,
    lost: Option<Lost>,
    /// where the runner said the field is once it was emptied
    pub(crate) rect: Option<FocusRect>,
}

struct Lost {
    word: String,
    // the client leaves it out of a secret's answer
    saw: Option<String>,
}

impl ClearedFirst {
    /// `cleared` is what `answer` was read as.
    pub(crate) fn of(cleared: Cleared, answer: TypedAnswer, tapped: TappedSaid) -> Self {
        // what a runner that does not count its clears says of one it did not need
        let made = u32::from(answer.method.as_deref() != Some("already-empty"));
        ClearedFirst {
            cleared,
            unjudged: target_unjudged(&answer, tapped),
            clears: answer.clears.unwrap_or(made),
            lost: answer.clear_lost_its_field().map(|word| Lost {
                word: word.to_string(),
                saw: answer.saw.clone(),
            }),
            word: answer.focus_judged,
            by: answer.method,
            rect: answer.cleared_rect.map(|[x, y, w, h]| (x, y, w, h)),
        }
    }

    /// Typing goes on after this clear, unless it lost the field.
    pub(crate) fn typing_goes_on(
        self,
        verb: &str,
        selector: &Selector,
    ) -> Result<Self, ExpectationFailure> {
        let Some(lost) = &self.lost else {
            return Ok(self);
        };
        let held = match &self.cleared.before {
            Some(held) => format!("the field held {} characters and was", held.chars),
            None => "the field was".to_string(),
        };
        let went = if lost.word == FOCUS_LEFT {
            "before the focus left it"
        } else {
            "before it could be read back"
        };
        let saw = lost.saw.as_ref().map(|s| format!(": {s}"));
        Err(ExpectationFailure::new(FailureInit {
            code: Some(smix_error::FailureCode::AssertionFailed),
            message: format!(
                "{verb}: {held} cleared {} time(s) {went}; nothing was typed{}",
                self.clears,
                saw.unwrap_or_default()
            ),
            selector: Some(selector.clone()),
            ..FailureInit::caused_by(smix_error::FailureCode::AssertionFailed.usual_cause())
        }))
    }

    /// The typing answer with what the clear read: what the field held
    /// first, and the clear's word where the runner judged no focus for it,
    /// since what was typed after it is then not known to be in the field.
    pub(crate) fn carried_into(&self, mut answer: TypedAnswer) -> TypedAnswer {
        if let Some(held) = &self.cleared.before {
            answer.before_length = Some(held.chars);
        }
        if self.unjudged {
            answer.focus_judged.clone_from(&self.word);
        }
        answer.cleared_by.clone_from(&self.by);
        answer
    }

    /// `e`, a refusal to type that followed this clear: nothing was typed,
    /// and the field is not what it was. A field already empty had nothing
    /// sent to it, and then `e` is the whole of it.
    pub(crate) fn told_in(
        &self,
        verb: &str,
        mut e: ExpectationFailure,
        secret: bool,
    ) -> ExpectationFailure {
        if self.clears == 0 {
            return e;
        }
        let now = self.what_it_did();
        e.message = self.told_after(e.message);
        let refused = TypedRead::refused_after_clear(
            self.cleared.before.clone(),
            self.clears,
            secret,
            format!("nothing was typed. {now}"),
        );
        e.typed = Some(self.said_in(refused));
        e.typed_verb = Some(verb.to_string());
        e
    }

    /// `read`, a reading no keys were typed for, with how the field was emptied.
    pub(crate) fn said_in(&self, read: TypedRead) -> TypedRead {
        match self.by.as_deref().and_then(ClearedBy::of_wire) {
            Some(by) => read.with_cleared_by(by, false),
            None => read,
        }
    }

    /// `e`, any other failure of the typing that followed this clear. A
    /// reading that differs says what the field holds now, and stands as it is.
    pub(crate) fn told_beside(&self, mut e: ExpectationFailure) -> ExpectationFailure {
        let differs = |typed: &TypedRead| typed.read_outcome() == ReadOutcome::Differs;
        if !e.typed.as_ref().is_some_and(differs) {
            e.message = self.told_after(e.message);
        }
        e
    }

    /// `said`, the words of a typing request that failed after this clear,
    /// with what the clear did. Nothing is said of the text: the runner may
    /// have typed it before the request failed.
    pub(crate) fn told_after(&self, said: String) -> String {
        if self.clears == 0 {
            return said;
        }
        let end = if said.ends_with('.') { "" } else { "." };
        format!("{said}{end} {}", self.what_it_did())
    }

    fn what_it_did(&self) -> String {
        let before = self.cleared.before.as_ref();
        let held = before.map(|h| format!(": it held {} characters", h.chars));
        let done = match &self.cleared.after {
            ClearRead::Matched => "emptied first",
            ClearRead::Unread { reason, .. } if reason == FOCUS_NOT_JUDGED => {
                "cleared first and read empty, but the runner did not say the keyboard focus \
                 was in the target"
            }
            ClearRead::Unread { .. } => "cleared first and not seen empty",
        };
        format!("The field was {done}{}", held.unwrap_or_default())
    }
}

/// The answer of a fill that cleared first, with what the clear read.
pub(crate) fn carried(first: Option<&ClearedFirst>, answer: TypedAnswer) -> TypedAnswer {
    match first {
        Some(first) => first.carried_into(answer),
        None => answer,
    }
}
