use super::*;

/// `smix wait-for <selector> --timeout-ms <ms>` — re-uses `SimctlDriver::
/// wait_for` (same polling + transient-transport-retry semantics the SDK
/// path uses). Returns visible-elements snapshot on timeout.
pub async fn cmd_wait_for(
    selector_str: String,
    timeout_ms: u64,
    port: u16,
    platform: Platform,
    absent: bool,
    ocr_locales: Vec<String>,
) -> Result<(), ActError> {
    let selector = parse_selector(&selector_str)
        .map_err(|why| ActError::BadSelector(selector_str.clone(), why))?;
    if matches!(selector, Selector::Point { .. }) {
        return Err(ActError::BadSelector(
            selector_str.clone(),
            "a point names a place, not an element, so there is nothing here to \
             wait for. Only `smix tap` takes one"
                .into(),
        ));
    }
    let d = driver_for(platform, port);
    let timeout = Duration::from_millis(timeout_ms);
    let began = std::time::Instant::now();
    let waited = move || began.elapsed().as_millis() as u64;
    // the wait ended as asked: the element is there, or with --absent gone
    // an absence adds how it was read: `applicationWindows` and `unreadLooks`
    let ended = |read: &[(&str, serde_json::Value)]| {
        if crate::outcome::json() {
            let mut fields = wait_fields(!absent, waited());
            fields.extend(read.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
            crate::outcome::print_read(true, &fields);
        }
    };
    // the budget ran out with the element still gone, or with --absent
    // still there: one failure, with the fields of an answer kept in it
    let timed_out = |selector: String, more: &[(&str, serde_json::Value)]| {
        let mut read = wait_fields(absent, waited());
        read.extend(more.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
        ActError::Timeout {
            selector,
            timeout_ms: timeout.as_millis() as u64,
            read,
        }
    };
    // Waiting for text to appear is what the vision path is for, so this
    // polls rather than refusing. It cannot go through `wait_for`: that
    // resolves, and a resolve of an OCR needle is a no every time.
    if let Some(needle) = ocr_needle(&selector) {
        let budget = smix_driver::poll::Budget::new(timeout);
        loop {
            let look = budget.look();
            let seen = ocr_frame(d.as_ref(), needle, &ocr_locales).await?.is_some();
            // pixels are a reading, of no window, and every look reads them
            let read = [
                ("applicationWindows", serde_json::Value::Null),
                ("unreadLooks", 0.into()),
            ];
            if seen != absent {
                ended(if absent { &read } else { &[] });
                println!("{} {selector_str}", if absent { "gone" } else { "visible" });
                return Ok(());
            }
            if budget.spent_by(look) {
                return Err(timed_out(
                    selector_str,
                    if absent {
                        read.get(1..).unwrap_or_default()
                    } else {
                        &[]
                    },
                ));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    if absent {
        return match smix_driver::absence::wait(d.as_ref(), &selector, timeout).await {
            Ok(gone) => {
                ended(&[
                    ("applicationWindows", gone.application_windows.into()),
                    ("unreadLooks", gone.unread_looks.into()),
                ]);
                println!("gone {selector_str}");
                Ok(())
            }
            // a screen without the app answers nothing about the element:
            // said as itself, never as a timeout that found it
            Err(e) if e.code == smix_error::FailureCode::ScreenNotRead => {
                let unread = e.unread_looks.unwrap_or(0);
                Err(ActError::prompt(e).with_own("unreadLooks", unread.into()))
            }
            Err(e) if e.code == smix_error::FailureCode::DriverError => Err(ActError::line(e)),
            Err(e) => Err(timed_out(
                selector_str,
                &[("unreadLooks", e.unread_looks.unwrap_or(0).into())],
            )),
        };
    }
    // a timeout is reported as for --absent: the screen did not reach the
    // state the caller asked for within the budget
    let outcome = d.wait_for(&selector, timeout, None).await.map(|_| ());
    match outcome {
        Ok(()) => {
            ended(&[]);
            println!("visible {selector_str}");
            Ok(())
        }
        // the wait ended on a look that could not be made, not on the screen
        Err(e) if e.code == smix_error::FailureCode::DriverError => Err(ActError::line(e)),
        Err(_) => Err(timed_out(selector_str, &[])),
    }
}

/// What `smix wait-for --json` prints beside `ok`: whether the element was
/// on screen when the wait ended, and how long the wait took.
pub(crate) fn wait_fields(
    found: bool,
    waited_ms: u64,
) -> serde_json::Map<String, serde_json::Value> {
    crate::outcome::fields!({ "found": found, "waitedMs": waited_ms })
}
