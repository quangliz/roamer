## 2024-05-24 - Command Injection Bypass via Shell Tokens
**Vulnerability:** The `run_command` tool attempts to classify safe read-only shell commands vs. side-effects, but relies on `shell_words::split` combined with a simplistic character blacklist `["&&", "||", ";", "|", "\`", "$(", ">", "<"]`. This allows background operators `&` and newlines `\n` to bypass the compound command filter.
**Learning:** `shell_words::split` does not inherently block multiline strings or background operators. Therefore, these characters must be explicitly blacklisted to prevent command injection when evaluated by `/bin/sh`.
**Prevention:** Always blacklist newlines (`\n`, `\r`) and the background operator (`&`) when trying to restrict execution to single, simple shell commands using manual token parsing.
