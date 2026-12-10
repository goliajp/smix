//! A language tag as the `language` and `region` settings it stands for.
//!
//! `smix sim settings language=…` and the sentence a flow's
//! `setEnvironment` gives about that command read a tag here, so the one
//! never offers what the other refuses.

/// What a `language` value has to be, for the sentence that refuses one.
pub const EXPECTS: &str = "a language tag such as en, ja-JP, zh-Hans";

/// A tag's language and script, its region left off: `ja-JP` is `ja`,
/// `zh-Hans-CN` is `zh-Hans`. Case is the tag's own however it was typed:
/// `ZH-hans` is `zh-Hans`. `None` when it does not start with a language
/// of two or three letters.
#[must_use]
pub fn language(tag: &str) -> Option<String> {
    let parts: Vec<&str> = tag.split(['-', '_']).collect();
    let first = parts
        .first()
        .filter(|p| (2..=3).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphabetic()))?;
    let script = parts
        .get(1)
        .filter(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()));
    Some(match script {
        Some(s) => format!(
            "{}-{}{}",
            first.to_ascii_lowercase(),
            s[..1].to_ascii_uppercase(),
            s[1..].to_ascii_lowercase()
        ),
        None => first.to_ascii_lowercase(),
    })
}

/// A tag's region, when it carries one: `ja-JP` → `JP`.
#[must_use]
pub fn region(tag: &str) -> Option<String> {
    tag.split(['-', '_'])
        .skip(1)
        .find(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_splits_into_language_with_script_and_region() {
        assert_eq!(language("ja-JP").as_deref(), Some("ja"));
        assert_eq!(language("zh-Hans-CN").as_deref(), Some("zh-Hans"));
        assert_eq!(language("en_US").as_deref(), Some("en"));
        assert_eq!(language("JA-jp").as_deref(), Some("ja"));
        assert_eq!(region("ja-JP").as_deref(), Some("JP"));
        assert_eq!(region("zh-Hans-CN").as_deref(), Some("CN"));
        assert_eq!(region("JA-jp").as_deref(), Some("JP"));
        assert_eq!(region("en"), None);
        assert_eq!(region("ja-12"), None);
    }

    /// Case is the tag's own: a language in lower case, a script with a
    /// capital first, whatever was typed. Four characters that are not
    /// letters are no script.
    #[test]
    fn a_script_is_written_with_a_capital_first_however_it_was_typed() {
        let mut walked = 0;
        for tag in ["zh-hans", "ZH-HANS-cn", "zh_hANS_CN", "zh-Hans"] {
            assert_eq!(language(tag).as_deref(), Some("zh-Hans"), "{tag:?}");
            walked += 1;
        }
        assert_eq!(walked, 4);
        assert_eq!(region("ZH-HANS-cn").as_deref(), Some("CN"));
        assert_eq!(language("ja-1234").as_deref(), Some("ja"));
    }

    #[test]
    fn a_tag_with_no_language_of_two_or_three_letters_is_none() {
        let mut walked = 0;
        for tag in ["x", "japanese-JP", "j4-JP", "", "-JP"] {
            assert_eq!(language(tag), None, "{tag:?}");
            walked += 1;
        }
        assert_eq!(walked, 5);
    }
}
