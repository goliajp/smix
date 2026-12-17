//! The hint that names the key-events option. Each surface has its own way
//! to ask for it, so the failure keeps the rest of the hint apart from the
//! sentence on the option, and the sentence is written here only.

use super::ExpectationFailure;

impl ExpectationFailure {
    /// Set the hint to `advice` and a sentence that names the key-events
    /// option as `option` says it ("pass --force-key-events").
    pub fn hint_key_events(&mut self, advice: &'static str, option: &str) {
        self.hint = Some(format!(
            "{advice} If the accessibility tree cannot report this field's focus (a React \
             Native hidden input is the usual case), {option}: the keys are then sent even \
             where the focus is not seen in the field, so they can go to another field and old \
             text may remain."
        ));
        self.advice_beside_key_events = Some(advice);
    }

    /// Name the option as `option` says it, or leave its sentence out for
    /// `None`. A hint set by anything but [`Self::hint_key_events`] is left
    /// as it is. Call it before anything is masked: the hint is made anew.
    pub fn say_key_events_as(&mut self, option: Option<&str>) {
        let Some(advice) = self.advice_beside_key_events else {
            return;
        };
        match option {
            Some(option) => self.hint_key_events(advice, option),
            None => {
                self.hint = Some(advice.to_string());
                self.advice_beside_key_events = None;
            }
        }
    }
}
