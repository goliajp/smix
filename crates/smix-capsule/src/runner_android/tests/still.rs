//! A device and a clock for reading a settle in process: a screen that
//! never changes, and a clock that stands still until it is slept on.

use std::cell::Cell;
use std::time::{Duration, Instant};

use crate::android_bring_back::{Clock, Device, Unsettled};
use crate::android_foreground::Screen;
use crate::android_screen_state::ScreenState;

/// A clock that stands still until it is slept on.
pub(super) struct Paused(Cell<Instant>);

impl Paused {
    pub(super) fn at(start: Instant) -> Self {
        Self(Cell::new(start))
    }
}

impl Clock for Paused {
    fn now(&self) -> Instant {
        self.0.get()
    }

    fn sleep(&self, time: Duration) {
        self.0.set(self.0.get() + time);
    }
}

/// A device whose screen never changes, whose app has a launcher activity
/// and on which every stop and start is accepted: the windows the runner
/// lists with what is resumed, and what the device says of its display.
pub(super) struct Still(pub(super) Screen, pub(super) ScreenState);

impl Device for Still {
    fn screen(&mut self) -> Option<Screen> {
        Some(self.0.clone())
    }

    fn resumed(&mut self) -> Option<String> {
        self.0.resumed.clone()
    }

    fn collapse_shade(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn launcher(&mut self, _: &str) -> Result<String, Unsettled> {
        Ok(".Main".into())
    }

    fn force_stop(&mut self, _: &str) -> Result<(), Unsettled> {
        Ok(())
    }

    fn start(&mut self, _: &str, _: &str) -> Result<(), Unsettled> {
        Ok(())
    }

    fn screen_state(&mut self) -> ScreenState {
        self.1.clone()
    }
}
