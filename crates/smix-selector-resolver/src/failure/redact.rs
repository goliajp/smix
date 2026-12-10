use super::ExpectationFailure;
use smix_error::{mask_field, mask_secret as mask};

impl ExpectationFailure {
    /// This failure with `secret` masked wherever it says anything: the
    /// message, the hint, suggestions, device log lines, and the text and
    /// names of the elements it lists. A runner that quotes what a field
    /// held ("holds \"un1-first\"") quotes part of what was typed, so a
    /// quoted piece of the secret is masked too.
    #[must_use]
    pub fn without_secret(mut self, secret: &str) -> Self {
        if secret.is_empty() {
            return self;
        }
        self.message = mask(&self.message, secret);
        self.hint = self.hint.map(|h| mask(&h, secret));
        for s in &mut self.suggestions {
            *s = mask(s, secret);
        }
        for line in &mut self.device_log {
            *line = mask(line, secret);
        }
        for e in &mut self.visible_elements {
            e.text = e.text.as_deref().map(|t| mask_field(t, secret));
            e.name = e.name.as_deref().map(|n| mask_field(n, secret));
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure::FailureInit;
    use smix_error::FailureCode;

    #[test]
    fn every_part_of_a_failure_loses_the_secret() {
        let mut e = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "fill sent hunter2".into(),
            hint: Some("the field holds \"unter2\"".into()),
            ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
        });
        e.suggestions = vec!["type hunter2 again".into()];
        e.device_log = vec!["log: hunter2".into()];
        let e = e.without_secret("hunter2");
        let all = format!(
            "{} {:?} {:?} {:?}",
            e.message, e.hint, e.suggestions, e.device_log
        );
        assert!(!all.contains("hunter2") && !all.contains("unter2"), "{all}");
        assert_eq!(e.message, "fill sent ***");
    }
}
