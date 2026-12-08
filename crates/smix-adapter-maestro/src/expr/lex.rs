use super::*;

// --------------------------------------------------------------------
// Tokenizer
// --------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Token {
    Ident(String),
    StringLit(String),
    NumberLit(f64),
    True,
    False,
    Null,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Dot,
    Comma,
}

pub(super) fn tokenize(src: &str) -> Result<Vec<Token>, ExprError> {
    let mut out = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // unsupported single-char arithmetic / ternary tokens.
        if matches!(b, b'+' | b'-' | b'*' | b'/' | b'%' | b'?' | b':') {
            // unary minus on numbers is not currently allowed.
            return Err(ExprError::UnsupportedPattern {
                snippet: (b as char).to_string(),
                hint: UNSUPPORTED_HINT.to_string(),
            });
        }
        match b {
            b'(' => {
                out.push(Token::LParen);
                i += 1;
            }
            b')' => {
                out.push(Token::RParen);
                i += 1;
            }
            b'[' => {
                out.push(Token::LBracket);
                i += 1;
            }
            b']' => {
                out.push(Token::RBracket);
                i += 1;
            }
            b'.' => {
                out.push(Token::Dot);
                i += 1;
            }
            b',' => {
                out.push(Token::Comma);
                i += 1;
            }
            b'!' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Token::NotEq);
                    i += 2;
                } else {
                    out.push(Token::Bang);
                    i += 1;
                }
            }
            b'<' | b'>' => {
                let two = i + 1 < bytes.len() && bytes[i + 1] == b'=';
                out.push(match (bytes[i], two) {
                    (b'<', false) => Token::Lt,
                    (b'<', true) => Token::Le,
                    (b'>', false) => Token::Gt,
                    (_, _) => Token::Ge,
                });
                i += if two { 2 } else { 1 };
            }
            b'=' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Token::EqEq);
                    i += 2;
                } else {
                    return Err(ExprError::UnsupportedPattern {
                        snippet: "=".to_string(),
                        hint: "single `=` (assignment) not supported; use `==` for comparison"
                            .to_string(),
                    });
                }
            }
            b'&' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'&' {
                    out.push(Token::AndAnd);
                    i += 2;
                } else {
                    return Err(ExprError::UnsupportedPattern {
                        snippet: "&".to_string(),
                        hint: "single `&` (bitwise) not supported; use `&&` for logical AND"
                            .to_string(),
                    });
                }
            }
            b'|' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'|' {
                    out.push(Token::OrOr);
                    i += 2;
                } else {
                    return Err(ExprError::UnsupportedPattern {
                        snippet: "|".to_string(),
                        hint: "single `|` (bitwise) not supported; use `||` for logical OR"
                            .to_string(),
                    });
                }
            }
            b'"' | b'\'' => {
                // string literal — supports backslash escape (\\ \" \n \t).
                let quote = b;
                i += 1;
                let mut s = String::new();
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        let esc = bytes[i + 1];
                        match esc {
                            b'\\' => s.push('\\'),
                            b'"' => s.push('"'),
                            b'\'' => s.push('\''),
                            b'n' => s.push('\n'),
                            b't' => s.push('\t'),
                            b'r' => s.push('\r'),
                            _ => s.push(esc as char),
                        }
                        i += 2;
                    } else {
                        s.push(bytes[i] as char);
                        i += 1;
                    }
                }
                if i >= bytes.len() {
                    return Err(ExprError::UnexpectedToken {
                        snippet: "unterminated string literal".to_string(),
                    });
                }
                i += 1; // skip closing quote
                out.push(Token::StringLit(s));
            }
            d if d.is_ascii_digit() => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let slice = std::str::from_utf8(&bytes[start..i]).map_err(|_| {
                    ExprError::UnexpectedToken {
                        snippet: "invalid number".to_string(),
                    }
                })?;
                let n: f64 = slice.parse().map_err(|_| ExprError::UnexpectedToken {
                    snippet: slice.to_string(),
                })?;
                out.push(Token::NumberLit(n));
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                // Both ends are UTF-8 boundaries because the identifier is ASCII.
                let ident = &src[start..i];
                let tok = match ident {
                    "true" => Token::True,
                    "false" => Token::False,
                    "null" => Token::Null,
                    _ => Token::Ident(ident.to_owned()),
                };
                out.push(tok);
            }
            _ => {
                return Err(ExprError::UnexpectedToken {
                    snippet: (b as char).to_string(),
                });
            }
        }
    }
    Ok(out)
}
