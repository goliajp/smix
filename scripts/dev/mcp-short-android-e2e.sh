#!/usr/bin/env bash
# The short MCP session on an Android emulator: bound, looked at, acted on, read
# back, let go. The same script as the whole session, with less asked of it.
set -euo pipefail

SMIX_MCP_SESSION_ANDROID=short exec bash "$(dirname "$0")/mcp-session-android-e2e.sh"
