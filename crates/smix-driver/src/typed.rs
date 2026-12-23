//! What a runner's answer to typing into a field becomes: the one place
//! a fill's reading is judged, on both platforms and the binding.

use smix_runner_client::RunnerTransportError;
use smix_runner_client::typed_answer::{FIELD_LEFT, FOCUS_LEFT, LEFT_OUT, TypedAnswer};
use smix_runner_wire::ReadOutcome;
use smix_runner_wire::typed::{
    ClearedBy, FOCUS_NOT_JUDGED, FocusJudged, FocusNotJudged, Held, IdentifiedBy, TappedSaid,
    TypedAsk, TypedFacts, TypedRead, focus_judged_of,
};
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::ExpectationFailure;

#[path = "typed_failure.rs"]
mod failure;
pub(crate) use failure::unsaid;
use failure::{differs_failure, unread_failure};

#[path = "typed_forced.rs"]
mod forced;
use forced::{AskedBy, forced_why, went_on_unjudged};

#[path = "typed_clear.rs"]
mod clear;
pub(crate) use clear::cleared_of;

const TEXT_DID_NOT_LAND: &str = "text_did_not_land";
const FIELD_NOT_EMPTY: &str = "field_not_empty";
pub(crate) const FOCUS_MOVED: &str = "focus_moved";
const CLEAR_TEXT: &str = "/clear-text";
/// The `method` of an `/input-text` whose text went in as keys.
const TYPED_BY_KEYS: &str = "type";
const STILL_CHANGING: &str = "still_changing";

pub(crate) fn older_runner_hint() -> String {
    format!(
        "the runner on this port is older than this smix: replace it with {}",
        smix_runner_wire::bring_up::REPLACE_RUNNER
    )
}

/// What a reading is, before the focus note is applied to it.
enum Judged {
    Stands(TypedRead),
    Differs(TypedRead),
    Stopped(TypedRead),
    NotEmpty(TypedRead),
    Refused(RunnerTransportError, Option<String>),
}

/// What an answer says of the focus, put on every reading made of it.
struct Focus {
    note: Option<FocusNotJudged>,
    word: Option<FocusJudged>,
    /// a target was sent and the runner did not say the focus was in it
    unjudged: bool,
    /// the answer has no word for the focus, or one a runner of this smix
    /// refuses with, which the reading's hint puts down to an older runner
    older: bool,
    said: String,
    /// why an unjudged reading is unread, when the keys were sent in
    /// key-events mode on iOS, which then sends them without a judgement
    forced: Option<String>,
    /// how the field was emptied first, and whether keys followed
    cleared: Option<(ClearedBy, bool)>,
}

/// Whether a target was sent and the runner did not say the focus was in it.
pub(crate) fn target_unjudged(answer: &TypedAnswer, tapped: TappedSaid) -> bool {
    let word = answer.focus_judged.as_deref();
    let judged = word.and_then(FocusJudged::of_wire);
    tapped.target_sent() && !judged.is_some_and(FocusJudged::judged)
}

impl Focus {
    fn of(answer: &TypedAnswer, selector: Option<&Selector>, tapped: TappedSaid) -> Self {
        let (note, word) = focus_judged_of(tapped, answer.focus_judged.as_deref());
        let unjudged = target_unjudged(answer, tapped);
        Focus {
            note,
            word,
            unjudged,
            older: unjudged && answer.focus_judged.is_none(),
            said: selector.map(describe_selector).unwrap_or_default(),
            forced: None,
            cleared: None,
        }
    }

    fn noted(&self, typed: TypedRead) -> TypedRead {
        let typed = match self.cleared {
            Some((by, keys)) => typed.with_cleared_by(by, keys),
            None => typed,
        };
        let typed = match self.note {
            Some(why) => typed.with_focus_not_judged(why, &self.said),
            None => typed,
        };
        match self.word {
            Some(word) => typed.with_focus_judged(word),
            None => typed,
        }
    }

    /// The reading of a field nobody saw the focus in: what it reads now
    /// can be another field's, so it is not said.
    fn unread(&self, facts: TypedFacts) -> TypedRead {
        let mut why = self
            .forced
            .clone()
            .unwrap_or_else(|| "the keys may have been sent".to_string());
        if self.older {
            why.push_str("; ");
            why.push_str(&older_runner_hint());
        }
        let facts = TypedFacts {
            after: None,
            ..facts
        };
        self.noted(TypedRead::unread_for(facts, FOCUS_NOT_JUDGED, why))
    }

    /// The same, for an answer of `route` to `ask`. A runner of this smix
    /// refuses where no node carries what was tapped, where nothing that
    /// takes text lies under the box it was sent and where no element holds
    /// the focus; only iOS in key-events mode goes on there, so such a word
    /// in any other answer is an older runner's.
    fn on(mut self, route: &str, answer: &TypedAnswer, ask: &TypedAsk, asked_by: AskedBy) -> Self {
        let forced = went_on_unjudged(route, answer, ask);
        let word = answer.focus_judged.as_deref();
        let refused_here = matches!(
            word.and_then(FocusJudged::of_wire),
            Some(
                FocusJudged::TappedNotSeen
                    | FocusJudged::BoxHoldsNoField
                    | FocusJudged::NoFocusSeen
            )
        );
        self.older |= self.unjudged && refused_here && !forced;
        if forced && self.unjudged {
            self.forced = Some(forced_why(route, &self.said, answer, asked_by));
        }
        let by = if route == CLEAR_TEXT {
            &answer.method
        } else {
            &answer.cleared_by
        };
        let by = by.as_deref().and_then(ClearedBy::of_wire);
        self.cleared = by.map(|by| (by, answer.method.as_deref() == Some(TYPED_BY_KEYS)));
        self
    }
}

/// What `answer` means for a fill: a reading that stands, or the failure
/// it is. `route` is the one that answered; `tapped` is what the driver
/// did about the element it tapped. Where a target was sent, the value
/// read is the field's only when the runner judged the focus to be in it.
pub(crate) fn read_of(
    verb: &str,
    route: &str,
    selector: Option<&Selector>,
    answer: TypedAnswer,
    ask: &TypedAsk,
    tapped: TappedSaid,
) -> Result<TypedRead, ExpectationFailure> {
    let focus = Focus::of(&answer, selector, tapped).on(route, &answer, ask, AskedBy::Option);
    read_with(focus, verb, route, selector, answer, ask)
}

/// [`read_of`] for a language binding, which has no option to name.
pub(crate) fn read_for_a_binding(
    verb: &str,
    route: &str,
    selector: Option<&Selector>,
    answer: TypedAnswer,
    ask: &TypedAsk,
    tapped: TappedSaid,
) -> Result<TypedRead, ExpectationFailure> {
    let focus = Focus::of(&answer, selector, tapped).on(route, &answer, ask, AskedBy::Binding);
    read_with(focus, verb, route, selector, answer, ask)
}

fn read_with(
    focus: Focus,
    verb: &str,
    route: &str,
    selector: Option<&Selector>,
    answer: TypedAnswer,
    ask: &TypedAsk,
) -> Result<TypedRead, ExpectationFailure> {
    let noted = |typed: TypedRead| focus.noted(typed);
    let sent = facts(&answer, ask);
    match judge(route, answer, ask) {
        Judged::Stands(typed) if focus.unjudged && unjudged_reading(&typed) => {
            Ok(focus.unread(sent))
        }
        Judged::Differs(_) if focus.unjudged => Ok(focus.unread(sent)),
        Judged::Stands(typed) => Ok(noted(typed)),
        Judged::Differs(typed) => Err(differs_failure(verb, selector, noted(typed), ask)),
        Judged::Stopped(typed) => {
            let typed = noted(typed);
            let message = format!(
                "{verb}: typing stopped before all the text was sent: {}",
                typed.why().unwrap_or_default()
            );
            Err(unread_failure(verb, selector, typed, message))
        }
        Judged::NotEmpty(typed) => {
            let typed = noted(typed);
            let message = typed.sentence(verb);
            Err(unread_failure(verb, selector, typed, message))
        }
        Judged::Refused(e, hint) => {
            let mut failure = crate::transport_to_failure(e);
            failure.hint = hint.or(failure.hint);
            Err(failure)
        }
    }
}

/// A reading that says the field matched, or that the runner did not
/// judge the focus: neither may stand where the focus was not judged.
fn unjudged_reading(typed: &TypedRead) -> bool {
    typed.read_outcome() == ReadOutcome::Matched || typed.unread_because() == Some(FOCUS_NOT_JUDGED)
}

fn judge(route: &str, answer: TypedAnswer, ask: &TypedAsk) -> Judged {
    let error = answer.error.clone();
    let outcome = answer.read_outcome.clone();
    match (error.as_deref(), outcome.as_deref()) {
        (Some(TEXT_DID_NOT_LAND), Some("differs")) => {
            Judged::Differs(TypedRead::differs(facts(&answer, ask)))
        }
        (Some(TEXT_DID_NOT_LAND | FOCUS_LEFT | FIELD_LEFT), Some("unread")) => {
            Judged::Stopped(unread_of(&answer, ask))
        }
        (Some(FIELD_NOT_EMPTY), _) => {
            let masked = hidden(&answer, ask);
            let remains = answer
                .remains_length
                .map(|n| Held::shown(n, masked.0, kept(answer.remains_text.clone(), masked)));
            let typed =
                TypedRead::not_empty(facts(&answer, ask), remains, answer.clears.unwrap_or(0));
            Judged::NotEmpty(typed)
        }
        (None, Some("matched")) if answer.ok == Some(true) => {
            Judged::Stands(TypedRead::matched(facts(&answer, ask)))
        }
        (None, Some("unread")) if answer.ok == Some(true) => {
            Judged::Stands(unread_of(&answer, ask))
        }
        // a runner that predates the read says nothing of the field, with
        // `ok:true` or, on iOS, with no `ok` at all
        (None, None) if answer.ok != Some(false) => Judged::Stands(TypedRead::older_runner()),
        (None, None) if answer.ok == Some(false) => Judged::Refused(
            RunnerTransportError::refused(route),
            Some(older_runner_hint()),
        ),
        // the focus refusal (`focus_not_in_target`) is mapped by the drivers
        // before this, with the screen; given here it is still never a
        // reading that stands
        _ => Judged::Refused(refusal(route, &answer, ask), None),
    }
}

fn refusal(route: &str, answer: &TypedAnswer, ask: &TypedAsk) -> RunnerTransportError {
    match answer.error.clone().or_else(|| answer.status.clone()) {
        Some(kind) => RunnerTransportError::RefusedNaming {
            endpoint: route.to_string(),
            saw: match &answer.saw {
                Some(_) if ask.secret => LEFT_OUT.to_string(),
                Some(saw) => saw.clone(),
                None => "no detail given".to_string(),
            },
            kind,
        },
        None => RunnerTransportError::refused(route),
    }
}

/// Whether the field masks, and whether its text may be said at all.
fn hidden(answer: &TypedAnswer, ask: &TypedAsk) -> (bool, bool) {
    let masked = answer.masked == Some(true);
    (masked, masked || ask.secret)
}

/// A runner that ignores `secret` must not leak through the host.
fn kept(text: Option<String>, (_, hidden): (bool, bool)) -> Option<String> {
    if hidden { None } else { text }
}

fn facts(answer: &TypedAnswer, ask: &TypedAsk) -> TypedFacts {
    let h = hidden(answer, ask);
    TypedFacts {
        before: answer.before_length.map(|n| Held::shown(n, h.0, None)),
        after: answer
            .held_length
            .map(|n| Held::shown(n, h.0, kept(answer.held_text.clone(), h))),
        typed_chars: match &ask.reads {
            Some(reads) => reads.chars().count(),
            None => answer.typed_length.unwrap_or(0),
        },
        with_reads: ask.reads.is_some(),
        secret: ask.secret,
        identified_by: answer
            .identified_by
            .as_deref()
            .and_then(IdentifiedBy::of_wire),
    }
}

fn unread_of(answer: &TypedAnswer, ask: &TypedAsk) -> TypedRead {
    let because = answer.unread_because.as_deref().unwrap_or("read_failed");
    let h = hidden(answer, ask);
    if because == STILL_CHANGING
        && let Some(n) = answer.previous_length
    {
        let previous = Held::shown(n, h.0, kept(answer.previous_text.clone(), h));
        return TypedRead::still_changing(facts(answer, ask), previous);
    }
    let why = stopped_saw(answer, ask).unwrap_or_else(|| reason_of(because, answer));
    TypedRead::unread_for(facts(answer, ask), because, why)
}

/// The runner's own sentence for typing that stopped when its field was lost.
fn stopped_saw(answer: &TypedAnswer, ask: &TypedAsk) -> Option<String> {
    matches!(answer.error.as_deref(), Some(FOCUS_LEFT | FIELD_LEFT))
        .then(|| answer.saw.clone())
        .flatten()
        .filter(|_| !ask.secret)
}

fn reason_of(because: &str, answer: &TypedAnswer) -> String {
    match because {
        "no_value" => "the field has no value the runner can read".into(),
        FOCUS_LEFT => "the keyboard focus left the field before all the text was sent".into(),
        FIELD_LEFT if answer.error.is_some() => {
            "the field left the screen before all the text was sent".into()
        }
        FIELD_LEFT => "the field left the screen once the text was sent".into(),
        FOCUS_MOVED => "the focus moved to another element after the keys".into(),
        "same_as_placeholder" => format!(
            "the field reads its placeholder's own text ({} characters): the runner could \
             not tell this value from the placeholder, so what was typed cannot be told from \
             nothing typed. Type text that differs from the placeholder, or read the field \
             yourself afterwards",
            answer.held_length.unwrap_or(0)
        ),
        STILL_CHANGING => "the field still changed when the bound passed".into(),
        _ => "the field could not be read".into(),
    }
}

#[cfg(test)]
#[path = "typed_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "typed_focus_tests.rs"]
mod focus_tests;
