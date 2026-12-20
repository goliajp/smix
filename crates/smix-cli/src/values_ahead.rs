//! Values of variables sent to another machine on ssh's standard input,
//! ahead of the caller's own input. A value written into the line ssh is
//! given stands in the process list of both machines for as long as the
//! command runs; only the names go into that line.
//!
//! Each value is one line of three-digit octal escapes (`\101\102`), so it
//! holds no newline whatever bytes it carries, and the shell over there
//! turns it back with its own `printf`: no tool the other machine may lack.
//! A line `.` ends the values. The shell reads them with its `read`
//! builtin, which takes a pipe's or a socket's bytes one at a time up to
//! its newline (POSIX asks it of `read`; sh, bash, zsh and dash do so), so
//! the command started after it gets the caller's input from its first
//! byte. Input that ends before the `.` line runs nothing: the shell says
//! so on stderr and exits 255, ssh's own code for a lost connection.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;

use crate::federation::shell_quote as quote;

/// The variables to send: each name with its value.
#[derive(Default)]
pub(crate) struct Sent {
    values: Vec<(String, OsString)>,
}

impl Sent {
    /// Each of `values` whose name a POSIX shell can export.
    pub(crate) fn of(values: Vec<(String, OsString)>) -> Result<Self, String> {
        if let Some((bad, _)) = values.iter().find(|(k, _)| !is_name(k)) {
            return Err(format!(
                "`{bad}` cannot be set on the other machine: a variable sent there is named \
                 with letters, digits and `_`, not starting with a digit"
            ));
        }
        Ok(Self { values })
    }

    /// The names, in the order the values are sent.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.values.iter().map(|(k, _)| k.as_str())
    }

    /// What goes on ssh's standard input before the caller's own: nothing
    /// when there is nothing to send.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.values.is_empty() {
            return out;
        }
        for (_, v) in &self.values {
            for b in v.as_bytes() {
                out.extend_from_slice(format!("\\{b:03o}").as_bytes());
            }
            out.push(b'\n');
        }
        out.extend_from_slice(b".\n");
        out
    }

    /// The shell that reads the values over there and exports each under
    /// its name, before anything else in the line runs. `who` begins the
    /// message said when they do not arrive whole.
    pub(crate) fn reader(&self, who: &str) -> String {
        if self.values.is_empty() {
            return String::new();
        }
        let cut = quote(&format!(
            "error: {who}: the values sent ahead of standard input did not arrive whole; \
             the command was not run"
        ));
        let mut s = format!(
            "smix_cut() {{ echo {cut} >&2; exit 255; }}; \
             smix_in() {{ IFS= read -r smix_l || smix_cut; }}; \
             smix_val() {{ smix_in; case $smix_l in *[!\\\\0-7]*) smix_cut;; esac; \
             smix_v=$(printf \"${{smix_l}}x\"); smix_v=${{smix_v%x}}; }}; "
        );
        for k in self.names() {
            s.push_str(&format!("smix_val; export {k}=\"$smix_v\"; "));
        }
        s.push_str("smix_in; [ \"$smix_l\" = . ] || smix_cut; unset smix_l smix_v; ");
        s
    }
}

/// A name a POSIX shell can export.
pub(crate) fn is_name(k: &str) -> bool {
    let mut chars = k.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_one_line_of_octal_and_the_values_end_with_a_dot() {
        let sent = Sent::of(vec![
            ("A".into(), "a\nb".into()),
            ("B".into(), OsString::new()),
        ])
        .expect("both are names");
        assert_eq!(sent.bytes(), b"\\141\\012\\142\n\n.\n");
        let reader = sent.reader("--host");
        assert!(reader.contains("export A=\"$smix_v\""), "{reader}");
        assert!(reader.contains("export B=\"$smix_v\""), "{reader}");
        let none = Sent::default();
        assert!(none.bytes().is_empty());
        assert_eq!(none.reader("--host"), "");
    }

    #[test]
    fn a_name_the_shell_cannot_export_is_refused_by_name() {
        for bad in ["my-key", "1A", "", "A B"] {
            let Err(why) = Sent::of(vec![(bad.into(), "v".into())]) else {
                panic!("{bad:?} was taken as a name");
            };
            assert!(why.contains(&format!("`{bad}`")), "{why}");
        }
        assert!(is_name("_A1"));
        assert!(is_name("QA_PASSWORD"));
    }
}
