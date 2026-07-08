# Roamer

Roamer is a lightweight Linux desktop companion. The native Rust process draws a
transparent, always-on-top SVG character that walks along the bottom of the
screen, reacts to pointer hover, and exposes a small Unix socket protocol.
The optional Python agent layer, called Clawd in the default prompt/UI, collects
a user query and uses OpenAI/LangChain tools to answer, run local actions, update
the roamer animation state, and show short speech bubbles.

The project currently targets X11 desktops. It uses Xlib/XShape/XFixes/XRender
for the transparent input-shaped window, Cairo for drawing, and Pango/Cairo for
UTF-8 speech text layout.

## Features

- SVG desktop pet rendered from `assets/pets/*.svg` through Cairo/librsvg.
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
- Local skill metadata discovery for reusable work-assistant workflows without
  loading every workflow into every prompt.

## Project Layout

```text
.
|-- Cargo.toml            # Rust crate manifest
|-- Makefile              # Native build, install, and dependency targets
|-- README.md             # Project documentation
|-- AGENTS.md             # Instructions for future coding agents
|-- roamer-ask            # Query launcher for the Python agent
|-- roamer.c              # Legacy single-file prototype/reference
|-- scripts/              # Harness and control-loop utilities
|   |-- roamerctl.py      # Socket control client
|   `-- smoke.sh          # Live loop smoke harness
|-- src/                  # Current Rust implementation
|   |-- main.rs           # CLI flags and lifecycle wiring
|   |-- window/           # X11 window, render loop, input shaping
|   |-- socket/           # Unix socket protocol and server
|   |-- state/            # Movement and animation state transitions
|   |-- drawing/          # Cairo/Pango rendering and speech bubble
|   |-- daemon/           # PID files, signals, daemon fork
|   `-- mascot/           # SVG asset loading plus archived frame data
|-- assets/pets/          # Asset-backed Clawd emotes
|-- src_c/                # Archived C implementation/reference
`-- agent/
    |-- agent.py          # LangGraph/OpenAI agent runner
    |-- config.py         # Config paths and defaults
    |-- gui_input.py      # PyQt query dialog
    |-- memory.py         # sqlite-vec long-term memory
    |-- skills/           # Built-in lightweight workflow skills
    |-- tools.py          # Agent tool implementations
    `-- requirements.txt
```

The Makefile builds the Rust crate with Cargo; treat `src_c/` and the top-level
`roamer.c` as archived C references unless you intentionally decide to refresh
or remove them.

## Requirements

Native build dependencies:

```bash
sudo apt install build-essential cargo rustc pkg-config \
  libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev \
  libpango1.0-dev librsvg2-dev
```

The crate uses Rust 2024 edition, so use Rust 1.85 or newer.

Optional Python agent dependencies:

```bash
sudo apt install python3-venv python3-pyqt5 zenity notify-osd xclip
```

Some tools are optional and have fallbacks:

- `roamer-ask` prefers the custom PyQt dialog, then `zenity`, then terminal input.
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
- `working_notes.json`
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
  "web_search_model": "gpt-5.5",
  "web_search_context_size": "low",
  "request_timeout_seconds": 30,
  "graph_recursion_limit": 8,
  "max_tool_rounds": 3,
  "max_tool_calls_per_round": 4,
  "max_tool_result_chars": 8000,
  "history_max_messages": 16,
  "history_summary_max_entries": 12,
  "trace_enabled": true,
  "trace_feedback_path": "~/.roamer/trace_feedback.jsonl",
  "eval_fixtures_path": "~/.roamer/eval_fixtures.jsonl",
  "harness_handoff_path": "~/.roamer/harness_handoff.md",
  "work_brief_proposal_path": "~/.roamer/work_brief_proposal.md",
  "work_brief_proposal_json_path": "~/.roamer/work_brief_proposal.json",
  "work_brief_auto_proposal_enabled": true,
  "context_health_in_prompt": true,
  "default_run_mode": "assist",
  "harness_context_enabled": true,
  "tool_approval_mode": "on_request",
  "tool_approval_timeout_seconds": 120,
  "approval_bubble_updates": true,
  "network_read_approval_required": false,
  "external_tool_policies": {},
  "mcp_servers": {},
  "mcp_catalog_enabled": true,
  "mcp_catalog_max_chars": 6000,
  "mcp_tool_schema_max_chars": 1000,
  "skills_enabled": true,
  "skill_metadata_max_bytes": 8000,
  "memory_store_policy": "salient",
  "stream_bubble_updates": true,
  "min_streaming_animation_seconds": 0.8
}
```

The config file is created automatically on first agent run if it does not
already exist. If neither `OPENAI_API_KEY` nor `~/.roamer/config.json` has a
key, Roamer prompts for one when you run `roamer-ask` or an agent command, then
saves it to `~/.roamer/config.json`.

The loop-budget settings keep a query from leaving the roamer stuck in a
thinking/loading state. If a query hits the budget or an API/tool error, the
agent sends a final speech bubble and returns the roamer to the done animation.
The terminal streams model output, and the speech bubble streams response
updates by default. Set `stream_bubble_updates` to `false` for final-only bubble
updates when structured Markdown should be formatted only after the full
response is available. `min_streaming_animation_seconds` keeps the typing
animation visible briefly even when the model response completes quickly.

Harness settings add observability and context control:

- `trace_enabled` writes JSONL traces to `~/.roamer/traces/`.
- `trace_feedback_path` stores local human feedback labels for traces.
- `eval_fixtures_path` stores JSONL eval fixtures exported from labeled traces.
- `harness_handoff_path` stores a Markdown handoff generated from recent
  trace, feedback, and fixture evidence.
- `work_brief_proposal_path` stores reviewed work-brief update proposals.
- `work_brief_proposal_json_path` stores the structured sidecar used by
  `--apply-work-brief-proposal`.
- `work_brief_auto_proposal_enabled` writes a reviewed proposal after a run
  only when the query or response contains structured work markers such as
  `task:`, `blocker:`, `decision:`, `link:`, or Markdown task boxes.
- `context_health_in_prompt` adds context-health warnings to the model prompt
  when the current work context has blockers, missing focus, or other drift.
- `default_run_mode` controls the normal `--query` behavior:
  - `chat`: no tool binding; answer from the prompt, memory, and loaded context.
  - `assist`: work-support default with progressive read/search/tool use and
    approval-gated side effects.
  - `act`: tool-forward mode for explicit action requests while still honoring
    harness policy and approvals.
- `harness_context_enabled` adds a workspace summary and nearby
  `AGENTS.override.md`/`AGENTS.md` guidance to the model prompt.
- `project_doc_max_bytes` caps how much project guidance is loaded.
- `max_tool_result_chars` truncates very large tool results before they are
  returned to the model.
- `history_max_messages` keeps recent conversation turns in `history.json`.
- `history_summary_max_entries` controls how many older compacted turn snippets
  are retained in `working_notes.json`.
- `web_search_model` controls the model used by the `web_search` tool's
  Responses API call. `web_search_context_size` can be `low`, `medium`, or
  `high`; higher values give the hosted search tool more result context and may
  increase latency.
- `tool_approval_mode` controls approval-required tools:
  - `on_request`: ask through `zenity` when available, otherwise terminal input,
    and reject if no interactive approval path exists.
  - `auto`: approve policy-gated tool calls automatically. Use only in trusted
    environments.
  - `reject`: fail closed without prompting.
- `approval_bubble_updates` mirrors pending, approved, and rejected tool
  approvals into the Roamer speech bubble while the real approval decision still
  happens through `zenity`, terminal input, or config.
- `network_read_approval_required` makes web search/page-read tools require
  approval too. By default, ordinary network reads are allowed, while local or
  internal URLs still require approval.
- `external_tool_policies` lets future MCP or connector tools declare harness
  risk metadata without editing `agent/harness.py`. Example:
  `{"mcp.docs.search": {"risk": "network_read", "description": "searches docs"}}`.
  Valid risks are `read`, `side_effect`, `network_read`, `sensitive_read`,
  `variable`, and `unknown`. Invalid or missing risks fail closed as `unknown`.
- `mcp_servers` configures stdio MCP servers. Roamer supports `command`,
  `args`, `env`, `cwd`, `enabled`, `enabled_tools`, `disabled_tools`,
  `startup_timeout_sec`, `tool_timeout_sec`, `default_tools_approval_mode`,
  and per-tool `tools.<name>.approval_mode`. Streamable HTTP and OAuth are not
  supported yet.
- `mcp_catalog_enabled` discovers configured MCP tool schemas at run start and
  adds a compact catalog to the harness prompt. `mcp_catalog_max_chars` caps the
  whole catalog, and `mcp_tool_schema_max_chars` caps each tool schema.
- `skills_enabled` lists reusable workflow skills in the harness context.
  Roamer loads only each skill's name, description, and `SKILL.md` path. When a
  skill matches the task, the agent can read that specific file with
  `read_file`.
- `skill_dirs` defaults to built-in skills under `agent/skills/` plus user
  skills under `~/.roamer/skills/`.
- `memory_store_policy` controls automatic durable memory writes:
  - `salient`: store only turns that look preference- or future-facing.
  - `all`: store every completed turn.
  - `manual_only`: store only explicit notes through the `remember_note` tool.
  - `off`: do not store durable memories.

Traces may include prompts, tool names/arguments, and short result previews, so
treat `~/.roamer/traces/` as local diagnostic data.

Built-in skills currently cover research with citations, workspace briefs,
debugging notes, and screen help. To add a user skill, create a directory like
`~/.roamer/skills/my-workflow/SKILL.md`:

```md
---
name: my-workflow
description: Use when the user asks for this repeatable workflow.
---

# My Workflow

1. Follow the repeatable steps.
2. State how to verify the result.
```

To ask the agent directly:

```bash
./roamer-ask
```

The query prompt uses `auto` backend selection by default: the custom PyQt
dialog if available, then `zenity`, then terminal input. You can force a backend:

```bash
ROAMER_INPUT_BACKEND=zenity ./roamer-ask
ROAMER_INPUT_BACKEND=cli ./roamer-ask
./roamer-ask --backend qt
ROAMER_RUN_MODE=chat ./roamer-ask
./roamer-ask --backend cli --mode act
ROAMER_CHOOSE_MODE=1 ./roamer-ask
./roamer-ask --backend cli --choose-mode
./roamer-ask --harness-components
./roamer-ask --harness-status
./roamer-ask --tool-policy
./roamer-ask --skills
./roamer-ask --mcp-tools
./roamer-ask --workspace-diff
./roamer-ask --recent-traces
./roamer-ask --context-health
./roamer-ask --work-brief
./roamer-ask --session-recap
./roamer-ask --compact-history
./roamer-ask --commands
```

`roamer-ask` uses `default_run_mode` unless `ROAMER_RUN_MODE` or `--mode`
selects `chat`, `assist`, or `act` for that prompt. Use
`ROAMER_CHOOSE_MODE=1` or `--choose-mode` to pick the mode from the prompt UI
for a single turn. The status, tool-policy, recent-traces, context-health,
skills, work-brief, session-recap, harness-components, and commands quick
actions do not open the prompt UI or call the model. From the normal prompt,
`/components`, `/harness`, `/status`, `/policy`, `/permissions`, `/skills`,
`/mcp`, `/mcp-tools`, `/traces`, `/runs`, `/diff`, `/health`, `/work`,
`/recap`, `/help`, and `/commands` run local quick actions and mirror the result
to the speech bubble when the roamer socket is available.
Prompt commands `/good [note]`,
`/bad [note]`, and `/feedback pass|fail [note]` label the latest trace for the
improvement loop. Prompt command `/compact` compacts older chat history into
`working_notes.json` without calling the model. Prompt command `/note ...` adds
a short-term working note. Prompt commands `/goal ...` or `/focus ...`,
`/task ...`, `/blocker ...`, `/decision ...`, and `/done <id>` update the
short-term work brief directly. Prefix a normal prompt with `/chat ...`,
`/assist ...`, `/act ...`, or
`/mode chat ...` to select the run mode for just that query.

To bypass the query UI:

```bash
python3 agent/agent.py --query "What is my disk usage?"
python3 agent/agent.py --query "Help me think through this plan" --mode chat
```

Memory inspection and forgetting do not require an OpenAI API call:

```bash
python3 agent/agent.py --list-memories
python3 agent/agent.py --forget-memory 12
python3 agent/agent.py --list-working-notes
python3 agent/agent.py --add-working-note "Remember this for the current task"
python3 agent/agent.py --clear-working-notes
python3 agent/agent.py --compact-history
python3 agent/agent.py --compact-history --compact-keep-messages 8
python3 agent/agent.py --work-brief
python3 agent/agent.py --set-work-focus "Prepare the Roamer harness milestone"
python3 agent/agent.py --add-work-task "Run make test after the next harness change"
python3 agent/agent.py --complete-work-task 1
python3 agent/agent.py --add-work-blocker "Need a real failing trace before model-scored evals"
python3 agent/agent.py --add-work-decision "Keep eval replay deterministic until fixtures are stable"
python3 agent/agent.py --add-work-link roadmap docs/harness-roadmap.md
python3 agent/agent.py --propose-work-brief "focus: Ship work brief proposal
task: Add CLI smoke coverage
decision: Keep proposal review-only"
python3 agent/agent.py --apply-work-brief-proposal
python3 agent/agent.py --apply-work-brief-proposal --force-work-brief-proposal
python3 agent/agent.py --context-health
python3 agent/agent.py --session-recap
python3 agent/agent.py --harness-components
python3 agent/agent.py --harness-status
python3 agent/agent.py --tool-policy
python3 agent/agent.py --skills
python3 agent/agent.py --mcp-tools
python3 agent/agent.py --mcp-tools docs
python3 agent/agent.py --workspace-diff
python3 agent/agent.py --clear-work-brief
python3 agent/agent.py --recent-traces
python3 agent/agent.py --feedback-latest --feedback-rating pass --feedback-note "Helpful answer"
python3 agent/agent.py --trace-report ~/.roamer/traces/20260706-120000-1234.jsonl
python3 agent/agent.py --trace-feedback ~/.roamer/traces/20260706-120000-1234.jsonl --feedback-rating fail --feedback-note "Wrong tool path"
python3 agent/agent.py --trace-retrospective
python3 agent/agent.py --trace-retrospective ~/.roamer/traces/*.jsonl
python3 agent/agent.py --export-eval-fixtures ~/.roamer/traces/*.jsonl
python3 agent/agent.py --replay-eval-fixtures
python3 agent/agent.py --replay-eval-fixtures ~/.roamer/eval_fixtures.jsonl --replay-limit 10
python3 agent/agent.py --harness-handoff
python3 agent/agent.py --harness-handoff ~/.roamer/traces/*.jsonl --handoff-output /tmp/roamer_handoff.md
```

The agent also has memory tools for user-approved memory actions:
`list_memories`, `remember_note`, and `forget_memory`. Reading memory is treated
as sensitive, and writing/deleting memory is treated as a side effect by the
harness policy.

Working notes are short-term context for the current work stream, not durable
personal memory. The agent can use `list_working_notes`, `add_working_note`, and
`clear_working_notes` to keep lightweight task state across turns; the user can
also add one directly with `--add-working-note` or `/note ...`. Older chat turns
are compacted into `working_notes.json` before they are trimmed from
`history.json`. Use `--compact-history` or `/compact` to manually compact older
chat history into the same short-term summary while retaining the newest
messages in `history.json`.

The structured work brief is a scan-friendly layer over the same short-term
context store. It tracks the current focus plus tasks, blockers, decisions, and
links, and is included in the prompt before compacted history. The agent can use
`list_work_brief`, `set_work_focus`, `add_work_task`, `complete_work_task`,
`add_work_blocker`, `add_work_decision`, `add_work_link`, and
`clear_work_brief` when a conversation turns into an ongoing work stream.
`propose_work_brief_update` and `--propose-work-brief` draft reviewed updates
from text or recent history without applying them; the output includes the
commands to apply after inspection.
When `work_brief_auto_proposal_enabled` is true, Roamer also writes that
proposal after a normal query if structured work markers appear in the turn.
`apply_work_brief_proposal` and `--apply-work-brief-proposal` apply the
structured JSON sidecar only when explicitly invoked, preserving the
review-before-apply boundary. Proposal applies are rejected if the current
brief changed after the proposal was created; rerun the proposal or pass
`--force-work-brief-proposal` when intentionally applying an older reviewed
sidecar.
`context_health_check` and `--context-health` report missing focus, too many
open tasks, blockers, stale context, and full scratchpads before those issues
quietly degrade future answers.
`session_recap` and `--session-recap` produce a read-only current-state handoff:
focus, context health, work brief, open items, recent compacted history,
working notes, and suggested next step without calling the model.
`harness_components` and `--harness-components` inventory the major harness
agent components that Roamer has locally: loop, budgets, desktop feedback,
control plane, tools, approvals, context, memory, skills, MCP, work state,
observability, feedback, eval fixtures, and handoff.
`harness_status` and `--harness-status` provide a human-readable control-plane
snapshot: model and tool budgets, approval mode, context settings, work brief,
proposal freshness, memory, skills, MCP, traces, eval fixtures, and handoff
paths.
`tool_policy_report` and `--tool-policy` list local and external tool risk
classes plus whether each class is an approval candidate, making Roamer's
permission posture inspectable before a run.
`skills_report` and `--skills` list discovered workflow skill metadata and
configured skill directories without loading full skill instructions or calling
the model. This mirrors Codex-style progressive disclosure: the prompt sees a
small skill catalog, and a full `SKILL.md` is read only when a task actually
matches that workflow.
`--mcp-tools` and prompt commands `/mcp` or `/mcp-tools` list configured MCP
server tools without calling the model, giving the user a quick integration
diagnostic before asking Roamer to use an external system.
`workspace_diff`, `--workspace-diff`, and `/diff` show git status, diff stats,
a capped tracked diff preview, and untracked file paths without calling the
model. This gives the user a Codex-style workspace review surface before asking
Roamer for a plan, recap, or review.
When `context_health_in_prompt` is enabled, those warnings are added to the run
prompt only when issues are present, so Roamer can ask for clarification or
suggest a brief refresh at the right moment.

Trace reports are offline harness evals. They inspect a JSONL trace for loop
budget exhaustion, missing final responses, unsafe tool-policy decisions,
rejected tools that still executed, and raw Markdown table separators that would
look wrong in the speech bubble.
`recent_traces` and `--recent-traces` summarize the latest trace files, pass/fail
counts, issue codes, feedback labels, and the next trace-retrospective command
without calling the model.
`--feedback-latest` and prompt commands `/good`, `/bad`, and `/feedback` attach
human feedback to the newest trace so useful or broken runs can become eval
fixtures without copying trace paths by hand.

Trace retrospectives aggregate recent traces and turn recurring failure modes
into suggested harness follow-ups. This is intentionally local and deterministic
for now: it helps decide whether the next change belongs in config, a skill,
project guidance, or the core loop before adding model-scored evals.
Human feedback labels are stored in `trace_feedback.jsonl` and are included in
retrospectives, so a trace that looks structurally clean can still be marked as
needing work.
Fail-labeled traces can be exported to `eval_fixtures.jsonl`, preserving the
original query, response preview, tool path, policy decisions, structural
issues, and feedback note for later replay or grader design.
The replay command is currently a local dry-run gate: it validates that exported
fixtures have the fields needed for replay and reports malformed JSONL, missing
queries, missing source traces, and unusable ratings without calling the model or
executing tools.
The handoff command writes a reviewed-change artifact with the trace evidence,
fixture readiness, human feedback notes, ranked harness changes, and suggested
validation commands. It is meant to keep the loop concrete without letting the
agent silently rewrite its own harness.

MCP stdio servers can expose external work tools such as docs, issue trackers,
or browser automation. The agent first uses `list_mcp_tools`, then calls a
specific tool through `call_mcp_tool`. MCP calls are policy-gated by server/tool
config and `external_tool_policies`. When `mcp_catalog_enabled` is true, Roamer
also discovers the available tool schemas at run start and includes a compact
catalog in the prompt so the model can form valid `arguments_json` without
guessing. Example:

```json
{
  "mcp_servers": {
    "docs": {
      "command": "npx",
      "args": ["-y", "@example/docs-mcp"],
      "enabled": true,
      "default_tools_approval_mode": "prompt",
      "enabled_tools": ["search", "read"]
    }
  },
  "external_tool_policies": {
    "mcp.docs.search": {
      "risk": "network_read",
      "description": "searches external docs"
    }
  }
}
```

When installed, `roamer-ask` uses `~/.roamer/venv/bin/python` if present.

## Roamer Socket Protocol

The Rust process listens on `~/.roamer/roamer.sock` and accepts newline-delimited
commands:

```text
STATE thinking
STATE looping
STATE streaming
STATE done
STATE idle
STATE walking
STATE rest
EMOTE happy
EMOTE working-typing 120
EMOTE clear
TEXT <utf8 bytes encoded as lowercase hex>
```

State meanings:

- `thinking`: show the thinking pose and thought dots.
- `looping`: show a loading loop while tools run.
- `streaming`: show the typing animation while model text is streaming.
- `done`: show the happy completion pose briefly, then return to walking.
- `idle`: compatibility alias for resuming normal roaming.
- `walking`: resume roaming.
- `rest`: play the idle animation briefly, then resume roaming.
- `EMOTE`: show an SVG emote from `assets/pets`. Names may be slugs like
  `happy`, full filenames like `clawd-happy.svg`, or `clear`. The optional
  second argument is a frame count at 20 FPS; without it the emote remains
  until another emote or `EMOTE clear`.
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

Animated mascot assets are rendered directly from their source SVGs by the
native Cairo runtime. Static SVG assets still use librsvg.

Keep native changes focused in `src/`. Important behavior boundaries:

- `src/window/` owns X11 setup, input shaping, frame timing, and event handling.
- `src/socket/` owns the Unix socket protocol and command parsing.
- `src/state/` owns movement and state transitions.
- `src/drawing/` owns visual rendering and speech bubble layout.
- `src/mascot/` owns SVG asset loading, runtime animated-SVG rendering, and
  mascot scaling.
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
- `make test` compiles the Rust binary, runs Rust unit tests, syntax-checks
  Python and shell scripts, checks the control client, and runs the smoke
  harness.
- `agent/harness.py` provides the first agent harness primitives: workspace
  context gathering, project guidance loading, per-run JSONL tracing, and
  tool-result truncation.
- The harness prompt includes a work-support loop so Roamer treats the work
  brief and context-health warnings as state, keeps ongoing help oriented around
  focus/blockers/next actions, and drafts reviewed updates before mutating
  short-term context.
- The agent now evaluates every tool call through a central policy before
  execution. Side-effecting tools, sensitive reads, risky shell commands,
  sensitive file reads, local/internal page reads, and unknown tools require
  approval or fail closed depending on `tool_approval_mode`. Approval-required
  calls are also mirrored into the speech bubble so the desktop companion shows
  when the loop is paused for human review.
- `--harness-status` is the human-facing status surface for the local harness:
  it reports permissions, budgets, context health, work state, integrations, and
  observability paths without calling the model.
- External/MCP-style tool metadata can be registered with
  `external_tool_policies`, and configured stdio MCP servers can be inspected
  through `list_mcp_tools` and invoked through policy-gated `call_mcp_tool`.
- Local skills follow progressive disclosure: metadata is visible up front,
  full `SKILL.md` instructions are read only when a matching workflow is useful.
  Skill file reads are traced as `skill_activation` events.
- Durable memory is separate from short-term chat history. `history.json` keeps
  recent conversation turns, while sqlite-vec stores typed long-term memories
  with soft deletion and user inspection/forget controls.
- Working notes and compacted history live in `working_notes.json`, giving the
  loop a small short-term scratchpad that survives prompt trimming without
  becoming long-term memory.
- The structured work brief also lives in `working_notes.json`, giving the
  loop a compact current-focus/task/blocker/decision/link view before older
  chat summaries are selected into the prompt.
- `scripts/check_harness_policy.py` exercises the policy layer as part of
  `make test`.
- `scripts/check_mcp_client.py` exercises the stdio MCP adapter against a fake
  MCP server.
- `scripts/check_context_state.py` exercises working notes and history
  compaction.
- `scripts/check_memory_lifecycle.py` exercises memory add/list/query/forget
  behavior when sqlite-vec is available.
- `scripts/check_trace_eval.py` exercises offline trace evaluation and
  retrospective aggregation for common harness failure modes.

If `DISPLAY` is not set or cannot be opened, the live X11 smoke test is skipped
instead of failing. That keeps non-graphical validation useful while still
exercising the real event loop on a desktop session.

Manual socket control examples:

```bash
python3 scripts/roamerctl.py state thinking
python3 scripts/roamerctl.py emotes
python3 scripts/roamerctl.py emote happy --seconds 3
python3 scripts/roamerctl.py text "hello from the harness"
python3 scripts/roamerctl.py state done
python3 scripts/roamerctl.py state walking
python3 scripts/roamerctl.py state rest
```

Current maintenance notes:

- Unix socket paths still have platform length limits; keep an eye on this if
  runtime paths become longer or configurable.
- The checked-in `venv/`, `build/`, and `roamer` binary are generated artifacts;
  avoid using them as source of truth.
