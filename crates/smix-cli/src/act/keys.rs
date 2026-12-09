use super::*;

/// `smix press-key <key-name>` — press a key named as a flow's
/// `pressKey` names it ([`KeyName::from_name`]).
pub async fn cmd_press_key(key_str: String, port: u16, platform: Platform) -> Result<(), ActError> {
    let key = KeyName::from_name(&key_str)
        .map_err(|e| ActError::BadSelector(format!("key:{key_str}"), e.to_string()))?;
    let failed = |e| ActError::Transport(format!("{e}"));
    if key != KeyName::Back {
        let pressed = driver_for(platform, port).press_key(key).await;
        pressed.map_err(failed)?;
        println!("pressed key:{key_str}");
        changes::PRESS_KEY.unread(acted_on()).print();
        return Ok(());
    }
    // the trait's back drops which of its readings the runner settled by
    let settled_by = match platform {
        Platform::Ios => {
            let d = SimctlDriver::new(runner_client(port));
            d.back_saying().await
        }
        Platform::Android => {
            let d = AndroidDriver::new(runner_client(port));
            d.back_saying().await
        }
    };
    let verified = back_seen(settled_by.map_err(failed)?.as_deref());
    println!("pressed key:{key_str}");
    changes::PRESS_KEY.read(acted_on(), verified).print();
    Ok(())
}
