use super::ExpectationFailure;
use super::masked_selector::mask_selector;
use smix_error::{
    fold_secret_case, mask_declared_field, mask_declared_secret, mask_field, mask_secret as mask,
    mask_typed, mask_what_is_left,
};
use smix_runner_wire::typed::TypedRead;

impl ExpectationFailure {
    /// This failure with `secret` masked wherever it says anything: the
    /// message, the hint, the selector, suggestions, device log lines, the
    /// texts, names and identifiers of the elements it lists, the identifier
    /// of the one that held the focus, and the reading's sentences. A runner
    /// that quotes what a field held ("holds \"un1-first\"") quotes part of
    /// what was typed, so a quoted piece of the secret is masked too.
    ///
    /// A reading this failure carries (`typed`) that holds the secret in
    /// any case, or a piece of it, loses its text and the message is built
    /// again from the lengths: an exact-case mask would leave `HUNTER2`
    /// for `hunter2`. The value read (`read`) is then that reading's, the
    /// length in place of the text.
    ///
    /// The rest holds no typed text: an element's type and role are the
    /// platform's words, and a window is named by its app's package. A
    /// screenshot is an image and is not masked.
    #[must_use]
    pub fn without_secret(mut self, secret: &str) -> Self {
        if secret.is_empty() {
            return self;
        }
        if let Some(typed) = self.typed.take() {
            let typed = if typed_holds_secret(&typed, secret) {
                let mut unsaid = texts_of(&typed);
                unsaid.push(fold_secret_case(secret));
                self.suggestions.retain(|s| {
                    let s = fold_secret_case(s);
                    !unsaid.iter().any(|text| s.contains(text))
                });
                let typed = typed_without_secret(typed, secret);
                let verb = self.typed_verb.as_deref().unwrap_or("fill");
                self.message = typed.sentence(verb);
                typed
            } else {
                typed_without_secret(typed, secret)
            };
            // `read` was taken from the reading before it lost its text
            if self.read.is_some() {
                self.read = typed.read_value();
            }
            self.typed = Some(typed);
        }
        self.mask_sentences(|said| mask_declared_secret(said, secret));
        self.mask_device_log(|said| mask_declared_secret(said, secret));
        self.mask_elements(|said| mask_declared_field(said, secret));
        self.mask_names(|said| mask_declared_field(said, secret));
        self
    }

    /// This failure with the text typed masked, exact case, for every
    /// fill, secret or not. A failure that carries a reading was worded by
    /// smix from the reading, which is printed as read: only the device log
    /// and what the listed elements show are masked then, and the sentences
    /// too when it is a refusal for the focus, which quotes no reading.
    /// Spared are `typed`, the selector, the identifiers of the elements, and
    /// in a sentence a piece of the text that is written `id="…"`.
    #[must_use]
    pub fn without_typed(mut self, typed_text: &str) -> Self {
        if typed_text.is_empty() {
            return self;
        }
        if self.typed.is_none() || self.focus.is_some() {
            self.mask_sentences(|said| mask_typed(said, typed_text));
        }
        self.mask_device_log(|said| mask(said, typed_text));
        self.mask_elements(|said| mask_field(said, typed_text));
        self
    }

    /// This failure with what [`Self::without_secret`] and
    /// [`Self::without_typed`] left of `secrets` masked in the message, the
    /// hint, the suggestions and the device log
    /// ([`mask_what_is_left`]). For a failure about to be printed or stored:
    /// nothing may mask it afterwards.
    #[must_use]
    pub fn without_what_is_left<S: AsRef<str>>(mut self, secrets: &[S]) -> Self {
        self.mask_sentences(|said| mask_what_is_left(said, secrets));
        self.mask_device_log(|said| mask_what_is_left(said, secrets));
        self
    }

    /// The message, the hint and the suggestions.
    fn mask_sentences(&mut self, mask: impl Fn(&str) -> String) {
        self.message = mask(&self.message);
        self.hint = self.hint.as_deref().map(&mask);
        for s in &mut self.suggestions {
            *s = mask(s);
        }
    }

    fn mask_device_log(&mut self, mask: impl Fn(&str) -> String) {
        for line in &mut self.device_log {
            *line = mask(line);
        }
    }

    /// What the listed elements show.
    fn mask_elements(&mut self, mask: impl Fn(&str) -> String) {
        for e in &mut self.visible_elements {
            e.text = e.text.as_deref().map(&mask);
            e.name = e.name.as_deref().map(&mask);
        }
    }

    /// What names an element: the selector, and the identifiers of the
    /// listed elements and of the one that held the focus.
    fn mask_names(&mut self, mask: impl Fn(&str) -> String) {
        if let Some(selector) = &mut self.selector {
            mask_selector(selector, &mask);
        }
        for e in &mut self.visible_elements {
            e.id = e.id.as_deref().map(&mask);
        }
        let held_focus = self.focus.as_mut().and_then(|f| f.focused.as_mut());
        if let Some(focused) = held_focus {
            focused.identifier = focused.identifier.as_deref().map(&mask);
        }
    }
}

/// `typed` with a declared secret out of everything it says: the texts read
/// are left out, lengths kept, when one of them holds it
/// ([`typed_holds_secret`]), and the sentences, which can name the element
/// that held the focus, have it masked.
#[must_use]
pub fn typed_without_secret(typed: TypedRead, secret: &str) -> TypedRead {
    if secret.is_empty() {
        return typed;
    }
    let typed = if typed_holds_secret(&typed, secret) {
        typed.without_text()
    } else {
        typed
    };
    typed.with_words_masked(|said| mask_declared_secret(said, secret))
}

/// Whether a reading contains the secret in any case, or a piece of it
/// at least three characters long.
#[must_use]
pub fn typed_holds_secret(typed: &TypedRead, secret: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    let secret = fold_secret_case(secret);
    texts_of(typed)
        .iter()
        .any(|t| t.contains(&secret) || (t.chars().count() >= 3 && secret.contains(t)))
}

/// Every text the reading says, lower-cased; an empty one says nothing.
fn texts_of(typed: &TypedRead) -> Vec<String> {
    [
        typed.before(),
        typed.after(),
        typed.remains(),
        typed.previous(),
    ]
    .into_iter()
    .flatten()
    .filter_map(|h| h.text.as_deref())
    .filter(|t| !t.is_empty())
    .map(fold_secret_case)
    .collect()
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

    fn read_as(typed: usize, read: &str) -> ExpectationFailure {
        use smix_runner_wire::typed::{Held, TypedFacts, TypedRead};
        let typed = TypedRead::differs(TypedFacts {
            after: Some(Held::shown(read.chars().count(), false, Some(read.into()))),
            typed_chars: typed,
            ..TypedFacts::default()
        });
        let mut e = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::AssertionFailed),
            message: typed.sentence("fill"),
            suggestions: vec![format!("reads: \"{read}\""), "look again".into()],
            ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
        });
        e.typed = Some(typed);
        e.typed_verb = Some("fill".into());
        e
    }

    #[test]
    fn a_declared_secret_leaves_a_reading_in_any_case_or_piece() {
        for read in ["HUNTER", "HUNTER2", "hunter"] {
            let e = read_as(7, read).without_secret("hunter2");
            let after = e.typed.as_ref().unwrap().after().unwrap();
            assert_eq!((after.text.as_deref(), after.chars), (None, read.len()));
            let lower = e.message.to_lowercase();
            assert!(!lower.contains("hunter"), "{}", e.message);
            // a suggestion that quotes what was read goes; the other stays
            assert_eq!(e.suggestions, ["look again"], "{read}");
            assert!(
                e.message.contains(&format!("{} characters", read.len())),
                "{}",
                e.message
            );
        }
    }

    #[test]
    fn the_value_read_of_a_secret_is_its_length() {
        let mut e = read_as(9, "s3cretPI");
        e.read = e.typed.as_ref().and_then(TypedRead::read_value);
        let e = e.without_secret("s3cretPIN");
        assert_eq!(e.read, Some(smix_runner_wire::ReadValue::chars(8)));
        let said = format!("{e:?}\n{}", serde_json::to_string(&e).unwrap());
        assert!(!said.to_lowercase().contains("s3cr"), "{said}");
        // the pair: a reading that holds no part of the secret keeps its text
        let mut e = read_as(9, "other");
        e.read = e.typed.as_ref().and_then(TypedRead::read_value);
        let e = e.without_secret("s3cretPIN");
        assert_eq!(
            e.read,
            Some(smix_runner_wire::ReadValue::of("other".into()))
        );
    }

    #[test]
    fn a_secret_reading_folds_greek_sigma() {
        let greek = read_as(2, "ΟΣ").without_secret("ος");
        assert_eq!(greek.typed.unwrap().after().unwrap().text, None);
    }

    #[test]
    fn only_declared_secrets_mask_mixed_case_in_visible_elements_and_device_logs() {
        use smix_screen::{ElementSummary, Rect};
        let with_facts = |mut e: ExpectationFailure| {
            e.visible_elements.push(ElementSummary {
                role: None,
                id: Some("email".into()),
                name: Some("label HuntEr2, hunter2".into()),
                text: Some("UnTER2".into()),
                bounds: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 10.0,
                    h: 10.0,
                },
                enabled: true,
            });
            e.device_log = vec![
                r#"HuntEr2 logged "UnTER2" and hunter2"#.into(),
                "still alive".into(),
            ];
            e
        };
        let with_reading = with_facts(read_as(7, "HuntEr2"));
        let mut no_reading = with_facts(read_as(7, "HuntEr2"));
        no_reading.typed = None;
        for e in [with_reading, no_reading] {
            let ordinary = e.clone().without_typed("hunter2");
            assert_eq!(
                ordinary.visible_elements[0].name.as_deref(),
                Some("label HuntEr2, ***")
            );
            assert_eq!(ordinary.visible_elements[0].text.as_deref(), Some("UnTER2"));
            assert_eq!(
                ordinary.device_log,
                [r#"HuntEr2 logged "UnTER2" and ***"#, "still alive"]
            );
            if let Some(read) = &ordinary.typed {
                assert_eq!(read.after().unwrap().text.as_deref(), Some("HuntEr2"));
            }

            let secret = e.without_secret("hunter2");
            assert_eq!(
                secret.visible_elements[0].name.as_deref(),
                Some("label ***, ***")
            );
            assert_eq!(secret.visible_elements[0].text.as_deref(), Some("***"));
            assert_eq!(
                secret.device_log,
                [r#"*** logged "***" and ***"#, "still alive"]
            );
            assert_eq!(secret.visible_elements[0].id.as_deref(), Some("email"));
        }
    }

    #[test]
    fn the_text_typed_is_masked_only_where_smix_did_not_word_the_reading() {
        let e = read_as(5, "HELLO").without_typed("hello");
        assert_eq!(
            e.typed.unwrap().after().unwrap().text.as_deref(),
            Some("HELLO")
        );
        let e = read_as(3, "hello").without_typed("hel");
        assert_eq!(e.message.matches("hello").count(), 1, "{}", e.message);
        assert_eq!(e.message.matches("***").count(), 0, "{}", e.message);
        let e = read_as(5, "hellohello").without_typed("hello");
        assert_eq!(e.message.matches("hellohello").count(), 1, "{}", e.message);
        // the pair: a failure without a reading is masked as before
        let plain = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "fill sent hunter2".into(),
            ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
        })
        .without_typed("hunter2");
        assert_eq!(plain.message, "fill sent ***");
    }
}
