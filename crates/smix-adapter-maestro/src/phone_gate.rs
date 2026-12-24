//! A run on a phone ends once the phone is not registered any more.
//!
//! The flow asks before each step and stops where it is on a refusal: it
//! does not return, so no `optional`, no retry and no clean-up of the
//! flow's can go on. Whoever runs it races it against [`PhoneGate::refused`],
//! which also asks while a step is under way.

use std::sync::Mutex;

use smix_target::registration::ASKED_EVERY;
use smix_target::{Phone, Unregistered};

#[derive(Default)]
pub(crate) struct PhoneGate {
    /// `None` for a simulator or an emulator, which nobody registers.
    phone: Option<Phone>,
    refused: Mutex<Option<Unregistered>>,
    told: tokio::sync::Notify,
}

impl PhoneGate {
    pub(crate) fn on(phone: Option<Phone>) -> Self {
        Self {
            phone: phone.map(Phone::guarded),
            ..Self::default()
        }
    }

    /// Why the phone may not be reached, once it was refused or if it is now.
    pub(crate) fn ask(&self) -> Result<(), Unregistered> {
        let mut refused = self.refused.lock().expect("nothing panics holding it");
        if refused.is_none()
            && let Some(phone) = &self.phone
        {
            *refused = phone.still_registered().err();
        }
        refused.clone().map_or(Ok(()), Err)
    }

    /// Why the phone may not be reached, when an earlier question found it.
    pub(crate) fn refused_already(&self) -> Option<Unregistered> {
        let refused = self.refused.lock().expect("nothing panics holding it");
        refused.clone()
    }

    /// Go on if the phone may be reached; otherwise tell
    /// [`Self::refused`] and never return.
    pub(crate) async fn go_on(&self) {
        if self.ask().is_err() {
            self.told.notify_one();
            std::future::pending::<()>().await;
        }
    }

    /// Returns once the phone may not be reached; never for another device.
    pub(crate) async fn refused(&self) -> Unregistered {
        loop {
            if let Err(why) = self.ask() {
                return why;
            }
            let _ = tokio::time::timeout(ASKED_EVERY, self.told.notified()).await;
        }
    }
}
