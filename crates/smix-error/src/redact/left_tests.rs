use super::*;
use crate::{mask_declared_secret, mask_secret};

const SECRET: &str = "hunter2-marker";

fn left(text: &str, secrets: &[&str]) -> String {
    mask_what_is_left(text, secrets)
}

#[test]
fn a_secret_written_with_its_characters_escaped_is_masked() {
    let secret = r#"pa"ss-word1"#;
    let said = r#"aimed at label="pa\"ss-word1" here"#;
    // the mask before this one finds neither the secret nor a piece of it
    assert_eq!(mask_declared_secret(said, secret), said);
    assert_eq!(left(said, &[secret]), r#"aimed at label="***" here"#);
    assert_eq!(left(r#"PA\"SS-Word1"#, &[secret]), "***");
    // and as it is, where no character of it is escaped
    assert_eq!(left(r#"<PA"SS-Word1>"#, &[secret]), "<***>");
    assert_eq!(left("held a\\nbcd.", &["a\nbcd"]), "held ***.");
    assert_eq!(left(r"held ab\\cd.", &[r"ab\cd"]), "held ***.");
    // another way to write it is no match
    assert_eq!(left(r"x\u0001word", &["x\u{1}word"]), r"x\u0001word");
    assert_eq!(left(r"x\u{1}word", &["x\u{1}word"]), "***");
}

#[test]
fn the_beginning_of_a_secret_at_a_cut_is_masked() {
    assert_eq!(
        left("bad gateway ==hunter2-ma…", &[SECRET]),
        "bad gateway ==***…"
    );
    assert_eq!(left("==HUNTER2-Ma… then", &[SECRET]), "==***… then");
    assert_eq!(left("=hun…", &[SECRET]), "=***…");
    // the longest beginning, not the first one that fits
    assert_eq!(left("=abcabc…", &["abcabcx"]), "=***…");
    assert_eq!(left("=hunter2-marker…", &[SECRET]), "=***…");
    for stays in [
        "=hu…",
        "=hunter2-ma",
        "=hunter2-ma …",
        "=hunter2-ma...",
        "=unter2-ma…",
        "…hunter2-ma",
    ] {
        assert_eq!(left(stays, &[SECRET]), stays);
    }
}

#[test]
fn matches_that_overlap_are_one_mask_and_matches_that_touch_are_one_each() {
    for secrets in [["abcdef", "defghi"], ["defghi", "abcdef"]] {
        assert_eq!(left("<abcdefghi>", &secrets), "<***>");
        assert_eq!(left("<abcdefdefghi>", &secrets), "<******>");
        assert_eq!(left("<abcdef-defghi>", &secrets), "<***-***>");
    }
    // one inside another
    assert_eq!(
        left("<hunter2-marker>", &["hunter2-marker", "ter2"]),
        "<***>"
    );
    // a beginning at a cut inside what another secret holds
    assert_eq!(left("<xxhunter…>", &["xxhu", SECRET]), "<***…>");
    // one secret that overlaps itself, and one that repeats
    assert_eq!(left("<abcabcabca>", &["abca"]), "<***>");
    assert_eq!(left("<abcdabcd>", &["abcd"]), "<******>");
}

#[test]
fn a_whole_secret_the_other_masks_stepped_over_is_masked() {
    // they go on after the match they found, or refused, and miss one that
    // begins inside it
    assert_eq!(mask_secret("xa-a-a", "a-a"), "xa-a-a");
    assert_eq!(left("xa-a-ab", &["a-ab"]), "xa-***");
    let said = "<1212 x 121212>";
    assert_eq!(mask_secret(said, "1212"), "<*** x ***12>");
    assert_eq!(left(said, &["1212"]), "<*** x ***>");
}

#[test]
fn a_secret_shorter_than_four_characters_is_left_to_the_other_masks() {
    let said = r#"step 2 (tapOn): "ab\"" abc xa-a-a ab…"#;
    for short in ["2", "ab\"", "abc", "a-a"] {
        assert_eq!(left(said, &[short]), said, "{short}");
    }
    assert_eq!(
        left("step 2 (tapOn): 2234", &["2234"]),
        "step 2 (tapOn): ***"
    );
}

#[test]
fn a_character_whose_case_folds_to_several_is_masked_whole() {
    assert_eq!(left("<GROSSE-x>", &["große"]), "<***-x>");
    assert_eq!(left("<große-x>", &["GROSSE"]), "<***-x>");
    // the match begins, or ends, inside the two characters `ß` folds to
    assert_eq!(left("<groß-x>", &["sword", "gros"]), "<***-x>");
    assert_eq!(left("<aßword>", &["sword"]), "<a***>");
    assert_eq!(left("保留 İZÉ9 留", &["i\u{307}zé9"]), "保留 *** 留");
    assert_eq!(left("=GROSS…", &["großen"]), "=***…");
    assert_eq!(left("=groß…", &["GROSSEN"]), "=***…");
}

#[test]
fn a_text_that_holds_no_secret_is_unchanged() {
    for said in [
        "",
        "…",
        "the field \"email\" holds *** …",
        "İ ẞ ΟΣ 保留 \\\" \n\t",
    ] {
        assert_eq!(left(said, &[SECRET, r#"pa"ss-word1"#]), said);
        assert_eq!(left(said, &[]), said);
        assert_eq!(left(said, &[""]), said);
    }
    assert_eq!(left("hunter2-ma… and hunter2-marker", &[""]), {
        "hunter2-ma… and hunter2-marker"
    });
}
