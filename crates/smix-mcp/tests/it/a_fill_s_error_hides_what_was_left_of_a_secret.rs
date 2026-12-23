//! The error of a fill whose runner answered with another server's page: the
//! page repeats what was sent, and neither the beginning of a secret at the
//! page's cut nor a secret with its characters escaped is in it.

use super::a_fill_that_reads_other_text_is_an_error::{error, message, serving, tool};
use super::plain_runner::Answer;
use serde_json::json;

/// `"error":"not_found"` keeps the page in the failure of a secret fill.
const LEAD: &str = r#"<html>bad gateway {"error":"not_found","request":""#;

#[test]
fn a_page_that_repeats_the_secret_shows_none_of_it() {
    let pad = "=".repeat(200 - LEAD.len() - "hunter2-ma".len());
    let mut walked = 0;
    for (secret, page, left) in [
        (
            "hunter2-marker",
            format!("{LEAD}{pad}hunter2-marker end</html>"),
            format!("{LEAD}{pad}***…"),
        ),
        (
            r#"pa"ss-word1"#,
            format!(r#"{LEAD}[pa\"ss-word1]"}}</html>"#),
            format!(r#"{LEAD}[***]"}}</html>"#),
        ),
    ] {
        let (mut server, _asked, _machine) =
            serving(vec![Answer::new("502 Bad Gateway", page)], true);
        let arguments = json!({ "target": { "id": "phone" }, "text": secret, "secret": true });
        let (reply, wire) = tool(&mut server, 3, "smix_fill", arguments);
        let said = message(error(&reply));
        assert!(said.contains(&left), "{said}");
        for part in ["hunter2", "pa\\", "ss-word"] {
            assert!(!wire.contains(part), "{wire}");
        }
        walked += 1;
    }
    assert_eq!(walked, 2);
}
