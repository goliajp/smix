//! Reading back a change the device finishes after the call that asked
//! for it has returned. One implementation serves every crate that reads
//! a device back; this is its name here.

pub(crate) use smix_sdk::looked::{Ended, as_it_ended, for_the_bound, until, until_settled};
