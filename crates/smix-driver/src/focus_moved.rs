use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_wire::ReadOutcome;
use smix_runner_wire::typed::{
    FocusJudged, FocusedSaid, Held, IdentifiedBy, TypedAsk, TypedFacts, TypedRead,
};
use smix_screen::{Role, field_value};
use smix_selector::{Selector, describe_selector};

use crate::field_first::FieldSelection;
use crate::looked::TYPED_READ_REST;
use crate::typed::FOCUS_MOVED;
use crate::{Driver, Platform};

/// The runner's reading before the keys, including after a separate Android clear.
pub(crate) struct BeforeKeys {
    chars: Option<usize>,
    /// the field the keys went to, from a runner that says it
    pub(crate) focused: Option<FocusedSaid>,
}

impl From<&TypedAnswer> for BeforeKeys {
    fn from(answer: &TypedAnswer) -> Self {
        Self {
            chars: answer.before_length,
            focused: answer.focused.clone(),
        }
    }
}

/// What the tree says of the named field after the focus moved.
struct Reread {
    value: Option<String>,
    secure: bool,
    placeholder: Option<String>,
}

/// Why a reread does not say that the keys went in.
#[derive(Debug, PartialEq)]
enum Refused {
    Plain,
    Secure,
    Placeholder,
}

/// The field's value when both rereads prove that it holds `want`. Only
/// text is compared: a secure field shows bullets or its placeholder, and
/// either can have the length of the text.
fn promoted(
    before: &BeforeKeys,
    first: Option<&Reread>,
    second: &Reread,
    want: &str,
) -> Result<String, Refused> {
    let shows_placeholder = |r: &Reread| r.value.is_some() && r.value == r.placeholder;
    let same = first.is_some_and(|r| r.value == second.value);
    // a placeholder the second reread no longer shows was filled in between
    if shows_placeholder(second) || (same && first.is_some_and(shows_placeholder)) {
        return Err(Refused::Placeholder);
    }
    if first.is_some_and(|r| r.secure) || second.secure {
        return Err(Refused::Secure);
    }
    match &second.value {
        Some(v) if before.chars == Some(0) && same && crate::landed("", v, want, false) => {
            Ok(v.clone())
        }
        _ => Err(Refused::Plain),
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
        || !read.focus_judged().is_some_and(FocusJudged::judged)
    {
        return read;
    }
    let first = reread(driver, field).await;
    tokio::time::sleep(TYPED_READ_REST).await;
    let Some(second) = reread(driver, field).await else {
        return read;
    };
    let Some(chars) = second.value.as_ref().map(|v| v.chars().count()) else {
        return read;
    };
    let want = ask.reads.as_deref().unwrap_or(text);
    match promoted(&before, first.as_ref(), &second, want) {
        Ok(value) => read.matched_by(
            IdentifiedBy::Selector,
            Held::shown(chars, false, (!ask.secret).then_some(value)),
        ),
        Err(refused) => still_unread(read, field, ask, chars, refused),
    }
}

async fn reread(driver: &impl Driver, field: &FieldSelection<'_>) -> Option<Reread> {
    let node = driver
        .find_one(field.target(), field.include)
        .await
        .ok()
        .flatten()?;
    Some(Reread {
        secure: node.role == Some(Role::SecureTextField),
        value: match driver.platform() {
            // the value of any other element is its state
            Platform::Android => field_value(&node).map(String::from),
            Platform::Ios => node.value,
        },
        placeholder: node.placeholder_value,
    })
}

fn still_unread(
    read: TypedRead,
    field: &FieldSelection<'_>,
    ask: &TypedAsk,
    chars: usize,
    refused: Refused,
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
    let found = match refused {
        Refused::Plain => format!("{selector_said} reads {chars} characters"),
        Refused::Secure => format!(
            "{selector_said} is a secure field, so its {chars} characters were not compared \
             with the text"
        ),
        Refused::Placeholder => format!("{selector_said} reads its placeholder's own text"),
    };
    let why = format!("the focus moved to another element after the keys; {found}");
    let reread = TypedRead::unread_for(facts, FOCUS_MOVED, why);
    let reread = match read.cleared_by() {
        Some(by) => reread.with_cleared_by(by, true),
        None => reread,
    };
    match read.focus_judged() {
        Some(judged) => reread.with_focus_judged(judged),
        None => reread,
    }
}

#[cfg(test)]
#[path = "focus_moved_tests.rs"]
mod tests;
