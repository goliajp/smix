use std::fmt;

use serde::{Deserialize, Serialize};

use super::Held;

/// Why a fill that named a field was typed without the focus having been seen inside what was tapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusNotJudged {
    /// No element held the keyboard focus after the tap.
    NoFocusSeen,
    /// What was tapped was not in the runner's view of the screen.
    TappedNotSeen,
    /// What was tapped had nothing to name it by.
    NothingToNameIt,
    /// The selector was not found again after the aim.
    NotFoundAgain,
    /// The keyboard focus was in another element.
    Elsewhere,
    /// The runner's answer did not say the focus was in what was tapped.
    NoPositiveWord,
}

/// Where the keyboard focus was judged to be, as a result says it (`focusJudged`): the words
/// a runner may write, and `TappedNotSent`, the host's, for a fill or a clear that sent no
/// `tapped` and got no word back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FocusJudged {
    /// The focus was in what was tapped.
    In,
    /// The focused field lies in the box of what was tapped.
    InBox,
    /// No element held the focus.
    NoFocusSeen,
    /// No node carries what was tapped.
    TappedNotSeen,
    /// Nothing that takes text lies in the box.
    BoxHoldsNoField,
    /// Another element held the focus.
    Elsewhere,
    /// The host sent no `tapped` and the runner said nothing.
    TappedNotSent,
}

impl TappedSaid {
    /// The request carried a target, so its reading stands only when the runner judged the focus to be in it.
    pub fn target_sent(self) -> bool {
        match self {
            TappedSaid::Sent | TappedSaid::NotFoundAgain => true,
            TappedSaid::NotAsked | TappedSaid::NothingToNameIt => false,
        }
    }
}

impl FocusJudged {
    /// The runner's word. `None` for a word this host does not know, and for `tappedNotSent`,
    /// which no runner writes.
    pub fn of_wire(word: &str) -> Option<Self> {
        match word {
            "in" => Some(FocusJudged::In),
            "inBox" => Some(FocusJudged::InBox),
            "noFocusSeen" => Some(FocusJudged::NoFocusSeen),
            "tappedNotSeen" => Some(FocusJudged::TappedNotSeen),
            "boxHoldsNoField" => Some(FocusJudged::BoxHoldsNoField),
            "elsewhere" => Some(FocusJudged::Elsewhere),
            _ => None,
        }
    }

    /// `In` and `InBox`: the focus was seen where the tap went.
    pub fn judged(self) -> bool {
        match self {
            FocusJudged::In | FocusJudged::InBox => true,
            FocusJudged::NoFocusSeen
            | FocusJudged::TappedNotSeen
            | FocusJudged::BoxHoldsNoField
            | FocusJudged::Elsewhere
            | FocusJudged::TappedNotSent => false,
        }
    }
}

/// An element that held the keyboard focus, as a runner names it: never its text.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct FocusedSaid {
    /// Its identifier.
    #[serde(default)]
    pub identifier: Option<String>,
    /// Its type, in the runner's own word.
    #[serde(default, rename = "type")]
    pub r#type: Option<String>,
    /// Its frame: x, y, width, height.
    #[serde(default)]
    pub frame: Option<[f64; 4]>,
}

/// What a runner said of the focus when it answered `focus_not_in_target` or `focus_not_seen`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusRefusal {
    /// `false` when the runner said no node of its view carried what was tapped; `true`
    /// otherwise, also when it did not look for one.
    pub tapped_seen: bool,
    /// The element that held the focus, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused: Option<FocusedSaid>,
    /// How long the runner waited for the focus, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waited_ms: Option<u64>,
}

/// What a clear did: what the field held before it, and where the focus was judged to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleared {
    /// What the field held before the clear.
    pub before: Option<Held>,
    /// Where the focus was judged to be.
    pub focus_judged: Option<FocusJudged>,
    /// What the field read after the clear.
    pub after: ClearRead,
    /// A warning accompanying the clear.
    pub warning: Option<String>,
}

/// What the field read after a clear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearRead {
    /// The field was read empty.
    Matched,
    /// No empty field was read.
    Unread {
        /// The runner's word.
        reason: String,
        /// Why, in a sentence.
        why: String,
    },
}

/// What the driver did about `tapped` for this fill, given to `read_of`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TappedSaid {
    /// `focused`, key-events mode, or a driver that sends no `tapped`.
    NotAsked,
    /// The request named what was tapped, or where it is.
    Sent,
    /// The element had nothing to name it by.
    NothingToNameIt,
    /// The selector was not found again after the tap: the place of the tap was sent.
    NotFoundAgain,
}

/// How the runner found the field it read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdentifiedBy {
    /// By its identifier.
    Identifier,
    /// By its type and frame.
    TypeAndFrame,
    /// By the node itself.
    Node,
    /// By the caller's selector.
    Selector,
}

impl IdentifiedBy {
    /// The runner's word. `None` for a word this host does not know.
    pub fn of_wire(word: &str) -> Option<Self> {
        match word {
            "identifier" => Some(IdentifiedBy::Identifier),
            "typeAndFrame" => Some(IdentifiedBy::TypeAndFrame),
            "node" => Some(IdentifiedBy::Node),
            "selector" => Some(IdentifiedBy::Selector),
            _ => None,
        }
    }
}

/// What the caller said about the text: what the field will read, and whether it is a secret.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TypedAsk {
    /// What the field will read, when not the text typed.
    pub reads: Option<String>,
    /// The text is a secret: lengths only.
    pub secret: bool,
    /// Send this request in key-events mode, whatever the client's own mode is.
    pub key_events: bool,
}

/// `reads` can be a password whether or not `secret` is set: only that there is one is said.
impl fmt::Debug for TypedAsk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let TypedAsk {
            reads,
            secret,
            key_events,
        } = self;
        let reads = if reads.is_some() { "Some(..)" } else { "None" };
        f.debug_struct("TypedAsk")
            .field("reads", &format_args!("{reads}"))
            .field("secret", secret)
            .field("key_events", key_events)
            .finish()
    }
}

/// `typed::focus_judged_of`: what a reading notes about the focus, by what the
/// driver said of `tapped` and the runner's word.
pub fn focus_judged_of(
    tapped: TappedSaid,
    word: Option<&str>,
) -> (Option<FocusNotJudged>, Option<FocusJudged>) {
    let judged = word.and_then(FocusJudged::of_wire);
    match tapped {
        TappedSaid::NotAsked => (None, None),
        TappedSaid::Sent | TappedSaid::NotFoundAgain => match judged {
            Some(j) => (not_judged(j), Some(j)),
            None => (Some(FocusNotJudged::NoPositiveWord), None),
        },
        TappedSaid::NothingToNameIt => match judged {
            Some(j) if j.judged() => (None, Some(j)),
            Some(j) => (Some(FocusNotJudged::NothingToNameIt), Some(j)),
            // a word this host does not know is no reading of the focus
            None if word.is_some() => (None, None),
            None => (
                Some(FocusNotJudged::NothingToNameIt),
                Some(FocusJudged::TappedNotSent),
            ),
        },
    }
}

fn not_judged(word: FocusJudged) -> Option<FocusNotJudged> {
    match word {
        FocusJudged::In | FocusJudged::InBox => None,
        FocusJudged::NoFocusSeen => Some(FocusNotJudged::NoFocusSeen),
        FocusJudged::TappedNotSeen => Some(FocusNotJudged::TappedNotSeen),
        FocusJudged::Elsewhere => Some(FocusNotJudged::Elsewhere),
        FocusJudged::BoxHoldsNoField | FocusJudged::TappedNotSent => {
            Some(FocusNotJudged::NoPositiveWord)
        }
    }
}
