## 2025-02-18 - Prevent Command Injection with shell_words
**Vulnerability:** The application was vulnerable to command injection because it used `shell_words::split` to parse shell commands, which does not naturally block newlines (`\n`, `\r`) or background operators (`&`).
**Learning:** `shell_words::split` does not protect against control characters like newlines or background operators when the parsed command is subsequently passed to `/bin/sh` for execution.
**Prevention:** Always explicitly block command injection operators like `&`, `\n`, `\r`, `&&`, `||`, `;`, `|`, `` ` ``, `$()`, `>`, and `<` before executing shell commands via `/bin/sh` or avoid `/bin/sh` directly if possible.
