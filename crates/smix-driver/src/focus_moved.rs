use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_wire::ReadOutcome;
use smix_runner_wire::typed::{Held, IdentifiedBy, TypedAsk, TypedFacts, TypedRead};
use smix_selector::{Selector, describe_selector};

use crate::Driver;
use crate::field_first::FieldSelection;
use crate::looked::TYPED_READ_REST;

const FOCUS_MOVED: &str = "focus_moved";

/// The runner's reading before the keys, including after a separate Android clear.
pub(crate) struct BeforeKeys {
    chars: Option<usize>,
    masked: bool,
}

impl From<&TypedAnswer> for BeforeKeys {
    fn from(answer: &TypedAnswer) -> Self {
        Self {
            chars: answer.before_length,
            masked: answer.masked == Some(true),
        }
    }
}

pub(crate) async fn read_field(
    driver: &impl Driver,
    field: &FieldSelection<'_>,
    read: TypedRead,
    ask: &TypedAsk,
    text: &str,
    before: BeforeKeys,
) -> TypedRead {
    if matches!(field.asked, Selector::Focused { .. })
        || read.read_outcome() != ReadOutcome::Unread
        || read.unread_because() != Some(FOCUS_MOVED)
    {
        return read;
    }
    let first = value(driver, field).await;
    tokio::time::sleep(TYPED_READ_REST).await;
    let Some(second) = value(driver, field).await else {
        return read;
    };
    let chars = second.chars().count();
    let want = ask.reads.as_deref().unwrap_or(text);
    if before.chars == Some(0)
        && first.as_ref() == Some(&second)
        && crate::landed("", &second, want, before.masked)
    {
        let shown = (!before.masked && !ask.secret).then_some(second);
        return read.matched_by(
            IdentifiedBy::Selector,
            Held::shown(chars, before.masked, shown),
        );
    }
    still_unread(read, field, ask, chars)
}

async fn value(driver: &impl Driver, field: &FieldSelection<'_>) -> Option<String> {
    driver
        .find_one(field.target(), field.include)
        .await
        .ok()
        .flatten()?
        .value
}

fn still_unread(
    read: TypedRead,
    field: &FieldSelection<'_>,
    ask: &TypedAsk,
    chars: usize,
) -> TypedRead {
    let facts = TypedFacts {
        before: read.before().cloned(),
        after: read.after().cloned(),
        typed_chars: read.typed_chars(),
        with_reads: ask.reads.is_some(),
        secret: read.secret(),
        identified_by: read.identified_by(),
    };
    let selector_said = describe_selector(field.asked);
    let why = format!(
        "the focus moved to another element after the keys; {selector_said} reads {chars} characters"
    );
    let reread = TypedRead::unread_for(facts, FOCUS_MOVED, why);
    let reread = match read.focus_not_judged() {
        Some(note) => reread.with_focus_not_judged(note, &selector_said),
        None => reread,
    };
    match read.focus_judged() {
        Some(judged) => reread.with_focus_judged(judged),
        None => reread,
    }
}
