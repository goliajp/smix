//! A condition's `visible` and `notVisible`: one pass over a selector's
//! layers, judged only on a screen that was read.

use smix_driver::absence::{self, Look};
use smix_sdk::{ExpectationFailure, Selector};

use super::{Adapter, RunError};
use crate::AppLike;

/// A look whose failure judges the screen saw nothing on a screen it read.
fn read_miss(look: Result<Look, ExpectationFailure>) -> Result<Look, ExpectationFailure> {
    match look {
        Err(f) if f.code.judges_the_screen() => Ok(Look::from_found(false)),
        other => other,
    }
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// One pass over `sel`: tree layers by [`AppLike::look`], `ocrText`
    /// layers off the pixels (a reading of the screen), folded by
    /// [`absence::chain`]. Tree layers go first and a sighting ends the pass.
    async fn look_once(&self, sel: &Selector) -> Result<Look, ExpectationFailure> {
        let ocr = |locales: &Vec<String>| {
            if locales.is_empty() {
                vec![self.last_locale.clone()]
            } else {
                locales.clone()
            }
        };
        match sel {
            Selector::OcrText {
                ocr_text, locales, ..
            } => read_miss(
                self.app
                    .find_by_text_ocr(ocr_text, locales)
                    .await
                    .map(|f| Look::from_found(f.is_some())),
            ),
            Selector::Fallback { fallback } => {
                let mut looks = Vec::new();
                for sub in fallback.iter() {
                    if matches!(sub, Selector::OcrText { .. }) {
                        continue;
                    }
                    let l = read_miss(self.app.look(sub).await)?;
                    if l == Look::Seen {
                        return Ok(l);
                    }
                    looks.push(l);
                }
                for sub in fallback.iter() {
                    if let Selector::OcrText {
                        ocr_text, locales, ..
                    } = sub
                    {
                        let found = self.app.find_by_text_ocr(ocr_text, &ocr(locales)).await;
                        let l = read_miss(found.map(|f| Look::from_found(f.is_some())))?;
                        if l == Look::Seen {
                            return Ok(l);
                        }
                        looks.push(l);
                    }
                }
                Ok(absence::chain(looks))
            }
            _ => read_miss(self.app.look(sel).await),
        }
    }

    /// Whether `sel` is absent now, for a `when` / `while` condition's
    /// `visible` and `notVisible`: the first pass that read the screen
    /// answers, and a screen without the app is looked at again for up to
    /// three seconds, then fails the step `SCREEN_NOT_READ`
    /// ([`absence::now_with`]).
    pub(crate) async fn absent_now(&self, sel: &Selector) -> Result<bool, RunError> {
        let sel = self.with_session_locale(&self.desugar_localized_text(sel));
        let (this, sel) = (self, &sel);
        absence::now_with(sel, move || this.look_once(sel))
            .await
            .map_err(RunError::Sdk)
    }
}
