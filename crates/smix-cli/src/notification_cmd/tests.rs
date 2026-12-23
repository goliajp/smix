use super::*;

fn notice(title: &str, body: &str) -> Notice {
    Notice {
        id: String::new(),
        title: title.into(),
        subtitle: String::new(),
        body: body.into(),
        at: None,
        auto_cancel: true,
    }
}

fn row(title: &str, body: &str, y: f64) -> Row {
    Row {
        title: title.into(),
        body: body.into(),
        at: (0.5, y),
        banner: false,
        unfold: None,
    }
}

#[test]
fn the_list_is_a_field_of_one_object() {
    let all = [notice("A", "1"), notice("B", "2")];
    let rows = [row("B", "2", 0.2)];
    let said = crate::outcome::read_object(true, &list_fields(&all, Some(&rows), None));
    assert_eq!(said["ok"], true);
    let listed = said["notifications"].as_array().expect("an array");
    assert_eq!(listed.len(), 2, "{said}");
    assert_eq!(
        listed[1],
        serde_json::json!({
            "index": 1, "id": "", "title": "B", "subtitle": "", "body": "2",
            "at": null, "where": "list",
        })
    );
    assert_eq!(listed[0]["where"], "hidden");
    // no runner looked, so where each one shows is not known
    let unread = list_fields(&all, None, Some("not read"));
    assert_eq!(unread["notifications"][0]["where"], serde_json::Value::Null);
    assert_eq!(
        unread["notRead"],
        serde_json::json!({ "where": "not read" })
    );
    assert_eq!(said["notRead"], serde_json::json!({}));
}

#[test]
fn a_row_is_found_by_its_words_and_its_place_among_the_same() {
    let all = [notice("A", "1"), notice("B", "2"), notice("A", "1")];
    let rows = [row("A", "1", 0.1), row("B", "2", 0.2), row("A", "1", 0.3)];
    assert_eq!(row_of(&all, 2, &rows).map(|r| r.at.1), Some(0.3));
    assert_eq!(row_of(&all, 1, &rows).map(|r| r.at.1), Some(0.2));
    assert_eq!(row_of(&all, 2, &rows[..1]), None, "folded away");
    let three = [notice("A", "1"), notice("A", "1"), notice("A", "1")];
    let two = [row("A", "1", 0.1), row("A", "1", 0.3)];
    assert_eq!(row_of(&three, 1, &two), None, "which two are drawn?");
    assert_eq!(row_of(&three, 0, &two).map(|r| r.at.1), Some(0.1));
    let untitled = [notice("", "1")];
    assert!(row_of(&untitled, 0, &[row("The App", "1", 0.1)]).is_some());
}

#[test]
fn a_title_names_the_newest_and_a_miss_says_what_there_is() {
    let all = [notice("A", "1"), notice("B", "2"), notice("A", "3")];
    assert_eq!(which(&all, Some("A"), None, "x"), Ok(0));
    assert_eq!(which(&all, None, Some(2), "x"), Ok(2));
    assert!(
        which(&all, Some("C"), None, "x")
            .unwrap_err()
            .contains("\"B\"")
    );
    assert!(
        which(&all, None, Some(3), "x")
            .unwrap_err()
            .contains("index 3")
    );
    assert!(
        which(&[], Some("C"), None, "x")
            .unwrap_err()
            .contains("none")
    );
}
