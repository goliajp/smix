use super::{BeforeKeys, Refused, Reread, promoted};

const WANT: &str = "abcdef";

fn keyed(chars: Option<usize>) -> BeforeKeys {
    BeforeKeys {
        chars,
        focused: None,
    }
}

fn plain(value: &str) -> Reread {
    Reread {
        value: Some(value.into()),
        secure: false,
        placeholder: None,
    }
}

fn secure(value: &str) -> Reread {
    Reread {
        secure: true,
        ..plain(value)
    }
}

fn with_placeholder(value: &str, placeholder: &str) -> Reread {
    Reread {
        placeholder: Some(placeholder.into()),
        ..plain(value)
    }
}

#[test]
fn only_equal_text_of_a_plain_field_that_was_empty_is_promoted() {
    use Refused::{Placeholder, Plain, Secure};
    let held = || Ok(WANT.to_string());
    let rows = [
        (Some(0), Some(plain(WANT)), plain(WANT), held()),
        (
            Some(0),
            Some(with_placeholder(WANT, "Email")),
            with_placeholder(WANT, "Email"),
            held(),
        ),
        (Some(0), Some(plain("uvwxyz")), plain("uvwxyz"), Err(Plain)),
        (
            Some(0),
            Some(secure("••••••")),
            secure("••••••"),
            Err(Secure),
        ),
        (Some(0), Some(secure(WANT)), secure(WANT), Err(Secure)),
        (Some(0), Some(secure(WANT)), plain(WANT), Err(Secure)),
        (Some(0), Some(plain(WANT)), secure(WANT), Err(Secure)),
        (
            Some(0),
            Some(with_placeholder(WANT, WANT)),
            with_placeholder(WANT, WANT),
            Err(Placeholder),
        ),
        (
            Some(0),
            Some(with_placeholder(WANT, WANT)),
            plain(WANT),
            Err(Placeholder),
        ),
        (
            Some(0),
            Some(plain(WANT)),
            with_placeholder(WANT, WANT),
            Err(Placeholder),
        ),
        (Some(2), Some(plain(WANT)), plain(WANT), Err(Plain)),
        (None, Some(plain(WANT)), plain(WANT), Err(Plain)),
        (Some(0), Some(plain("abc")), plain(WANT), Err(Plain)),
        (Some(0), None, plain(WANT), Err(Plain)),
    ];
    for (i, (chars, first, second, want)) in rows.into_iter().enumerate() {
        let got = promoted(&keyed(chars), first.as_ref(), &second, WANT);
        assert_eq!(got, want, "row {i}");
    }
    // a secure field that was still empty at the first reread and holds bullets at the second
    let filling = |value| Reread {
        secure: true,
        ..with_placeholder(value, "PIN")
    };
    let got = promoted(
        &keyed(Some(0)),
        Some(&filling("PIN")),
        &filling("•••"),
        "xyz",
    );
    assert_eq!(got, Err(Secure), "a secure field filled between the two");
    let empty = || Reread {
        secure: true,
        ..with_placeholder("PIN", "PIN")
    };
    let got = promoted(&keyed(Some(0)), Some(&empty()), &empty(), "xyz");
    assert_eq!(got, Err(Placeholder), "an empty secure field");
}
