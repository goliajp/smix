//! Reading back a change the device finishes after the call that asked
//! for it has returned. One implementation serves every crate that reads
//! a device back; this is its name here.

pub(crate) use smix_sdk::looked::{
    Ended, Looked, Stayed, and_did_not_stay, apart, for_the_bound, until, until_it_stays,
    until_kept_or_settled, until_settled,
};
