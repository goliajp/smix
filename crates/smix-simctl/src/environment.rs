//! Simulator settings read and changed through simctl ui.

/// Build a read or write operation for a simulator UI setting.
pub fn arguments(udid: &str, setting: &str, value: Option<&str>) -> Result<Vec<String>, String> {
    let key = match setting {
        "appearance" => "appearance",
        "textSize" => "content_size",
        _ => {
            return Err(format!(
                "{setting} is not kept by an iOS simulator; it is set on the app at launch"
            ));
        }
    };
    Ok(["ui", udid, key]
        .into_iter()
        .chain(value)
        .map(str::to_owned)
        .collect())
}
