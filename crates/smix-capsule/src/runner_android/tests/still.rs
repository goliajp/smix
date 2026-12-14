//! A device for reading a settle in process: a screen that never changes.

use crate::android_bring_back::{Device, Unsettled};
use crate::android_foreground::Screen;
use crate::android_screen_state::ScreenState;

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
