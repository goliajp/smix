use super::*;

/// `smix wait-for <selector> --timeout <secs>` — re-uses `SimctlDriver::
/// wait_for` (same polling + transient-transport-retry semantics the SDK
/// path uses). Returns visible-elements snapshot on timeout.
pub async fn cmd_wait_for(
    selector_str: String,
    timeout_secs: u64,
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
    let timeout = Duration::from_secs(timeout_secs);
    // Waiting for text to appear is what the vision path is for, so this
    // polls rather than refusing. It cannot go through `wait_for`: that
    // resolves, and a resolve of an OCR needle is a no every time.
    if let Some(needle) = ocr_needle(&selector) {
        let budget = smix_driver::poll::Budget::new(timeout);
        loop {
            let look = budget.look();
            let seen = ocr_frame(d.as_ref(), needle, &ocr_locales).await?.is_some();
            if seen != absent {
                println!("{} {selector_str}", if absent { "gone" } else { "visible" });
                return Ok(());
            }
            if budget.spent_by(look) {
                return Err(ActError::Timeout {
                    selector: selector_str,
                    timeout_ms: timeout.as_millis() as u64,
                });
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    // Both arms report a timeout the same way. The waits are opposites
    // but the failure is not: in either case the screen did not reach
    // the state the caller asked for within the budget.
    let outcome = if absent {
        d.wait_for_not_visible(&selector, timeout).await
    } else {
        d.wait_for(&selector, timeout, None).await.map(|_| ())
    };
    match outcome {
        Ok(()) => {
            println!("{} {selector_str}", if absent { "gone" } else { "visible" });
            Ok(())
        }
        Err(_) => Err(ActError::Timeout {
            selector: selector_str,
            timeout_ms: timeout.as_millis() as u64,
        }),
    }
}
