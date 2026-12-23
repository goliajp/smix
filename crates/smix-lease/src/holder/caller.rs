//! Who a refusal is read by, and what it tells them to do about the holder.

use std::sync::OnceLock;

use crate::ProcIdentity;

/// Who this process answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// A person at the command line, who may decide to end another run.
    Person,
    /// A session driving devices through a server. Another session's run is
    /// for its owner to end, so it is not told how to.
    Session,
}

static CALLER: OnceLock<Caller> = OnceLock::new();

/// From here on this process answers a session.
pub fn answers_a_session() {
    CALLER.get_or_init(|| Caller::Session);
}

/// Who this process answers: a person, unless [`answers_a_session`] was said.
#[must_use]
pub fn caller() -> Caller {
    CALLER.get().copied().unwrap_or(Caller::Person)
}

impl Caller {
    /// What is left to do about `holder`; `to_a_person` is that sentence for
    /// somebody who may end its run.
    #[must_use]
    pub fn left_to_do(self, holder: &ProcIdentity, to_a_person: &str) -> String {
        match self {
            Self::Person => to_a_person.to_string(),
            Self::Session => format!(
                "It has been running since {}. Wait for it, ask whoever runs it, or use another \
                 device.",
                holder.started_at
            ),
        }
    }
}
