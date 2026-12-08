//! CLI waiting and host snapshot refresh for device admission.
use std::time::{Duration, Instant};

pub(crate) use smix_capsule::budget::{Class, Running, Verdict, decide, limits, machine};
#[cfg(test)]
pub(crate) use smix_capsule::budget::{Limits, Machine};

pub(crate) async fn running() -> Result<Vec<Running>, String> {
    smix_capsule::budget::running(crate::host::host())
}

pub(crate) async fn check_boot(device_ref: &str, wait_secs: u64) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(wait_secs);
    loop {
        let look = Instant::now();
        match smix_capsule::budget::check_boot(crate::host::host(), device_ref)? {
            Verdict::Boot => return Ok(()),
            Verdict::Refuse(why) if look >= deadline => {
                return Err(smix_capsule::budget::refusal(&why));
            }
            Verdict::Refuse(_) => {
                tokio::time::sleep(Duration::from_secs(10)).await;
                crate::host::forget();
            }
        }
    }
}
