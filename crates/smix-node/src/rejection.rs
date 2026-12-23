//! How a failed call reaches the JS caller: the rejected promise and the
//! `Error` it carries.

use std::future::Future;

use napi::bindgen_prelude::JsObjectValue;
use napi::bindgen_prelude::{PromiseRaw, ToNapiValue};
use napi::{Env, JsValue};
use smix_driver::binding::{BindingDriver, BindingFailure, RunnerTransportError};

/// A failed call as the JS caller reads it: an `Error` whose `message` is
/// the error's own words, with `code`, `cause` and `hint` beside it.
pub(crate) struct Rejection {
    message: String,
    /// `None` for a value refused before any request.
    code: Option<&'static str>,
    cause: &'static str,
    hint: Option<String>,
}

impl From<BindingFailure> for Rejection {
    fn from(failure: BindingFailure) -> Self {
        Rejection {
            message: failure.message,
            code: Some(failure.code.as_str()),
            cause: failure.cause.as_str(),
            hint: failure.hint,
        }
    }
}

impl Rejection {
    /// A value the caller passed, refused before any request.
    pub(crate) fn refused(message: impl ToString) -> Self {
        Rejection {
            message: message.to_string(),
            code: None,
            cause: "flow",
            hint: None,
        }
    }

    /// A runner's answer this side could not write out again as JSON.
    pub(crate) fn unencoded(e: serde_json::Error) -> Self {
        BindingFailure::unencoded(e.to_string()).into()
    }

    pub(crate) fn into_error(self, env: &Env) -> napi::Error {
        let mut error = match env.create_error(napi::Error::from_reason(self.message)) {
            Ok(error) => error,
            Err(e) => return e,
        };
        let set = error
            .set_named_property("code", self.code)
            .and_then(|()| error.set_named_property("cause", self.cause))
            .and_then(|()| error.set_named_property("hint", self.hint));
        match set {
            Ok(()) => napi::Error::from(error.to_unknown()),
            Err(e) => e,
        }
    }
}

/// The promise of `call`, its value made by `done`. A failure rejects it
/// with the `Error` a [`Rejection`] builds.
pub(crate) fn settle<'env, T, V>(
    env: &'env Env,
    call: impl Future<Output = Result<T, Rejection>> + Send + 'static,
    done: impl FnOnce(T) -> Result<V, Rejection> + 'static,
) -> napi::Result<PromiseRaw<'env, V>>
where
    T: Send + 'static,
    V: ToNapiValue,
{
    env.spawn_future_with_callback(async move { Ok(call.await) }, move |env, settled| {
        settled.and_then(done).map_err(|r| r.into_error(env))
    })
}

/// `sent`, or the failure its error is.
pub(crate) async fn told<T: Send>(
    driver: &BindingDriver,
    sent: Result<T, RunnerTransportError>,
) -> Result<T, Rejection> {
    driver.told(sent).await.map_err(Rejection::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a value refused before any request has no code; an answer
    /// this side could not encode has the code the CLI gives an error of
    /// smix's own.
    #[test]
    fn only_a_value_refused_before_any_request_has_no_code() {
        let e = serde_json::from_str::<u8>("x").expect_err("x is not a number");
        let unencoded = Rejection::unencoded(e);
        assert_eq!(unencoded.code, Some("DRIVER_ERROR"));
        assert_eq!(unencoded.cause, "smix");
        let refused = Rejection::refused("not a key");
        assert_eq!(refused.code, None);
        assert_eq!(refused.cause, "flow");
    }
}
