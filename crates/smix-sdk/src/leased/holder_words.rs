//! How a refusal describes the process holding the device.

use smix_lease::holder::Caller;

pub(super) fn idle_clause(idle_secs: Option<u64>) -> String {
    idle_secs.map_or_else(String::new, |s| {
        format!(", ledger last written {} ago", smix_lease::beat::spoken(s))
    })
}

/// The one holder that can be idle for hours while alive is an MCP
/// server whose conversation moved on; say how that ends, and to a person
/// that they may end it.
pub(super) fn mcp_clause(caller: Caller, holder_cmd: &str) -> &'static str {
    if !holder_cmd.contains("smix-mcp") {
        return "";
    }
    match caller {
        Caller::Person => {
            "\nAn smix-mcp session gives the device back after SMIX_MCP_IDLE_RELEASE (30m unless \
             set) with no command; one that has not is an older server or set to keep it. Its \
             conversation can call smix_release, or end that process."
        }
        Caller::Session => {
            "\nAn smix-mcp session gives the device back after SMIX_MCP_IDLE_RELEASE (30m unless \
             set) with no command; one that has not is an older server or set to keep it. Its \
             conversation can call smix_release."
        }
    }
}

/// What is left to do, before the command that shows what the holder has.
pub(super) fn wait_clause(caller: Caller) -> &'static str {
    match caller {
        Caller::Person => "Wait for it to finish",
        Caller::Session => "Wait for it, ask whoever runs it, use another device",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_person_is_told_to_end_another_session_s_server() {
        let cmd = "/usr/local/bin/smix-mcp";
        assert!(mcp_clause(Caller::Person, cmd).ends_with(", or end that process."));
        let said = mcp_clause(Caller::Session, cmd);
        assert!(said.ends_with("can call smix_release."), "{said}");
        assert_eq!(mcp_clause(Caller::Session, "smix run"), "");
        assert!(wait_clause(Caller::Session).contains("ask whoever runs it"));
        assert_eq!(wait_clause(Caller::Person), "Wait for it to finish");
    }
}
