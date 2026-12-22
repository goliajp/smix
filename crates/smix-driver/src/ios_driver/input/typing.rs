use crate::field_first::FieldSelection;
use crate::focus_moved::{self, BeforeKeys};
use crate::ios_driver::touch::NamedAs;
use crate::looked::TYPED;
use crate::shared_name::{Count, NameWithheld, sole_field_centre};
use crate::tapped_field::TappedField;
use crate::*;
use smix_host_coord_resolver::resolve_to_norm_coord;
use smix_runner_client::InputDispatchMode;
use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_wire::typed::{Tapped, TappedSaid};
use smix_selector_resolver::resolve_selector;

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
    /// looking. The host taps and names the same field with or without the
    /// key-events mode; with it, iOS types even when the focus was not seen
    /// in that field.
    pub async fn fill_for(
        &self,
        selector: &Selector,
        text: &str,
        ask: &TypedAsk,
        include: Option<IncludeScope>,
        clear_first: bool,
        look_for: Duration,
    ) -> Result<TypedRead, ExpectationFailure> {
        let ask = &self.in_client_mode(ask);
        let field = FieldSelection::new(selector, include);
        let tapped = self
            .tap_before_typing(&field, look_for, (text, ask))
            .await?;
        let Some(answer) = self
            .fill_judged(&field, text, ask, clear_first, &tapped)
            .await?
        else {
            return Ok(TypedRead::unread("nothing was typed"));
        };
        let before_keys = BeforeKeys::from(&answer);
        let read =
            crate::typed::read_of("fill", "/fill", Some(selector), answer, ask, tapped.said)?;
        let focused = before_keys.focused.clone();
        let read = focus_moved::read_field(self, &field, read, ask, text, before_keys).await;
        let inputs = &tapped.inputs;
        Ok(inputs.warned_in(selector, ask.secret, focused.as_ref(), read))
    }

    /// Send the fill into the focus with `tapped` as its target, and turn a
    /// refusal into a failure; `None` when there was nothing to send.
    pub(super) async fn fill_judged(
        &self,
        field: &FieldSelection<'_>,
        text: &str,
        ask: &TypedAsk,
        clear_first: bool,
        tapped: &TappedField,
    ) -> Result<Option<TypedAnswer>, ExpectationFailure> {
        let focused = Selector::Focused {
            focused: True(true),
        };
        let sent = self
            .paced_fill_sent(
                &focused,
                text,
                ask,
                field.include,
                clear_first,
                tapped.identity.as_ref(),
            )
            .await;
        let answer = match sent {
            Ok(Some(answer)) => answer,
            Ok(None) => return Ok(None),
            Err(e) => return Err(self.fill_send_failure(field, e, tapped, ask.secret).await),
        };
        focus_not_taken::check(self, "fill", field, answer, tapped, ask.secret)
            .await
            .map(Some)
    }

    async fn fill_send_failure(
        &self,
        field: &FieldSelection<'_>,
        e: RunnerTransportError,
        tapped: &TappedField,
        secret: bool,
    ) -> ExpectationFailure {
        if !matches!(field.asked, Selector::Focused { .. })
            && let Some(saw) = focus_not_taken::runner_saw(&e)
        {
            let now = self.tree(field.include).await.ok();
            let e = focus_not_taken::failure(field.asked, &saw, now.as_ref(), "typed");
            return tapped.inputs.told_in(field.asked, secret, e);
        }
        self.typing_refused("fill", field, e, tapped.withheld).await
    }

    /// The failure `e` is for a request that typed or cleared `field`.
    async fn typing_refused(
        &self,
        verb: &str,
        field: &FieldSelection<'_>,
        e: RunnerTransportError,
        withheld: Option<NameWithheld>,
    ) -> ExpectationFailure {
        match focus_not_taken::older_than_a_place(verb, field.asked, e, withheld) {
            Ok(older) => older,
            Err(e) => self.failed(e).await,
        }
    }

    /// `ask`, sent in key-events mode when the client is in that mode, so
    /// that its reading is judged as the request was sent.
    pub(super) fn in_client_mode(&self, ask: &TypedAsk) -> TypedAsk {
        let mode = self.runner.input_dispatch_mode() == Some(InputDispatchMode::KeyEvents);
        TypedAsk {
            key_events: ask.key_events || mode,
            ..ask.clone()
        }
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
        ask: &TypedAsk,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<Cleared, ExpectationFailure> {
        let ask = &self.in_client_mode(ask);
        let field = FieldSelection::new(selector, include);
        let tapped = self.tap_before_typing(&field, look_for, ("", ask)).await?;
        let focused = Selector::Focused {
            focused: True(true),
        };
        let sent = self
            .runner
            .clear(&focused, ask, &TYPED, include, tapped.identity.as_ref())
            .await;
        let answer = match sent {
            Ok(answer) => answer,
            Err(e) => {
                return Err(self
                    .typing_refused("clear", &field, e, tapped.withheld)
                    .await);
            }
        };
        let answer =
            focus_not_taken::check(self, "clear", &field, answer, &tapped, ask.secret).await?;
        crate::typed::cleared_of("clear", "/clear", Some(selector), answer, ask, tapped.said)
    }

    /// Tap the field for focus and say what the request names as its
    /// target: what names the element, and where the touch went. An
    /// element with no name, whose name another field has too, or that is no
    /// field and has another element's name, is judged by its place, and it can move when the keyboard comes up, so
    /// its place is read once more after the tap; when that reading does not
    /// find it, the place of the tap is sent and said to be that. A name that
    /// names no field and is another element's, in either reading, is not
    /// sent. A warning of a missed tap is masked by `text`, what will be
    /// typed, empty for a clear, and `ask`.
    async fn tap_before_typing(
        &self,
        field: &FieldSelection<'_>,
        look_for: Duration,
        (text, ask): (&str, &TypedAsk),
    ) -> Result<TappedField, ExpectationFailure> {
        if matches!(field.asked, Selector::Focused { .. }) {
            return Ok(TappedField::NOT_ASKED);
        }
        let (outcome, point, by) = self.tap_the_field(field, look_for).await?;
        crate::landing::warn_of_a_miss(&outcome, |why| crate::typed::unsaid(why, text, ask));
        let (shared, withheld) = (by.count.name_is_shared(), by.count.names_no_field());
        let named = outcome
            .target
            .as_ref()
            .filter(|_| withheld.is_none())
            .and_then(|target| Tapped::of(&target.identifier, &target.label, None));
        let place_tells = shared || named.is_none();
        let at = |point| match &named {
            Some(named) => named.clone().with_point(point),
            None => placed(point),
        };
        let mut tapped = TappedField::after_tap(Platform::Ios, Some(at(point))).await;
        tapped.withheld = withheld;
        tapped.inputs = by.inputs.tapped_at((point[0], point[1]));
        if !place_tells {
            return Ok(tapped);
        }
        match self.place_now(field, shared).await {
            Some((now, count, point)) if named.is_none() => {
                tapped.withheld = withheld.or(count.names_no_field());
                let now = now.filter(|_| tapped.withheld.is_none());
                tapped.identity = Some(now.unwrap_or_else(|| placed(point)).with_point(point));
            }
            Some((.., point)) => tapped.identity = Some(at(point)),
            None => tapped.said = TappedSaid::NotFoundAgain,
        }
        Ok(tapped)
    }

    /// What names the field in one more reading of the tree, who else goes by
    /// that, and where the field is now: with `shared`, in the one field a
    /// wrapper holds, since the runner asks whether the focused field holds
    /// the place. `None` when that reading could not be made or does not
    /// place it.
    async fn place_now(
        &self,
        field: &FieldSelection<'_>,
        shared: bool,
    ) -> Option<(Option<Tapped>, Count, [f64; 2])> {
        let tree = self.perceived_with_retry(field.include).await.ok()?.root;
        let (nx, ny) = resolve_to_norm_coord(&tree, field.target()).ok()?;
        let node = resolve_selector(&tree, field.target())?;
        let inside = shared.then(|| sole_field_centre(&tree, node)).flatten();
        let name = |s: &Option<String>| s.clone().unwrap_or_default();
        let named = Tapped::of(&name(&node.identifier), &name(&node.label), None);
        let count = Count::of(&tree, node, named.as_ref());
        Some((named, count, inside.unwrap_or([nx, ny])))
    }

    /// Tap the field `selector` names for focus, a match that takes text
    /// before any other, looked for for `look_for`.
    async fn tap_the_field(
        &self,
        field: &FieldSelection<'_>,
        look_for: Duration,
    ) -> Result<(ActOutcome, [f64; 2], NamedAs), ExpectationFailure> {
        self.tap_at_aim(field.target(), field.include, look_for)
            .await
            .map_err(|e| field.say_failure(e))
    }
}

/// A target named by its place alone.
pub(super) fn placed(point: [f64; 2]) -> Tapped {
    Tapped {
        identifier: None,
        label: None,
        text: None,
        point: Some(point),
        shared: false,
    }
}
