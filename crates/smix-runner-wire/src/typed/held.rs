use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ReadValue;

/// What a field held at one read: how much, and the text only where it may be said.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    /// The runner's length, in the runner's unit.
    pub chars: usize,
    /// The field masks what it holds.
    pub masked: bool,
    /// Never under `before` / `after`: printed as `read` / `lastReads`.
    #[serde(skip)]
    pub text: Option<String>,
    /// The text was cut for showing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    /// How many Unicode scalars the text had before it was cut.
    #[serde(skip)]
    pub total: Option<usize>,
}

/// What the field held can be a password: its length is said, its text is not.
impl fmt::Debug for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Held {
            chars,
            masked,
            text,
            truncated,
            total,
        } = self;
        f.debug_struct("Held")
            .field("chars", chars)
            .field("masked", masked)
            .field("text", &text.as_ref().map(|_| format_args!("..")))
            .field("truncated", truncated)
            .field("total", total)
            .finish()
    }
}

/// How many Unicode scalars of a field's reading are printed; a longer one is cut here and says so.
pub const READ_TEXT_SHOWN: usize = 200;

/// How far the cut steps back, at most, so as not to fall inside a joined or modified character.
pub const CUT_BACK_OFF: usize = 16;

impl Held {
    /// `text` cut by `cut_for_showing` (`truncated` set when it was cut). `chars` is the
    /// runner's length, in the runner's unit, and is not changed.
    pub fn shown(chars: usize, masked: bool, text: Option<String>) -> Self {
        let (text, total) = match text {
            Some(t) => {
                let (shown, total) = cut_for_showing(&t);
                (Some(shown), total)
            }
            None => (None, None),
        };
        Held {
            chars,
            masked,
            text,
            truncated: total.is_some(),
            total,
        }
    }

    /// The text as a sentence and the key `read` print it: whole, or cut
    /// and followed by how many characters it has in all.
    pub fn shown_text(&self) -> Option<String> {
        let text = self.text.as_ref()?;
        Some(match self.total {
            Some(total) => format!("{text}… (truncated, {total} characters in total)"),
            None => text.clone(),
        })
    }

    /// The value a caller reads this reading by: the text, or `{"chars": n}`
    /// when the text may not be said.
    pub fn read_value(&self) -> ReadValue {
        match self.shown_text() {
            Some(text) => ReadValue::of(Value::String(text)),
            None => ReadValue::chars(self.chars),
        }
    }

    /// This reading with its text removed; the length stays.
    pub fn without_text(self) -> Self {
        Held {
            text: None,
            truncated: false,
            total: None,
            ..self
        }
    }
}

fn attaches(c: char) -> bool {
    c == '\u{200D}'
        || ('\u{FE0E}'..='\u{FE0F}').contains(&c)
        || ('\u{0300}'..='\u{036F}').contains(&c)
        || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
}

/// The first `READ_TEXT_SHOWN` scalars of `text`, fewer by at most `CUT_BACK_OFF`, and how many scalars it
/// has in all when it has more.
pub fn cut_for_showing(text: &str) -> (String, Option<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    if total <= READ_TEXT_SHOWN {
        return (text.to_string(), None);
    }
    let mut cut = READ_TEXT_SHOWN;
    let mut steps = 0;
    while cut > 0 && steps < CUT_BACK_OFF {
        // the char after the cut belongs to what is kept, or the last kept
        // char is a joiner whose other half is past the cut
        if attaches(chars[cut]) || chars[cut - 1] == '\u{200D}' {
            cut -= 1;
            steps += 1;
            continue;
        }
        break;
    }
    (chars[..cut].iter().collect(), Some(total))
}

/// What a fill tapped, as the runner is told it: sent as the request key `tapped`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tapped {
    /// The element's identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identifier: Option<String>,
    /// The element's label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The words of an element that is no field (a heading): see `words_of`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Where the element is, normalised 0..1 as a tap on a coordinate takes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 2]>,
    /// The host's tree gives the name to more than one element. The Android
    /// runner then says `inBox` of a field kept by the place, and counts in
    /// every window when it sees fewer than two fields by the name. Left out
    /// when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
}

impl Tapped {
    /// `None` when all three are empty. `words` is what `words_of` gave on Android, and `None`
    /// on iOS, where a label is the words.
    pub fn of(identifier: &str, label: &str, words: Option<&str>) -> Option<Self> {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let tapped = Tapped {
            identifier: some(identifier),
            label: some(label),
            text: words.and_then(some),
            point: None,
            shared: false,
        };
        (tapped.identifier.is_some() || tapped.label.is_some() || tapped.text.is_some())
            .then_some(tapped)
    }

    /// The same element, with where it is.
    #[must_use]
    pub fn with_point(self, point: [f64; 2]) -> Self {
        Tapped {
            point: Some(point),
            ..self
        }
    }

    /// The same element, said to share its name or not.
    #[must_use]
    pub fn shared(self, shared: bool) -> Self {
        Tapped { shared, ..self }
    }
}

/// The words a node may be named by: its `text`, and only when nothing in the node says it is a field:
/// its role is not one that takes text (`Role::takes_text`; a node with no role passes this test), it has
/// no `value` and no `placeholder_value`. Otherwise `None`.
pub fn words_of<'a>(
    text: Option<&'a str>,
    role: Option<smix_screen::Role>,
    value: Option<&str>,
    placeholder_value: Option<&str>,
) -> Option<&'a str> {
    let said = |s: Option<&str>| s.is_some_and(|s| !s.is_empty());
    if role.is_some_and(smix_screen::Role::takes_text) || said(value) || said(placeholder_value) {
        return None;
    }
    text.filter(|t| !t.is_empty())
}
