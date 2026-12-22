#!/usr/bin/env bash
# The short MCP session on an iOS simulator: bound, looked at, acted on, read
# back, let go. The same script as the whole session, with less asked of it.
set -euo pipefail

SMIX_MCP_SESSION_IOS=short exec bash "$(dirname "$0")/v2.13-c4-mcp-session-e2e.sh"
