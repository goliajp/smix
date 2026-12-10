//! "Did you mean …?" for a selector that matched nothing.

use smix_error::similarity;
use smix_screen::ElementSummary;

/// How what was asked for is matched, as far as a hint depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// A literal the text matcher compares: `text:`, a role's name.
    Text,
    /// A `label:`, compared with an element's label as written.
    Label,
    /// A regular expression's source, an id, text looked for by OCR:
    /// compared for nearness only.
    Otherwise,
}

/// What a selector that matched nothing asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The words: a text, a label, an id, a regular expression's source.
    pub said: String,
    /// How they are matched.
    pub written: Written,
}

const SUGGESTION_THRESHOLD: f64 = 0.5;
const SUGGESTION_TOP_N: usize = 3;

/// Generate "Did you mean ...?" suggestions from the current visible
/// element list. Contract: threshold > 0.5, top 3, score desc →
/// field (name > id > text) → DFS index asc.
///
/// `target = None` → empty vec.
#[must_use]
pub fn build_suggestions(target: Option<&str>, visible: &[ElementSummary]) -> Vec<String> {
    let asked = target.map(|said| Asked {
        said: said.to_string(),
        written: Written::Otherwise,
    });
    suggestions_for(asked.as_ref(), visible)
}

/// [`build_suggestions`] for a selector whose way of matching is known:
/// a literal that has a backslash and an `n` where an element has a line
/// break is told so first.
#[must_use]
pub fn suggestions_for(asked: Option<&Asked>, visible: &[ElementSummary]) -> Vec<String> {
    let Some(asked) = asked else {
        return Vec::new();
    };
    let target = asked.said.as_str();
    let lower_target = target.to_lowercase();
    let mut out = written_as_two_characters(asked, visible);
    out.extend(led_by(target, visible));
    let mut candidates: Vec<(f64, &'static str, String, usize)> = Vec::new();
    for (i, el) in visible.iter().enumerate() {
        let mut best: Option<(f64, &'static str, String)> = None;
        if let Some(name) = &el.name
            && !name.is_empty()
        {
            let s = similarity(&name.to_lowercase(), &lower_target);
            if s > SUGGESTION_THRESHOLD {
                best = Some((s, "name", name.clone()));
            }
        }
        if let Some(id) = &el.id
            && !id.is_empty()
        {
            let s = similarity(&id.to_lowercase(), &lower_target);
            if s > SUGGESTION_THRESHOLD && best.as_ref().map(|(bs, _, _)| s > *bs).unwrap_or(true) {
                best = Some((s, "id", id.clone()));
            }
        }
        if let Some(text) = &el.text
            && !text.is_empty()
        {
            let s = similarity(&text.to_lowercase(), &lower_target);
            if s > SUGGESTION_THRESHOLD && best.as_ref().map(|(bs, _, _)| s > *bs).unwrap_or(true) {
                best = Some((s, "text", text.clone()));
            }
        }
        if let Some((score, field, value)) = best {
            candidates.push((score, field, value, i));
        }
    }
    // Sort: score desc → field name>text → index asc.
    let field_rank = |f: &str| match f {
        "name" => 0,
        "id" => 1,
        _ => 2, // text
    };
    candidates.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| field_rank(a.1).cmp(&field_rank(b.1)))
            .then_with(|| a.3.cmp(&b.3))
    });
    let near: Vec<String> = candidates
        .into_iter()
        .filter(|(_, _, value, _)| !out.iter().any(|o| o.contains(&format!("{value:?}"))))
        .take(SUGGESTION_TOP_N)
        .map(|(score, field, value, _)| {
            format!("Did you mean {value:?}? (similarity {score:.2}, field {field})")
        })
        .collect();
    out.extend(near);
    out
}

/// Elements whose name or text is what was asked for and then more after
/// a comma: a row that reads its title and its value as one accessibility
/// element ("Time Zone, JST"), where the title alone matches nothing
/// exactly. Offered first, with the way to match the title alone.
fn led_by(target: &str, visible: &[ElementSummary]) -> Vec<String> {
    let lower = target.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for said in visible
        .iter()
        .flat_map(|e| [e.name.as_deref(), e.text.as_deref()])
        .flatten()
    {
        let rest = said.to_lowercase();
        let Some(after) = rest.strip_prefix(&lower) else {
            continue;
        };
        if !after.trim_start().starts_with(',') {
            continue;
        }
        let line = format!(
            "Did you mean {said:?}? It starts with what you asked for: the element reads its \
             title and its value as one. Match the whole of it, or the title alone with \
             `text: {{ regex: \"^{}\\\\b\" }}`",
            regex_quote(target)
        );
        if !out.contains(&line) {
            out.push(line);
        }
        if out.len() == SUGGESTION_TOP_N {
            break;
        }
    }
    out
}

/// An element that would be matched once each backslash-and-`n` in what
/// was asked for is taken as a line break. Printed as a near miss, its
/// text shows the break as `\n` too and looks the same as what was asked
/// for. Only a literal is told so: in a regular expression `\n` is a
/// break already. Each kind is held the way its selector is matched: a
/// text against the name, the text and the id by the text matcher's own
/// comparison, a label against the name as written.
fn written_as_two_characters(asked: &Asked, visible: &[ElementSummary]) -> Vec<String> {
    if !asked.said.contains("\\n") {
        return Vec::new();
    }
    let broken = asked.said.replace("\\r\\n", "\r\n").replace("\\n", "\n");
    let on_screen = match asked.written {
        Written::Otherwise => None,
        Written::Label => visible
            .iter()
            .filter_map(|e| e.name.as_deref())
            .find(|said| *said == broken),
        Written::Text => {
            let Ok(pattern) = smix_selector::Pattern::text(broken).compile() else {
                return Vec::new();
            };
            visible
                .iter()
                .flat_map(|e| [e.name.as_deref(), e.text.as_deref(), e.id.as_deref()])
                .flatten()
                .find(|said| smix_selector::text_is(said, &pattern))
        }
    };
    on_screen
        .map(|said| {
            format!(
                "{said:?} is on screen with a line break where what you asked for has a \
                 backslash and an `n`. Write the break itself: in a flow, `\\n` between \
                 double quotes or a `|-` block; on the command line, `$'…\\n…'`"
            )
        })
        .into_iter()
        .collect()
}

/// `s` with the characters a regular expression gives meaning to escaped.
fn regex_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(said: &str, written: Written) -> Asked {
        Asked {
            said: said.into(),
            written,
        }
    }

    fn text(said: &str) -> Asked {
        asked(said, Written::Text)
    }

    fn named(name: &str) -> ElementSummary {
        ElementSummary {
            role: None,
            name: Some(name.into()),
            id: None,
            text: None,
            bounds: smix_screen::Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            enabled: true,
        }
    }

    #[test]
    fn a_row_that_reads_title_and_value_as_one_is_offered_first() {
        let visible = [named("Language, English"), named("Time Zone, JST")];
        let s = build_suggestions(Some("Time Zone"), &visible);
        assert!(s[0].contains("\"Time Zone, JST\""), "{s:?}");
        assert!(s[0].contains(r#"regex: "^Time Zone\\b""#), "{s:?}");
        assert_eq!(
            s.iter().filter(|l| l.contains("Time Zone, JST")).count(),
            1,
            "offered once, not again as a near name: {s:?}"
        );
    }

    #[test]
    fn a_name_that_merely_starts_the_same_is_not_a_title_and_value() {
        let s = build_suggestions(Some("Time"), &[named("Timeline")]);
        assert!(
            s.iter()
                .all(|l| !l.contains("starts with what you asked for")),
            "{s:?}"
        );
    }

    #[test]
    fn a_line_break_asked_for_as_two_characters_is_named() {
        let visible = [named("Clockwise: In (+1)\nTrigger point: Feet")];
        let asked = "Clockwise: In (+1)\\nTrigger point: Feet";
        assert_eq!(asked.matches('\n').count(), 0);
        let s = suggestions_for(Some(&text(asked)), &visible);
        assert!(
            s.first().is_some_and(|l| l.contains("a line break where")),
            "{s:?}"
        );
        assert_eq!(s.len(), 1, "named once, not again as a near name: {s:?}");
    }

    #[test]
    fn a_line_break_asked_for_as_itself_is_not_called_two_characters() {
        let visible = [named("Clockwise: In (+1)\nTrigger point: Feet")];
        for asked in [
            "Clockwise: In (+1)\nTrigger point: Meters",
            "Clockwise: In (+1)\\nTrigger point: Meters",
        ] {
            let s = suggestions_for(Some(&text(asked)), &visible);
            assert_eq!(s.len(), 1, "{s:?}");
            assert!(s[0].starts_with("Did you mean"), "{s:?}");
        }
    }

    /// The break is offered where writing it would make the selector
    /// match, by the comparison that selector is matched with.
    #[test]
    fn the_line_break_is_named_where_writing_it_would_match() {
        let in_text = ElementSummary {
            text: Some("Total\r\n12".into()),
            ..named("a row")
        };
        let cases = [
            // the carriage return and line feed a Windows-made string has
            (text("Total\\r\\n12"), in_text.clone(), true),
            // typeset quotes are the same as typed ones to the text matcher
            (text("Don't\\nallow"), named("Don\u{2019}t\nallow"), true),
            (text("TOTAL\\n12"), named("Total\n12"), true),
            // a label is compared as written
            (
                asked("Total\\n12", Written::Label),
                named("Total\n12"),
                true,
            ),
            (
                asked("TOTAL\\n12", Written::Label),
                named("Total\n12"),
                false,
            ),
            (
                asked("Don't\\nallow", Written::Label),
                named("Don\u{2019}t\nallow"),
                false,
            ),
            // in a regular expression `\n` is a line break already
            (
                asked("Total\\n12", Written::Otherwise),
                named("Total\n12"),
                false,
            ),
        ];
        let mut walked = 0;
        for (asked, on_screen, named_as_break) in cases {
            let s = suggestions_for(Some(&asked), &[on_screen]);
            assert_eq!(
                s.iter()
                    .filter(|l| l.contains("a line break where"))
                    .count(),
                usize::from(named_as_break),
                "{asked:?}: {s:?}"
            );
            walked += 1;
        }
        assert_eq!(walked, 7);
    }

    #[test]
    fn the_title_is_quoted_for_the_regex() {
        assert_eq!(regex_quote("Plan (Pro)"), r"Plan \(Pro\)");
    }
}
