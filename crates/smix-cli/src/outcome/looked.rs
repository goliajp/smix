//! Reading back a change the device finishes after the call that asked
//! for it has returned. One implementation serves every crate that reads
//! a device back; this is its name here.

pub(crate) use smix_sdk::looked::{
    AtDeadline, Ended, Looked, Stayed, and_did_not_stay, apart, at_two_looks, for_the_bound,
    last_two, read_before_then, until, until_it_stays, until_settled,
};
