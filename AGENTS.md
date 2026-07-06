# AGENTS.md

Guidance for coding agents working in this repository.

## Project Summary

Roamer is a Linux/X11 desktop companion. The current application is split into:

- A Rust/X11/Cairo process in `src/` that renders the transparent desktop pet,
  tracks animation state, manages daemon lifecycle, and exposes a Unix socket.
- A Python agent in `agent/` that gathers user prompts, calls OpenAI/LangChain
  tools, stores chat memory in sqlite-vec, and sends state/text updates to the
  native roamer.
- A shell launcher, `roamer-ask`, that opens a prompt UI and runs the Python
  agent.

The Makefile builds the Rust crate with Cargo. `src_c/` and the top-level
`roamer.c` are older C references, not the primary build source.

## Source Boundaries

- `src/main.rs`: CLI parsing and top-level lifecycle.
- `src/window/`: X11 window creation, transparency/input shaping, render loop,
  and click/hover event handling.
- `src/socket/`: Unix socket setup, newline protocol parsing, and command
  execution.
- `src/state/`: movement, timers, animation state transitions.
- `src/drawing/`: Cairo/Pango rendering, overlays, speech bubble layout.
- `src/daemon/`: PID files, signal handling, daemon fork.
- `src/mascot/assets.rs`: SVG/librsvg asset loading, generated animated frame
  lookup, input-scale normalization, and static shadow cleanup.
- `scripts/compile_animated_svg.py`: compiles the supported animated-SVG subset
  into `assets/pets/generated/<slug>/` frame sets used by the native renderer.
- `agent/config.py`: runtime config paths and defaults under `~/.roamer`.
- `agent/agent.py`: LangGraph/OpenAI flow and roamer socket notifications.
- `agent/tools.py`: local tools exposed to the AI agent. Treat edits here as
  security-sensitive because they can execute commands and write files.
- `agent/memory.py`: sqlite-vec memory storage and embedding lookup.

## Build and Validation

Use these commands for routine validation:

```bash
make test
```

Useful environment checks:

```bash
pkg-config --modversion x11 xext xfixes xrender cairo
rustc --version
cargo --version
python3 --version
```

Do not rely on the checked-in `roamer` binary, `build/`, or `venv/` as evidence
that source is correct. Rebuild or validate from source.

`make test` compiles the Rust binary, runs Rust unit tests, checks Python and
shell syntax, verifies the socket control client, and runs `scripts/smoke.sh`.
The smoke harness starts the
real roamer loop against a temporary `HOME` when `DISPLAY` is available and
usable. Without an openable `DISPLAY`, it skips the live X11 portion cleanly.

## Runtime Contract

Runtime files live in `~/.roamer/`:

- `roamer.pid`
- `roamer.sock`
- `config.json`
- `history.json`
- `roamer_memory.db`

The Rust process accepts newline-delimited socket commands:

```text
STATE thinking
STATE looping
STATE streaming
STATE done
STATE idle
TEXT <utf8 bytes encoded as hex>
```

Keep socket changes backward-compatible with `agent/agent.py` unless you update
both sides together. Use `scripts/roamerctl.py` for manual socket checks:

```bash
python3 scripts/roamerctl.py state thinking
python3 scripts/roamerctl.py text "hello"
python3 scripts/roamerctl.py state done
```

Speech bubble UI is native Rust/X11 code. `src/drawing/` owns the shared
`SpeechLayout`, button drawing, and bubble geometry. `src/window/` owns the
matching input shape and click handling. Keep those two in sync whenever adding
or moving bubble controls.

The Python query loop has explicit budgets in `~/.roamer/config.json`:

- `request_timeout_seconds`
- `max_retries`
- `graph_recursion_limit`
- `max_tool_rounds`
- `max_tool_calls_per_round`
- `memory_enabled`
- `stream_bubble_updates`

If users report that a query never stops, inspect these budgets, the last
printed `🐾 Tool Call:` line, and whether memory lookup/writeback is failing.
The agent should always send either a final response or an error bubble before
returning the roamer to `done`.

Keep `stream_bubble_updates` true by default for the native response bubble.
Set it false only when a workflow needs final-only Markdown/table formatting,
because partial responses are not complete Markdown documents yet.

## Safety and Diagnosis

When encountering a non-trivial obstacle, do not patch around the symptom first.
Identify and explain:

1. the immediate symptom,
2. the likely root cause,
3. the local change made,
4. the system-level prevention or follow-up,
5. how the fix was validated.

Use external research when it can materially improve the diagnosis or solution,
especially for unfamiliar compiler/linker errors, X11/Cairo behavior, Python
package/version behavior, OpenAI/LangChain API changes, sqlite-vec behavior,
security implications, or platform limitations. Prefer official documentation,
issue trackers, release notes, and reputable technical references. If web access
is unavailable, state that limitation and proceed from local evidence.

## Known Pitfalls

- This is X11-specific code. Wayland behavior may differ unless the session is
  using XWayland-compatible behavior.
- Unix socket paths still have platform length limits; investigate this before
  making runtime paths longer or user-configurable.
- The Python tools can run shell commands, manipulate files, read clipboard
  contents, and open applications. Preserve the confirmation flow for risky
  commands and be careful when expanding tool permissions.
- `roamer-ask` must work both from the repository layout and from the installed
  `~/.roamer/bin` layout. It supports `ROAMER_INPUT_BACKEND=auto|qt|zenity|cli`,
  `roamer-ask --backend <name>`, `ROAMER_RUN_MODE=chat|assist|act`,
  `roamer-ask --mode <name>`, `ROAMER_CHOOSE_MODE=1`, and
  `roamer-ask --choose-mode`. It also exposes read-only quick actions:
  `--harness-components`, `--harness-status`, `--tool-policy`, `--skills`,
  `--mcp-tools`, `--workspace-diff`, `--recent-traces`, `--context-health`,
  `--work-brief`, `--session-recap`, and `--commands`,
  plus prompt slash commands `/components`, `/harness`, `/status`, `/policy`,
  `/permissions`, `/skills`, `/mcp`, `/mcp-tools`, `/diff`, `/traces`, `/runs`,
  `/health`, `/work`, `/recap`, `/help`, and `/commands`.
  User-explicit prompt
  commands `/good [note]`, `/bad [note]`, and `/feedback pass|fail [note]`
  attach feedback only to the latest trace. User-explicit prompt command
  `/compact` compacts older chat history into short-term context without
  calling the model. User-explicit prompt command `/note ...` adds only a
  short-term working note. User-explicit prompt commands `/goal ...`,
  `/focus ...`, `/task ...`, `/blocker ...`, `/decision ...`, and `/done <id>`
  mutate only the structured work brief. Prompt directives `/chat ...`,
  `/assist ...`, `/act ...`, and `/mode <mode> ...` select a one-query mode.
  Preserve fallback behavior when changing the prompt UI.

## Editing Guidelines

- Prefer focused changes in the module that owns the behavior.
- Keep Rust changes compatible with the existing Makefile, Cargo manifest, and
  `pkg-config` native library setup.
- Speech text is rendered with Pango/Cairo for UTF-8 support. Do not replace it
  with Cairo toy text or byte-based wrapping.
- Keep generated artifacts out of review unless the user explicitly asks to
  update them.
- If changing user-visible config, document the migration or compatibility story
  in `README.md`.
- If changing agent behavior, consider both CLI output and the roamer speech
  bubble/socket feedback.
