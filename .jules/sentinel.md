## 2024-05-18 - Shell Command Injection Bypass
**Vulnerability:** Shell classification did not flag newlines (`\n`, `\r`) or background operators (`&`).
**Learning:** `shell_words::split` parses newlines as arguments, but when passed to `/bin/sh -c`, the newline acts as a command separator, allowing unapproved side-effects.
**Prevention:** Explicitly block `\n`, `\r`, and `&` in shell token blacklists to prevent command injection bypasses.
