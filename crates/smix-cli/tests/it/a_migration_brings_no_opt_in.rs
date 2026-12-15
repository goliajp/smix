//! `smix lease migrate` records a phone's names and not its opt-in, and says
//! so in its text, its rehearsal and its result.

use super::a_checkout_s_opt_in_does_not_count::{names, old_book, old_book_at, reaches, refused};
use super::a_destructive_opt_in_is_taken_back::{PHONE, allow, host, listed, revoke};
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use serde_json::{Value, json};

const GRANT: &str = "smix sim allow-destructive --device old";
const REVOKE: &str = "smix sim revoke-destructive --device phone";

fn said(host: &Host, args: &[&str]) -> String {
    let out = host.run(args);
    assert!(out.status.success(), "{}", text(&out));
    text(&out)
}

fn answered(host: &Host, args: &[&str]) -> Value {
    let args = [args, &["--json"]].concat();
    let out = host.run(&args);
    assert!(out.status.success(), "{}", text(&out));
    object(&out, "lease migrate")
}

#[test]
fn a_migration_after_a_revoke_does_not_reopen_the_phone() {
    let host = host("migrate-closed", &[("phone", PHONE, "physical-android")]);
    old_book(&host, &[("old", true)]);
    allow(&host, "phone");
    revoke(&host, "phone");
    said(&host, &["sim", "unregister", "phone"]);

    let rehearsed = said(&host, &["lease", "migrate", "--dry-run"]);
    names(&rehearsed, &["old is recorded", "sims.json", GRANT]);
    let book = host.dir.path().join(".smix").join("sims.json");
    let book = book.canonicalize().expect("the book is there");
    let want = json!([{
        "alias": "old", "id": PHONE, "book": book.display().to_string(), "command": GRANT,
    }]);
    for args in [
        &["lease", "migrate", "--dry-run"][..],
        &["lease", "migrate"],
    ] {
        let answer = answered(&host, args);
        assert_eq!(answer["optInsNotCarried"], want, "{answer}");
        assert_eq!(answer["refusalsNotCarried"], json!([]), "{answer}");
    }
    assert_eq!(listed(&host), [("old".to_string(), json!(false))]);
    for name in ["old", PHONE] {
        refused(&host, name);
    }
    allow(&host, "old");
    assert!(reaches(&host, "old"));
}

#[test]
fn two_checkout_books_names_migrate_without_their_opt_ins() {
    let host = host("migrate-two-books", &[("phone", PHONE, "physical-android")]);
    allow(&host, "phone");
    revoke(&host, "phone");
    said(&host, &["sim", "unregister", "phone"]);
    let first = host.dir.path().join("first");
    let second = host.dir.path().join("second");
    old_book_at(&first, &[("first-alias", true)]);
    old_book_at(&second, &[("second-alias", true)]);
    let answer = answered(
        &host,
        &[
            "lease",
            "migrate",
            "--from",
            first.to_str().expect("checkout path"),
            "--from",
            second.to_str().expect("checkout path"),
        ],
    );
    let left = answer["optInsNotCarried"].as_array().expect("rows");
    assert_eq!(left.len(), 2, "{answer}");
    for (alias, checkout) in [("first-alias", first), ("second-alias", second)] {
        let book = checkout
            .join(".smix/sims.json")
            .canonicalize()
            .expect("book");
        assert!(
            left.contains(&json!({
                "alias": alias,
                "id": PHONE,
                "book": book.display().to_string(),
                "command": format!("smix sim allow-destructive --device {alias}"),
            })),
            "{answer}"
        );
        refused(&host, alias);
    }
    assert_eq!(
        listed(&host),
        [
            ("first-alias".to_owned(), json!(false)),
            ("second-alias".to_owned(), json!(false)),
        ]
    );
}

#[test]
fn a_migration_says_which_phone_a_book_refuses_and_this_machine_allows() {
    let host = host("migrate-open", &[("phone", PHONE, "physical-android")]);
    old_book(&host, &[("phone", false), ("old", false)]);
    allow(&host, "phone");
    for args in [
        &["lease", "migrate", "--dry-run"][..],
        &["lease", "migrate"],
    ] {
        let shown = said(&host, args);
        names(
            &shown,
            &["phone allows", "unchanged here", "sims.json", REVOKE],
        );
        if let Some(delete) = shown.find("delete them yourself") {
            assert!(shown.find("unchanged here") < Some(delete), "{shown}");
        }
    }
    let answer = answered(&host, &["lease", "migrate"]);
    let left = &answer["refusalsNotCarried"];
    assert_eq!(left.as_array().expect("rows").len(), 1, "{answer}");
    // the phone has both names now, and a revoke by either is a revoke
    assert_eq!(left[0]["id"], PHONE);
    assert_eq!(left[0]["command"], REVOKE.replace("phone", "old"));
    let away = tempfile::tempdir().expect("a temp dir");
    let mut outside = host.command(&["sim", "list", "--registered", "--json"]);
    let out = outside
        .current_dir(away.path())
        .output()
        .expect("smix runs");
    let rows = object(&out, "sim list")["devices"].clone();
    let rows = rows.as_array().expect("rows");
    let allowed: Vec<_> = rows.iter().map(|r| &r["destructiveOptIn"]).collect();
    assert_eq!(allowed, [&json!(true), &json!(true)], "{rows:?}");
}

/// A phone's second name, and the same name again, say what was recorded.
#[test]
fn a_registration_says_what_it_recorded() {
    let phone = ("phone", PHONE, "physical-android");
    let host = host("register-said", &[phone]);
    let register = |alias: &str| {
        let args = ["sim", "register", alias, "--device", PHONE];
        let args = [&args[..], &["--kind", "physical-android"]].concat();
        let shown = said(&host, &args);
        (
            shown,
            answered(&host, &args)["after"]["destructiveAllowed"].clone(),
        )
    };
    let (shown, allowed) = register("phone");
    names(
        &shown,
        &["refused on it until", "allow-destructive --device phone"],
    );
    assert_eq!(allowed, false);
    allow(&host, "phone");
    for alias in ["phone", "second"] {
        let (shown, allowed) = register(alias);
        names(
            &shown,
            &[
                "are allowed on it",
                &format!("revoke-destructive --device {alias}"),
            ],
        );
        assert_eq!(allowed, true, "{alias}");
        assert!(reaches(&host, alias));
    }
    revoke(&host, "second");
    let (shown, allowed) = register("third");
    names(&shown, &["refused on it until"]);
    assert_eq!(allowed, false);
}
