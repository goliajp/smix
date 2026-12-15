use crate::field_first::FieldSelection;
use crate::focus_moved::{self, BeforeKeys};
use crate::looked::TYPED;
use crate::tapped_field::TappedField;
use crate::*;
use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_wire::typed::Tapped;

impl IosDriver {
    /// Fill the named or focused field with the usual target lookup bound.
    pub async fn fill(
        &self,
        selector: &Selector,
        text: &str,
        ask: &TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
    ) -> Result<TypedRead, ExpectationFailure> {
        self.fill_for(
            selector,
            text,
            ask,
            include,
            clear_first,
            TargetLook::usual(),
        )
        .await
    }

    /// Fill text into the focused / matched input, and say what the field
    /// read back.
    ///
    /// **paced fill**: the swift runner's daemon `_XCT_sendString`
    /// path bursts every keystroke at up to 200 chars/sec, which on
    /// real-sim outraces React Native's `onChangeText` debounce on
    /// the main thread — only the leading 2-3 keystrokes commit
    /// before later ones are dropped by the JS thread reconciler. The
    /// whole text goes in one request, which the runner types at
    /// [`smix_runner_client::FILL_PACE`] keystrokes a second.
    ///
    /// **where it types**: a named field is looked for in the tree the way
    /// a tap looks for its target, for `look_for` (zero is one look), a match that
    /// takes text before any other, then tapped for focus, then typed into
    /// through the `focused` form. A field the screen does not hold fails
    /// as not found, before anything is sent that could type. Only the
    /// form that names no field types where focus already is without
    /// looking; the key-events mode changes how the runner sends the
    /// characters, never where.
    pub async fn fill_for(
        &self,
        selector: &Selector,
        text: &str,
        ask: &TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<TypedRead, ExpectationFailure> {
        let focused = Selector::Focused {
            focused: True(true),
        };
        let field = FieldSelection::new(selector, include);
        let tapped = self.tap_before_typing(&field, look_for).await?;
        let sent = self
            .paced_fill_sent(
                &focused,
                text,
                ask,
                include,
                clear_first,
                tapped.identity.as_ref(),
            )
            .await;
        let answer = match sent {
            Ok(Some(answer)) => answer,
            Ok(None) => return Ok(TypedRead::unread("nothing was typed")),
            Err(e) => return Err(self.fill_send_failure(&field, e).await),
        };
        let answer = focus_not_taken::check(self, "fill", &field, answer).await?;
        let before_keys = BeforeKeys::from(&answer);
        let read =
            crate::typed::read_of("fill", "/fill", Some(selector), answer, ask, tapped.said)?;
        Ok(focus_moved::read_field(self, &field, read, ask, text, before_keys).await)
    }

    async fn fill_send_failure(
        &self,
        field: &FieldSelection<'_>,
        e: RunnerTransportError,
    ) -> ExpectationFailure {
        if !matches!(field.asked, Selector::Focused { .. })
            && let Some(saw) = focus_not_taken::runner_saw(&e)
        {
            let now = self.tree(field.include).await.ok();
            return focus_not_taken::failure(field.asked, &saw, now.as_ref(), "typed");
        }
        self.failed(e).await
    }

    /// Post the whole text in one request, typed at [`FILL_PACE`]
    /// keystrokes a second; `None` when there was nothing to send.
    ///
    /// The pace is for React Native: the daemon types at up to 200 a
    /// second, and a field typed that fast commits its first two or three
    /// keys and drops the rest while its JS thread catches up. This used
    /// to be one request per character with a 50 ms pause between them,
    /// which paced it as well and cost a round trip per character — about
    /// 0.33 s each on a consumer's simulator.
    ///
    /// [`FILL_PACE`]: smix_runner_client::FILL_PACE
    async fn paced_fill_sent(
        &self,
        selector: &Selector,
        text: &str,
        ask: &TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        tapped: Option<&Tapped>,
    ) -> Result<Option<TypedAnswer>, smix_runner_client::RunnerTransportError> {
        // Nothing to type, but "fill it with nothing" is a request to
        // empty the field, and dropping it would leave the old value in
        // place.
        if text.is_empty() && !clear_first {
            return Ok(None);
        }
        self.runner
            .fill_paced(
                selector,
                text,
                ask,
                &TYPED,
                include,
                clear_first,
                smix_runner_client::FILL_PACE,
                tapped,
            )
            .await
            .map(Some)
    }

    /// Clear the focused input, or look for and tap the named field first,
    /// and say what the field held before and whether it read empty after.
    pub async fn clear(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<Cleared, ExpectationFailure> {
        let field = FieldSelection::new(selector, include);
        let tapped = self.tap_before_typing(&field, look_for).await?;
        let focused = Selector::Focused {
            focused: True(true),
        };
        let ask = TypedAsk::default();
        let answer = self
            .told(
                self.runner
                    .clear(&focused, &ask, &TYPED, include, tapped.identity.as_ref())
                    .await,
            )
            .await?;
        let answer = focus_not_taken::check(self, "clear", &field, answer).await?;
        crate::typed::cleared_of("clear", "/clear", Some(selector), answer, &ask, tapped.said)
    }

    async fn tap_before_typing(
        &self,
        field: &FieldSelection<'_>,
        look_for: Duration,
    ) -> Result<TappedField, ExpectationFailure> {
        if matches!(field.asked, Selector::Focused { .. }) {
            return Ok(TappedField::NOT_ASKED);
        }
        let outcome = self.tap_the_field(field, look_for).await?;
        // Focus can still be leaving the previous field when the tap answers.
        sleep(Duration::from_millis(300)).await;
        let identity = outcome
            .target
            .as_ref()
            .and_then(|target| Tapped::of(&target.identifier, &target.label, None));
        Ok(TappedField::named(&self.runner, identity))
    }

    /// Tap the field `selector` names for focus, a match that takes text
    /// before any other, looked for for `look_for`.
    async fn tap_the_field(
        &self,
        field: &FieldSelection<'_>,
        look_for: Duration,
    ) -> Result<ActOutcome, ExpectationFailure> {
        self.tap_for(field.target(), field.include, look_for)
            .await
            .map_err(|e| field.say_failure(e))
    }
}
