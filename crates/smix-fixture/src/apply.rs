/// Strip line + block comments from TS source.
pub(super) fn strip_ts_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut in_string: Option<u8> = None;
    while i < bytes.len() {
        let c = bytes[i];
        // Track string state — comments inside strings are content.
        if let Some(q) = in_string {
            out.push(c as char);
            if c == q && (i == 0 || bytes[i - 1] != b'\\') {
                in_string = None;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            in_string = Some(c);
            out.push(c as char);
            i += 1;
            continue;
        }
        // Line comment.
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment.
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        out.push(c as char);
        i += 1;
    }
    out
}

/// Extract the substring from `s[0..]` that balances the opening `{`.
/// Returns None if braces don't balance.
pub(super) fn extract_balanced_braces(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_string: Option<u8> = None;
    let mut end = 0;
    for (i, &c) in bytes.iter().enumerate() {
        if let Some(q) = in_string {
            if c == q && (i == 0 || bytes[i - 1] != b'\\') {
                in_string = None;
            }
            continue;
        }
        if c == b'"' || c == b'\'' || c == b'`' {
            in_string = Some(c);
            continue;
        }
        if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth -= 1;
            if depth == 0 {
                end = i + 1;
                break;
            }
        }
    }
    if end == 0 {
        None
    } else {
        Some(s[..end].to_string())
    }
}

/// Normalize a TS object literal to JSON.
///
/// Transforms applied:
/// - Single-quoted strings → double-quoted
/// - Unquoted object keys → double-quoted
/// - Regex literals `/pattern/flags` → `"pattern"` (keeps the source
///   pattern; flags dropped since Rust regex has different flag
///   syntax anyway)
/// - Trailing commas removed
pub(super) fn normalize_ts_object_to_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    // Track "expecting a key" state — true after `{` or `,` (ignoring
    // whitespace / newlines).
    let mut expect_key = false;
    while i < bytes.len() {
        let c = bytes[i];
        // Skip whitespace but track for state.
        if c.is_ascii_whitespace() {
            out.push(c as char);
            i += 1;
            continue;
        }
        if c == b'{' || c == b',' {
            out.push(c as char);
            expect_key = c == b'{';
            i += 1;
            // After `,`, next non-ws token could be a key or `}`.
            // Peek: if `}`, we have a trailing comma — strip it.
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if c == b',' && j < bytes.len() && bytes[j] == b'}' {
                // Trailing comma — remove the just-written `,`.
                out.pop();
                i = j;
                continue;
            }
            if c == b',' {
                expect_key = true;
            }
            continue;
        }
        // Single-quoted string → double-quoted.
        if c == b'\'' {
            out.push('"');
            i += 1;
            while i < bytes.len() && bytes[i] != b'\'' {
                if bytes[i] == b'"' {
                    out.push_str("\\\"");
                } else {
                    out.push(bytes[i] as char);
                }
                i += 1;
            }
            out.push('"');
            i += 1; // closing quote
            expect_key = false;
            continue;
        }
        // Regex literal /pattern/flags. Only recognize when in value
        // position (not expecting a key).
        if c == b'/'
            && !expect_key
            && i + 1 < bytes.len()
            && bytes[i + 1] != b'/'
            && bytes[i + 1] != b'*'
        {
            i += 1;
            let mut pat = String::new();
            while i < bytes.len() && bytes[i] != b'/' {
                // Regex source escapes: `\[`, `\d`, etc. In the JSON
                // output these must be double-escaped so the result
                // is a valid JSON string that, when parsed, yields
                // the regex source verbatim.
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    // Preserve the backslash for regex semantics but
                    // escape it for JSON.
                    pat.push('\\');
                    pat.push('\\');
                    pat.push(bytes[i + 1] as char);
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    pat.push_str("\\\"");
                    i += 1;
                    continue;
                }
                pat.push(bytes[i] as char);
                i += 1;
            }
            i += 1; // closing /
            // Skip flags (g / i / m / s etc.)
            while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push('"');
            out.push_str(&pat);
            out.push('"');
            expect_key = false;
            continue;
        }
        // Unquoted key. Alphanumeric / underscore / dash / dot until `:`.
        if expect_key && (c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.') {
            let mut key = String::new();
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'_'
                    || bytes[i] == b'-'
                    || bytes[i] == b'.')
            {
                key.push(bytes[i] as char);
                i += 1;
            }
            out.push('"');
            out.push_str(&key);
            out.push('"');
            expect_key = false;
            continue;
        }
        // Double-quoted string — pass through.
        if c == b'"' {
            out.push('"');
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    out.push(bytes[i] as char);
                    out.push(bytes[i + 1] as char);
                    i += 2;
                    continue;
                }
                out.push(bytes[i] as char);
                i += 1;
            }
            out.push('"');
            i += 1;
            expect_key = false;
            continue;
        }
        if c == b':' {
            out.push(':');
            i += 1;
            expect_key = false;
            continue;
        }
        // Colon or other punct — pass through.
        out.push(c as char);
        i += 1;
    }
    out
}
