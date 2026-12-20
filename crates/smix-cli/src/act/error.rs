//! How an act or sense command fails, and the failure it prints.

use crate::outcome::{Failure, Fields};
use smix_error::{Cause, FailureCode};
use smix_selector_resolver::failure::ExpectationFailure;

type Object = serde_json::Map<String, serde_json::Value>;

#[derive(Debug, thiserror::Error)]
pub enum ActError {
    #[error("invalid selector `{0}`: {1}")]
    BadSelector(String, String),
    /// A failure the driver built; `said` is its text for a person.
    #[error("{said}")]
    Failed {
        said: String,
        failure: Box<ExpectationFailure>,
        /// What the command read after it failed.
        after: Option<Object>,
        /// The command's own fields, beside the failure's.
        own: Object,
    },
    /// A failure no driver built, and whose it is.
    #[error("{message}")]
    Said { cause: Cause, message: String },
    #[error("wait_for timeout after {timeout_ms}ms: {selector}")]
    Timeout {
        selector: String,
        timeout_ms: u64,
        /// The fields the command answers with when the wait ends as asked.
        read: Object,
    },
}

impl ActError {
    /// The driver's failure, said in its one line.
    pub(crate) fn line(failure: ExpectationFailure) -> Self {
        ActError::Failed {
            said: format!("runner transport: {failure}"),
            failure: Box::new(failure),
            after: None,
            own: Object::new(),
        }
    }

    /// The driver's failure, said with the screen and the hint under it.
    /// A runner's own answer, said in its words; whose failure it is comes
    /// from the one translation of a transport error.
    pub(crate) fn transport(e: smix_driver::RunnerTransportError) -> Self {
        ActError::Failed {
            said: format!("runner transport: {e}"),
            failure: Box::new(smix_driver::transport_to_failure(e)),
            after: None,
            own: Object::new(),
        }
    }

    /// A runner call that failed on `e`, said as `message`: whose it is and
    /// whether a runner answered are read from `e`, as for [`Self::transport`].
    pub(crate) fn transport_saying(e: &smix_driver::RunnerTransportError, message: String) -> Self {
        ActError::Failed {
            said: format!("runner transport: {message}"),
            failure: Box::new(smix_driver::runner_call_failure(message, None, e)),
            after: None,
            own: Object::new(),
        }
    }

    /// A failure no driver built, said as a runner's failures are.
    pub(crate) fn said(cause: Cause, message: String) -> Self {
        ActError::Said {
            cause,
            message: format!("runner transport: {message}"),
        }
    }

    /// This failure for a command that prints its sentence and nothing
    /// else of it: whose it is and whether a runner ever answered are
    /// read from the failure, never from the sentence.
    pub(crate) fn sentence_only(self) -> crate::CliError {
        let said = self.to_string();
        match &self {
            ActError::Failed { failure, .. } => crate::CliError::driver(failure, said),
            ActError::BadSelector(..) => crate::CliError::said(Cause::Flow, said),
            ActError::Said { cause, .. } => crate::CliError::said(*cause, said),
            ActError::Timeout { .. } => crate::CliError::unjudged(
                "whether the app never showed the element or the selector names \
                 something not on this screen",
                said,
            ),
        }
    }

    pub(crate) fn prompt(failure: ExpectationFailure) -> Self {
        ActError::Failed {
            said: format!("runner transport: {}", failure.to_prompt()),
            failure: Box::new(failure),
            after: None,
            own: Object::new(),
        }
    }

    /// This failure with `key` among the command's own fields; only a
    /// driver's failure carries them.
    pub(crate) fn with_own(mut self, key: &str, value: serde_json::Value) -> Self {
        if let ActError::Failed { own, .. } = &mut self {
            own.insert(key.to_owned(), value);
        }
        self
    }

    /// This failure with the state read after it; only a driver's failure
    /// is followed by a read.
    pub(crate) fn read_after<T: Fields>(self, read: Option<&T>) -> Self {
        match self {
            ActError::Failed {
                said, failure, own, ..
            } => ActError::Failed {
                said,
                failure,
                own,
                after: read.map(|fields| {
                    match serde_json::to_value(fields).expect("a command's fields serialize") {
                        serde_json::Value::Object(object) => object,
                        other => unreachable!("fields are an object: {other}"),
                    }
                }),
            },
            ActError::BadSelector(..) | ActError::Said { .. } | ActError::Timeout { .. } => self,
        }
    }
}

impl From<ActError> for crate::CliError {
    fn from(e: ActError) -> Self {
        let said = e.to_string();
        // read from the driver's mark, set where the runner client's error
        // was still a type
        let (no_runner, hung_up) = match &e {
            ActError::Failed { failure, .. } => {
                (failure.no_runner_answered, failure.runner_hung_up)
            }
            ActError::BadSelector(..) | ActError::Said { .. } | ActError::Timeout { .. } => {
                (false, false)
            }
        };
        let failure = match e {
            // what was typed does not parse: nothing was sent
            ActError::BadSelector(..) => {
                Failure::said(Cause::Flow, FailureCode::DriverError, said.clone())
            }
            ActError::Failed {
                failure,
                after,
                own,
                ..
            } => Failure::from(*failure).after(after).with(own),
            ActError::Said { cause, .. } => {
                Failure::said(cause, FailureCode::DriverError, said.clone())
            }
            // the element did not come in time, and nothing read here says
            // whether the app never showed it or the selector names
            // something that is not on this screen
            ActError::Timeout { read, .. } => Failure::unjudged(
                "whether the app never showed the element or the selector names \
                     something not on this screen",
                FailureCode::Timeout,
                said.clone(),
            )
            .with(read),
        };
        let failure = Box::new(failure);
        if no_runner {
            crate::CliError::NoRunnerAnswered { said, failure }
        } else if hung_up {
            crate::CliError::RunnerHungUp { said, failure }
        } else {
            crate::CliError::Failed { said, failure }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wait that ran out of time, said as a sentence only, is judged at
    /// the one constructor that names what is lacking.
    #[test]
    fn a_timeout_said_alone_names_what_is_lacking() {
        let timeout = ActError::Timeout {
            selector: "id=go".into(),
            timeout_ms: 5,
            read: Object::new(),
        };
        let said = timeout.to_string();
        let judged = timeout.sentence_only();
        assert!(
            matches!(&judged, crate::CliError::Unjudged(s) if *s == said),
            "{judged:?}"
        );
    }
}
