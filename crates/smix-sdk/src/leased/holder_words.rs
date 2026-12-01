//! How a refusal describes the process holding the device.

pub(super) fn idle_clause(idle_secs: Option<u64>) -> String {
    idle_secs.map_or_else(String::new, |s| {
        format!(", ledger last written {} ago", smix_lease::beat::spoken(s))
    })
}

/// The one holder that can be idle for hours while alive is an MCP
/// server whose conversation moved on; say how that ends.
pub(super) fn mcp_clause(holder_cmd: &str) -> &'static str {
    if holder_cmd.contains("smix-mcp") {
        "\nAn smix-mcp session gives the device back after SMIX_MCP_IDLE_RELEASE (30m unless \
         set) with no command; one that has not is an older server or set to keep it. Its \
         conversation can call smix_release, or end that process."
    } else {
        ""
    }
}
