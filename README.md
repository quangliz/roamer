# Roamer

Roamer is a lightweight Linux desktop companion. The native C process draws a
transparent, always-on-top pixel-art character that walks along the bottom of
the screen, reacts to pointer hover, and exposes a small Unix socket protocol.
The optional Python agent layer, called Clawd in the default prompt/UI, collects
a user query and uses OpenAI/LangChain tools to answer, run local actions, update
the roamer animation state, and show short speech bubbles.

The project currently targets X11 desktops. It uses Xlib/XShape/XFixes/XRender
for the transparent input-shaped window, Cairo for drawing, and Pango/Cairo for
UTF-8 speech text layout.

## Features

- Pixel-art desktop pet rendered with Cairo.
- UTF-8 speech bubble rendering through Pango/Cairo.
- Transparent, borderless, sticky X11 dock-style window.
- Input shape follows the character, so only the sprite area receives hover
  events.
- Background daemon mode with PID file management.
- Local Unix socket at `~/.roamer/roamer.sock` for animation and text updates.
- Speech bubbles stay visible for 30 seconds and include close and continue
  controls.
- Optional Python AI helper with chat history, sqlite-vec memory, local desktop
  tools, web lookup helpers, clipboard helpers, screenshots, and notifications.
- Harness-oriented agent runtime context: per-run traces, project guidance
  loading, workspace summaries, and tool-output truncation for long runs.

## Project Layout

```text
.
|-- Makefile              # Native build, install, and dependency targets
|-- README.md             # Project documentation
|-- AGENTS.md             # Instructions for future coding agents
|-- roamer-ask            # Query launcher for the Python agent
|-- roamer.c              # Legacy single-file prototype/reference
|-- scripts/              # Harness and control-loop utilities
|   |-- roamerctl.py      # Socket control client
|   `-- smoke.sh          # Live loop smoke harness
|-- src/                  # Current modular C implementation
|   |-- main.c            # CLI flags and lifecycle wiring
|   |-- window.c          # X11 window, render loop, socket protocol
|   |-- roamer.c          # State machine and behavior
|   |-- drawing.c         # Pixel-art rendering and speech bubble
|   |-- daemon.c          # PID files, signals, daemon fork
|   `-- *.h
`-- agent/
    |-- agent.py          # LangGraph/OpenAI agent runner
    |-- config.py         # Config paths and defaults
    |-- gui_input.py      # PyQt query dialog
    |-- memory.py         # sqlite-vec long-term memory
    |-- tools.py          # Agent tool implementations
    `-- requirements.txt
```

The Makefile builds from `src/*.c`; treat the top-level `roamer.c` as a legacy
prototype unless you intentionally decide to refresh or remove it.

## Requirements

Native build dependencies:

```bash
sudo apt install build-essential pkg-config \
  libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev \
  libpango1.0-dev
```

Optional Python agent dependencies:

```bash
sudo apt install python3-venv python3-pyqt5 zenity notify-osd xclip
```

Some tools are optional and have fallbacks:

- `roamer-ask` prefers `zenity`, then the PyQt dialog, then terminal input.
- Clipboard tools use `xclip` or `xsel`.
- Screenshot analysis tries `gnome-screenshot`, `scrot`, then ImageMagick
  `import`.

## Build

```bash
make
```

This produces `./roamer`.

To remove build outputs:

```bash
make clean
```

## Run

Foreground:

```bash
./roamer
```

Daemon mode:

```bash
./roamer --daemon
```

Stop a daemon:

```bash
./roamer --stop
```

Show CLI help:

```bash
./roamer --help
```

Runtime files are stored under `~/.roamer/`:

- `roamer.pid`
- `roamer.sock`
- `config.json`
- `history.json`
- `roamer_memory.db`

## Install

Install the native binary, query script, and agent files under `~/.roamer`, with
symlinks in `~/.local/bin`:

```bash
make install
```

Install Python dependencies into `~/.roamer/venv`:

```bash
make install-deps
```

Uninstall:

```bash
make uninstall
```

## Configure the AI Agent

The Python agent needs an OpenAI API key. Either export it:

```bash
export OPENAI_API_KEY="..."
```

or store it in `~/.roamer/config.json`:

```json
{
  "openai_api_key": "...",
  "model": "gpt-4o-mini",
  "request_timeout_seconds": 30,
  "graph_recursion_limit": 8,
  "max_tool_rounds": 3,
  "max_tool_calls_per_round": 4,
  "max_tool_result_chars": 8000,
  "trace_enabled": true,
  "harness_context_enabled": true,
  "tool_approval_mode": "on_request",
  "tool_approval_timeout_seconds": 120,
  "network_read_approval_required": false,
  "stream_bubble_updates": false
}
```

The config file is created automatically on first agent run if it does not
already exist.

The loop-budget settings keep a query from leaving the roamer stuck in a
thinking/loading state. If a query hits the budget or an API/tool error, the
agent sends a final speech bubble and returns the roamer to the done animation.
The terminal can still stream model output, but the speech bubble defaults to
final-only updates so Markdown tables and other structured output are formatted
only after the full response is available.

Harness settings add observability and context control:

- `trace_enabled` writes JSONL traces to `~/.roamer/traces/`.
- `harness_context_enabled` adds a workspace summary and nearby
  `AGENTS.override.md`/`AGENTS.md` guidance to the model prompt.
- `project_doc_max_bytes` caps how much project guidance is loaded.
- `max_tool_result_chars` truncates very large tool results before they are
  returned to the model.
- `tool_approval_mode` controls approval-required tools:
  - `on_request`: ask through `zenity` when available, otherwise terminal input,
    and reject if no interactive approval path exists.
  - `auto`: approve policy-gated tool calls automatically. Use only in trusted
    environments.
  - `reject`: fail closed without prompting.
- `network_read_approval_required` makes web search/page-read tools require
  approval too. By default, ordinary network reads are allowed, while local or
  internal URLs still require approval.

Traces may include prompts, tool names/arguments, and short result previews, so
treat `~/.roamer/traces/` as local diagnostic data.

To ask the agent directly:

```bash
./roamer-ask
```

The query prompt uses `auto` backend selection by default: `zenity` if
available, then PyQt, then terminal input. You can force a backend:

```bash
ROAMER_INPUT_BACKEND=zenity ./roamer-ask
ROAMER_INPUT_BACKEND=cli ./roamer-ask
./roamer-ask --backend qt
```

To bypass the query UI:

```bash
python3 agent/agent.py --query "What is my disk usage?"
```

When installed, `roamer-ask` uses `~/.roamer/venv/bin/python` if present.

## Roamer Socket Protocol

The C process listens on `~/.roamer/roamer.sock` and accepts newline-delimited
commands:

```text
STATE thinking
STATE looping
STATE done
STATE idle
TEXT <utf8 bytes encoded as lowercase hex>
```

State meanings:

- `thinking`: show the thinking pose and thought dots.
- `looping`: show a loading loop while tools run.
- `done`: show the happy completion pose briefly, then return to walking.
- `idle`: return to walking.
- `TEXT`: show a temporary speech bubble above the roamer.

Speech bubbles remain visible for 30 seconds after the latest text update. The
`X` button closes the bubble immediately, and `Continue` opens `roamer-ask` so
the user can keep the conversation going.

## Development

Useful validation commands:

```bash
make
make test
```

Keep native changes focused in `src/`. Important behavior boundaries:

- `src/window.c` owns X11 setup, input shaping, frame timing, and socket parsing.
- `src/roamer.c` owns movement and state transitions.
- `src/drawing.c` owns visual rendering.
- `agent/tools.py` can execute local shell commands, read/write files, and open
  apps, so changes there need extra safety review.

## Harness and Loop Engineering

The harness layer is intentionally small but gives the project a repeatable
control surface. The roadmap for turning Roamer into a fuller work-assistant
harness lives in `docs/harness-roadmap.md`.

- `scripts/roamerctl.py` sends socket commands without loading the OpenAI agent.
- `scripts/smoke.sh` starts `roamer` with a temporary `HOME`, waits for
  `~/.roamer/roamer.sock`, sends state and text commands, verifies the process
  stays alive, and cleans up.
- `make test` compiles the C binary, syntax-checks Python and shell scripts,
  checks the control client, and runs the smoke harness.
- `agent/harness.py` provides the first agent harness primitives: workspace
  context gathering, project guidance loading, per-run JSONL tracing, and
  tool-result truncation.
- The agent now evaluates every tool call through a central policy before
  execution. Side-effecting tools, sensitive reads, risky shell commands,
  sensitive file reads, local/internal page reads, and unknown tools require
  approval or fail closed depending on `tool_approval_mode`.
- `scripts/check_harness_policy.py` exercises the policy layer as part of
  `make test`.

If `DISPLAY` is not set, the live X11 smoke test is skipped instead of failing.
That keeps non-graphical validation useful while still exercising the real event
loop on a desktop session.

Manual socket control examples:

```bash
python3 scripts/roamerctl.py state thinking
python3 scripts/roamerctl.py text "hello from the harness"
python3 scripts/roamerctl.py state done
```

Current maintenance notes:

- `make -B` can surface a warning about copying long socket paths into
  `sockaddr_un.sun_path`; keep an eye on this if runtime paths become longer or
  configurable.
- The checked-in `venv/`, `build/`, and `roamer` binary are generated artifacts;
  avoid using them as source of truth.
