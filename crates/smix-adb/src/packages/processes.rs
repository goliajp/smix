//! Which processes the device runs under a package's other names, and
//! which user a process runs for, and which user is in front.

use crate::AdbError;

impl crate::AdbClient {
    /// The names of the device's processes that start with `prefix`, as
    /// `ps -A -o NAME` lists them. `<app>:` finds the processes an app runs
    /// under another name of its package, which `pidof <app>` does not list.
    ///
    /// # Errors
    ///
    /// adb or ps failed, or ps answered without its `NAME` header.
    pub async fn processes_named(
        &self,
        serial: &str,
        prefix: &str,
    ) -> Result<Vec<String>, AdbError> {
        let out = self.shell(serial, &["ps", "-A", "-o", "NAME"]).await?;
        names_starting(&out, prefix).ok_or_else(|| AdbError::Malformed {
            subcommand: "shell ps -A -o NAME".into(),
            detail: format!("{serial}: no NAME header in {out:?}"),
        })
    }

    /// The Android user the process `pid` runs for, from its user name
    /// (`u10_a187` is user 10); `None` when ps names no such process or a
    /// user that is not an app's.
    ///
    /// # Errors
    ///
    /// adb or ps failed.
    pub async fn user_of(&self, serial: &str, pid: u32) -> Result<Option<u32>, AdbError> {
        let out = self
            .shell(serial, &["ps", "-o", "USER=", "-p", &pid.to_string()])
            .await?;
        Ok(android_user(&out))
    }

    /// The user in front, as `am get-current-user` prints it; `None` when
    /// it printed something that is not a user number.
    ///
    /// # Errors
    ///
    /// adb or am failed.
    pub async fn current_user(&self, serial: &str) -> Result<Option<u32>, AdbError> {
        let out = self.shell(serial, &["am", "get-current-user"]).await?;
        Ok(user_number(&out))
    }
}

/// One line holding only a user number.
fn user_number(said: &str) -> Option<u32> {
    let said = said.trim();
    if said.is_empty() || !said.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    said.parse().ok()
}

/// The names in `ps -o NAME` output that start with `prefix`; `None` when
/// the output does not open with ps's header, so an error ps printed is
/// not read as a list with nothing in it.
fn names_starting(listing: &str, prefix: &str) -> Option<Vec<String>> {
    let mut lines = listing.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next() != Some("NAME") {
        return None;
    }
    Some(
        lines
            .filter(|name| name.starts_with(prefix))
            .map(str::to_string)
            .collect(),
    )
}

/// `u<N>_a<M>` and `u<N>_i<M>` name an app's uid under user N.
fn android_user(said: &str) -> Option<u32> {
    let mut names = said.split_whitespace();
    let name = names.next()?;
    if names.next().is_some() {
        return None;
    }
    let (user, _) = name.strip_prefix('u')?.split_once('_')?;
    if user.is_empty() || !user.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    user.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_under_another_name_of_the_package_are_listed() {
        let ps = "NAME\ninit\ndev.smix.fixture\ndev.smix.fixture:push\ndev.smix.fixtures\n";
        assert_eq!(
            names_starting(ps, "dev.smix.fixture:"),
            Some(vec!["dev.smix.fixture:push".to_string()])
        );
        assert_eq!(
            names_starting("NAME\ninit\n", "dev.smix.fixture:"),
            Some(vec![])
        );
        assert_eq!(
            names_starting("ps: bad -o NAME\n", "dev.smix.fixture:"),
            None,
            "an error ps printed is not an empty list"
        );
    }

    #[test]
    fn the_current_user_is_read_only_from_a_number() {
        assert_eq!(user_number("0\n"), Some(0));
        assert_eq!(user_number("10"), Some(10));
        for not in ["", "u0", "0 10", "Error: no service", "-1"] {
            assert_eq!(user_number(not), None, "{not:?}");
        }
    }

    #[test]
    fn a_process_user_is_read_only_from_an_app_uid() {
        assert_eq!(android_user("u0_a187\n"), Some(0));
        assert_eq!(android_user("u10_a187"), Some(10));
        assert_eq!(android_user("u0_i3"), Some(0));
        for not in ["", "root", "system", "u_a1", "ux_a1", "u0_a1 u10_a2"] {
            assert_eq!(android_user(not), None, "{not:?}");
        }
    }
}
