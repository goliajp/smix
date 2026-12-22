use napi_derive::napi;
use smix_driver::binding::BindingTypedRead;

/// What the runner could verify after typing.
#[napi(object)]
pub struct TypedRead {
    pub read_outcome: String,
    pub why: Option<String>,
    pub before_chars: Option<u32>,
    pub after_chars: Option<u32>,
    pub masked: Option<bool>,
    pub warning: Option<String>,
    pub focus_judged: Option<String>,
    pub cleared_by: Option<String>,
}

impl From<smix_driver::TypedRead> for TypedRead {
    fn from(read: smix_driver::TypedRead) -> Self {
        let read = BindingTypedRead::from(read);
        Self {
            read_outcome: read.read_outcome,
            why: read.why,
            before_chars: read.before_chars,
            after_chars: read.after_chars,
            masked: read.masked,
            warning: read.warning,
            focus_judged: read.focus_judged,
            cleared_by: read.cleared_by,
        }
    }
}
