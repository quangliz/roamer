## 2025-02-14 - Fix command injection vulnerability in shell execution
**Vulnerability:** Command injection via newlines and background operators in `classify_shell`.
**Learning:** `shell_words::split` does not naturally block newlines or background operators, which can lead to command injection when the command string is executed by `/bin/sh`.
**Prevention:** Explicitly blacklist `\n`, `\r`, and `&` in the `classify_shell` validation logic.
