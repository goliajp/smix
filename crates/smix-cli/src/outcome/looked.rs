//! Reading back a change the device finishes after the call that asked
//! for it has returned. One implementation serves every crate that reads
//! a device back; this is its name here.

pub(crate) use smix_sdk::looked::{for_the_bound, until};
