## 2024-06-25 - Command Injection Bypass in open_app
**Vulnerability:** Command injection via the `open_app` tool's fallback mechanism (`shell=True`).
**Learning:** The harness correctly gated `run_command` with an approval policy, but marked `open_app` as `allow` (safe). Because `open_app` caught `FileNotFoundError` and fell back to executing the raw string with `shell=True`, it acted as a backdoor. An attacker (via prompt injection) could intentionally provide an invalid app name with injected shell commands to completely bypass the `run_command` approval process.
**Prevention:** Never use `shell=True` for tools taking user/agent input, even as a fallback. Use `shlex.split()` to properly parse arguments for `subprocess.Popen` without a shell.
