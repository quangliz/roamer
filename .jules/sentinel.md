## 2024-06-25 - Avoid `shell=True` to prevent command injection
**Vulnerability:** Tools using `subprocess.Popen` or `subprocess.run` with `shell=True` and unsanitized string inputs were susceptible to command injection (e.g. `open_app`).
**Learning:** Hardcoded commands or parsed string commands should use a list of arguments rather than a raw string combined with `shell=True`. Using `shlex.split()` on user input allows parsing it into safe args arrays if space-separation is needed.
**Prevention:** Avoid `shell=True` for system commands except in dedicated raw shell-execution tools where it's explicitly by design.
