//! What a command prints with `--json`: one object, the command's own
//! fields and `ok` on the same level, with nothing wrapped around them.

use serde::Serialize;
use smix_simctl::registry::DeviceKind;

/// The object a read command prints: `fields` with `ok` beside them.
///
/// # Panics
///
/// When `fields` does not serialize to an object or already has an `ok`:
/// either is a mistake in the command, not something a run can cause.
pub(crate) fn read_object<T: Serialize>(ok: bool, fields: &T) -> serde_json::Value {
    let serde_json::Value::Object(mut object) =
        serde_json::to_value(fields).expect("a command's fields serialize")
    else {
        panic!("a command's --json fields are an object");
    };
    let before = object.insert("ok".into(), ok.into());
    assert!(before.is_none(), "a command's fields already name `ok`");
    serde_json::Value::Object(object)
}

/// Print [`read_object`] on stdout.
pub(crate) fn print_read<T: Serialize>(ok: bool, fields: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(&read_object(ok, fields)).expect("an object prints")
    );
}

/// A device's kind as `--json` spells it.
pub(crate) fn device_kind_word(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Simulator => "simulator",
        DeviceKind::Emulator => "emulator",
        DeviceKind::PhysicalIos => "physical-ios",
        DeviceKind::PhysicalAndroid => "physical-android",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_sits_beside_the_command_s_own_fields() {
        #[derive(Serialize)]
        struct Fields {
            devices: Vec<u8>,
        }
        let said = read_object(false, &Fields { devices: vec![1] });
        assert_eq!(said, serde_json::json!({ "devices": [1], "ok": false }));
    }

    #[test]
    fn every_kind_has_its_own_word() {
        let words: std::collections::BTreeSet<&str> = DeviceKind::ALL
            .iter()
            .map(|k| device_kind_word(*k))
            .collect();
        assert_eq!(words.len(), 4);
    }
}
