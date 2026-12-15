//! A UDID nobody registered while simctl gives no list is not one it does
//! not know, and no simulator is said to be off.

use smix_simctl::registry::DeviceKind;

use super::{Fake, host};
use crate::NoPlatform;

const UDID: &str = "00000000-0000-4000-8000-0000000051AA";

#[test]
fn a_udid_is_not_unknown_to_a_simctl_that_did_not_list() {
    let silent = Fake {
        simctl_silent: true,
        ..Fake::default()
    };
    let h = host(&silent);
    let got = h.kind_of(UDID);
    assert!(
        matches!(&got, Err(NoPlatform::SimctlUnanswered { device, why })
            if device == UDID && why.contains("no answer within 10s")),
        "{got:?}"
    );
    assert!(h.booted().is_err() && h.simctl_knows(UDID).is_err());

    let listing = Fake {
        sims: vec![UDID],
        ..Fake::default()
    };
    let h = host(&listing);
    assert_eq!(h.kind_of(UDID).ok(), Some(Some(DeviceKind::Simulator)));
    assert_eq!(h.booted().ok(), Some(vec![UDID.to_string()]));
}
