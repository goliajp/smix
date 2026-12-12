//! A press held, moved and lifted as one touch, between two places named
//! the way a tap names one.

use smix_error::FailureCode;
use smix_input::Drag;
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::{App, now_ms};

fn refused(message: String) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    })
}

impl App {
    /// Where `target` is on the screen, as shares of it
    /// ([`smix_driver::locate_for`]), looked for as long as a tap on it
    /// would be.
    ///
    /// # Errors
    ///
    /// `ElementNotFound`, with what is on screen, when nothing matches.
    pub async fn locate(&self, target: &Selector) -> Result<(f64, f64), ExpectationFailure> {
        let bound = smix_driver::TargetLook::for_all(&[target]);
        smix_driver::locate_for(self.driving()?, target, bound).await
    }

    /// Press at `drag.from`, hold, move to `drag.to`, rest, lift.
    ///
    /// Checked here first, in the caller's terms, so a bad timing is not
    /// a runner's 400.
    ///
    /// # Errors
    ///
    /// The check's reason, or the runner's failure to dispatch the touch.
    pub async fn drag(&self, drag: &Drag) -> Result<(), ExpectationFailure> {
        drag.check()
            .map_err(|why| refused(format!("drag: {why}")))?;
        self.ledger
            .record_swipe_at_coord(now_ms(), drag.from, drag.to);
        self.driving()?.drag(drag).await
    }

    /// [`Self::drag`] between two places named like a tap's target. Holds,
    /// moves and rests for the given milliseconds; returns the drag that
    /// was made, its ends resolved.
    ///
    /// # Errors
    ///
    /// Either end not found, its message beginning `drag from` or
    /// `drag to`, or the drag's own failure.
    pub async fn drag_between(
        &self,
        from: &Selector,
        to: &Selector,
        hold_ms: u64,
        duration_ms: u64,
        release_ms: u64,
    ) -> Result<Drag, ExpectationFailure> {
        let bound = smix_driver::TargetLook::for_all(&[from, to]);
        let [at_from, at_to] = smix_driver::locate_all_for(self.driving()?, [from, to], bound)
            .await
            .map_err(|e| e.as_drag_end([from, to]))?;
        let drag = Drag::new(at_from, at_to)
            .with_hold_ms(hold_ms)
            .with_duration_ms(duration_ms)
            .with_release_ms(release_ms);
        self.drag(&drag).await?;
        Ok(drag)
    }
}

/// An app as what a gesture's place is read through: its driver's tree
/// read, transport retry included, and its text recognition.
#[async_trait::async_trait]
impl smix_driver::Places for App {
    async fn tree(&self) -> Result<smix_screen::A11yNode, ExpectationFailure> {
        smix_driver::Places::tree(self.driving()?).await
    }
    async fn text_by_ocr(
        &self,
        text: &str,
        locales: &[String],
    ) -> Result<Option<smix_runner_client::OcrFrame>, ExpectationFailure> {
        self.find_by_text_ocr(text, locales).await
    }
}
