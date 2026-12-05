
use super::*;

const UDID: &str = "00000000-0000000000000000";
const PASTE_TEXT: &str =
    include_str!("../../tests/fixtures/devicectl/pasteboard-paste.text.sim.json");
const PASTE_NO_TEXT: &str =
    include_str!("../../tests/fixtures/devicectl/pasteboard-paste.no-text.sim.json");

// 30 bytes, as the fixture's contentSize says: multi-byte characters
// and an inner newline, no trailing one.
const THIRTY_BYTES: &str = "smix 剪贴板\nsecond line ✓";

#[test]
fn copy_and_paste_name_the_device_and_only_name_a_pasteboard_when_told_to() {
    let general = DevicectlClient::new(UDID);
    assert_eq!(
        general.argv(DevicectlVerb::PasteboardCopy {
            json_output: "/tmp/a.json"
        }),
        [
            "device",
            "pasteboard",
            "copy",
            "--device",
            UDID,
            "--json-output",
            "/tmp/a.json"
        ]
    );
    let named = DevicectlClient::new(UDID).on_pasteboard("smix.e2e.probe");
    assert_eq!(
        named.argv(DevicectlVerb::PasteboardPaste {
            json_output: "/tmp/a.json"
        }),
        [
            "device",
            "pasteboard",
            "paste",
            "--device",
            UDID,
            "--device-pasteboard",
            "smix.e2e.probe",
            "--json-output",
            "/tmp/a.json"
        ]
    );
}

#[test]
fn what_was_pasted_is_the_bytes_devicectl_says_it_sent() {
    assert_eq!(THIRTY_BYTES.len(), 30);
    let text = pasteboard_text(THIRTY_BYTES.as_bytes().to_vec(), PASTE_TEXT).expect("30 of 30");
    assert_eq!(text, THIRTY_BYTES);

    let short = pasteboard_text(THIRTY_BYTES.as_bytes()[..29].to_vec(), PASTE_TEXT)
        .expect_err("29 bytes against a contentSize of 30");
    assert!(short.to_string().contains("contentSize"), "{short}");
}

#[test]
fn a_pasteboard_with_no_text_on_it_reads_as_empty() {
    assert_eq!(
        pasteboard_text(Vec::new(), PASTE_NO_TEXT).expect("empty"),
        ""
    );
}

#[test]
fn bytes_that_are_not_text_are_not_turned_into_text() {
    let json = r#"{"info":{"outcome":"success"},"result":{"contentSize":2}}"#;
    let err = pasteboard_text(vec![0xff, 0xfe], json).expect_err("not UTF-8");
    assert!(err.to_string().contains("UTF-8"), "{err}");
}
