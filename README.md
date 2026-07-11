# Roamer

Roamer is a Linux/X11 desktop companion implemented as one Rust executable. The
same binary renders the transparent desktop pet, opens the native X11 or terminal
prompt, runs bounded OpenAI Responses tool loops, manages memory and MCP
clients, and controls the renderer socket.

Installed symlinks expose the executable as `roamer`, `roamer-ask`,
`roamer-agent`, and `roamerctl`. Agent queries remain separate processes from
the renderer, so a network or tool failure cannot take down the desktop pet.

## Architecture

- `src/window/`, `src/drawing/`, `src/state/`, `src/mascot/`: X11/Cairo/Pango
  renderer and animation state.
- `src/cli.rs`: canonical commands, compatibility flags, and `argv[0]` alias
  routing.
- `src/agent_runtime.rs`, `src/openai.rs`: explicit bounded Responses API loop
  and the pinned `async-openai` transport boundary.
- `src/tools.rs`, `src/policy.rs`: capability filtering, approvals, bounded
  local/network/desktop tools, and process-group timeouts.
- `src/config.rs`, `src/history.rs`, `src/context.rs`, `src/memory.rs`:
  schema-v2 configuration and Rust-owned persistence.
- `src/mcp.rs`, `src/skills.rs`: official `rmcp` stdio clients, project
  instruction discovery, and constrained skill loading.
- `src/prompt.rs`, `src/x11_prompt.rs`: native X11 prompt/approval bubbles and
  terminal fallback.
- `src/socket/`, `src/socket_client.rs`: unchanged newline Unix-socket
  protocol on both sides.

The renderer and graphical input bubbles are X11-specific. Wayland-native
behavior is outside the current scope.

## Requirements

Debian/Ubuntu build dependencies:

```bash
sudo apt install build-essential cargo rustc pkg-config \
  libx11-dev libxext-dev libxfixes-dev libxrender-dev libcairo2-dev \
  libpango1.0-dev librsvg2-dev
```

Optional runtime helpers provide individual tools: `xclip` or `xsel` for the
clipboard; `gnome-screenshot`, `scrot`, or ImageMagick `import` for screen
capture; and `notify-send` for notifications.

Python, PyQt, LangChain, LangGraph, NumPy, sqlite-vec, venv, pip, and
PyInstaller are not used.

## Build and test

The normal release uses the existing X11/Cairo/Pango stack:

```bash
make
```

The `headless` target is retained as a compatibility alias for the same build:

```bash
make headless
make test
```

An explicit live API smoke test is opt-in and consumes API usage:

```bash
OPENAI_API_KEY=... make live-openai-smoke
```

## Commands and aliases

Renderer lifecycle:

```bash
roamer                 # foreground renderer
roamer daemon          # background renderer
roamer stop
roamer --daemon        # compatibility spelling
roamer --stop
```

Prompt or direct query:

```bash
roamer ask --backend auto --mode assist "summarize this project"
roamer ask --choose-mode
roamer agent --query "what is ownership?" --mode chat

roamer-ask --backend x11
roamer-agent --query "show system load" --mode assist
```

`auto` uses the native X11 input bubble when the display opens and otherwise
falls back to terminal input. Explicit `--backend x11` reports a clear error
when X11 is unavailable. `ROAMER_INPUT_BACKEND=auto|x11|cli` and
`ROAMER_RUN_MODE=chat|assist|act` remain supported.

For compatibility, legacy `gtk` and `qt` backend names route to the native X11
bubble; no GTK or Qt libraries are loaded. In the X11 bubble, Enter submits and
destroys the window immediately, Escape cancels, and Tab cycles modes when
`--choose-mode` is active.

Renderer control:

```bash
roamer ctl state thinking
roamer ctl text "Xin chào 🦀"
roamer ctl music 1
roamer ctl emote happy --seconds 2

roamerctl state done
```

Local management commands do not require or prompt for an API key:

```bash
roamer config show
roamer config set-key              # masked terminal/X11 entry
printf '%s' "$OPENAI_API_KEY" | roamer config set-key --stdin
roamer config clear-key

roamer memory list
roamer memory forget 12
roamer memory reindex              # calls Embeddings; requires a key
roamer skills list
roamer mcp list [SERVER]
roamer traces recent
```

## Query modes and approvals

- `chat`: no tools are sent to the model.
- `assist`: only read, network-read, and sensitive-read tools are sent. The
  model cannot initiate side effects.
- `act`: the complete tool set is available, subject to policy and approval.

Tool risks are `read`, `network_read`, `sensitive_read`, `side_effect`, and
`unknown`. Approval policy accepts:

- `on_request`: prompt for sensitive reads, side effects, private-network
  reads, risky shell commands, and unknown tools.
- `auto_read`: allow classified reads automatically, but still prompt for
  sensitive reads, side effects, and unknown/MCP tools.
- `deny`: allow safe reads and deny everything requiring approval.

Native X11 approval bubbles and terminal prompts show the tool, risk, reason, and
arguments. Timeouts and non-interactive sessions deny by default. MCP server
descriptions and annotation hints never override Roamer's configured risk.

Shell commands, files, directory listings, web bodies, MCP results, and model
tool rounds have explicit limits. Timed-out commands run in their own process
group and are killed as a group.

## Slash commands

The prompt recognizes these local commands before looking up credentials:

```text
/chat QUERY               /assist QUERY             /act QUERY
/mode chat|assist|act QUERY
/memory                   /forget ID
/skills                   /mcp [SERVER]
/note TEXT                /context                  /clear-context
/traces                   /help
```

## Runtime data and schema-v2 migration

Set `ROAMER_HOME` to isolate every runtime file. The default is `~/.roamer`.

```text
config.json               schema-v2 non-secret settings
credentials.json          OpenAI key, mode 0600
history.json              user/assistant text history
context.json              short-term notes and compacted summary
roamer_memory.db          memories plus Rust float32 embedding BLOBs
traces/*.jsonl            versioned lightweight run events
roamer.pid
roamer.sock
skills/
assets/pets/
```

On first schema-v2 load Roamer:

1. writes `config.v1.json.bak` before changing the legacy config;
2. atomically writes a legacy API key to `credentials.json` with mode `0600`;
3. removes the key from `config.json` only after that credential write
   succeeds;
4. imports recognized models, budgets, streaming, memory, tracing, policy,
   skills, and MCP values;
5. accepts legacy `human`/`ai` history roles and rewrites them as
   `user`/`assistant`;
6. imports old notes, conversation summary, and a formatted snapshot of focus,
   open tasks, blockers, and decisions into `context.json` once.

`working_notes.json`, old traces, and other legacy files are not deleted.

The textual `memories` table stays in `roamer_memory.db`. Rust adds a normal
`memory_embeddings` table containing memory ID, model, dimensions, float32
BLOB, and timestamp. Missing or model/dimension-mismatched embeddings are
recreated in bounded batches. `vec_memories` is never altered or dropped, so an
old installation can still be used for rollback. If embedding lookup fails,
Roamer falls back to recent textual memories.

To roll back, stop Roamer, restore `config.v1.json.bak` as `config.json`, and
run the old version. Back up `~/.roamer` before either direction of migration.

## MCP and skills

Only stdio MCP servers are supported. Streamable HTTP is explicitly out of
scope. A schema-v2 server entry looks like:

```json
{
  "mcp_servers": {
    "files": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/home/me/docs"],
      "enabled": true,
      "enabled_tools": [],
      "disabled_tools": [],
      "startup_timeout_seconds": 10,
      "tool_timeout_seconds": 60,
      "default_tool_risk": "unknown",
      "default_tools_approval": "on_request",
      "tools": {
        "read_file": { "risk": "read", "approval": "auto_read" }
      }
    }
  }
}
```

Roamer uses the server's actual JSON schemas and exposes sanitized function
names to the model. Enabled/disabled filters apply to listing and calls.
Unknown MCP tools cannot be silently auto-approved.

Skills are direct child directories containing `SKILL.md` frontmatter with
`name` and `description`. Metadata is advertised first; the `read_skill` tool
accepts only an exact discovered name. Canonical-path, symlink-escape, and byte
limit checks prevent arbitrary skill-path reads. Project instructions are
loaded from `AGENTS.override.md` or `AGENTS.md` from repository root through the
current directory, with overrides taking precedence at each level.

## Retired Python-era interfaces

The old quick-action and harness/eval machinery was intentionally removed.

| Old interface | Current equivalent |
|---|---|
| `--skills` | `roamer skills list` |
| `--mcp-tools` | `roamer mcp list` |
| `--recent-traces` | `roamer traces recent` |
| `--list-memories` | `roamer memory list` |
| `--forget-memory ID` | `roamer memory forget ID` |
| `scripts/roamerctl.py` | `roamer ctl` / `roamerctl` |
| PyQt/Zenity launcher | `roamer ask --backend x11|cli` |

Work-brief mutation/proposal commands, context-health scoring, feedback
fixtures, replay reports, retrospectives, harness handoffs, and Python trace
evaluators have no replacement. Short-term `/note` and `/context`, normal JSONL
traces, history, memory, project instructions, and read-only workspace skills
remain.

## Socket protocol

The renderer continues to accept newline-delimited commands at
`$ROAMER_HOME/roamer.sock` (or `~/.roamer/roamer.sock`):

```text
STATE thinking|looping|streaming|done|idle|walking|rest
TEXT <UTF-8 bytes encoded as hexadecimal>
MUSIC 0|1
EMOTE <slug> [duration_frames]
```

This protocol is backward compatible with existing external socket clients.

## API implementation notes

The transport follows the documented Responses function-call loop: response
output items (including reasoning items) are carried forward with
`function_call_output` items. Text is streamed from
`response.output_text.delta` events to stdout and the native bubble. Embeddings
are requested as float arrays and stored as Rust-owned float32 BLOBs.

- [OpenAI function calling](https://developers.openai.com/api/docs/guides/function-calling)
- [OpenAI streaming Responses](https://developers.openai.com/api/docs/guides/streaming-responses)
- [OpenAI embeddings reference](https://developers.openai.com/api/reference/resources/embeddings/methods/create)
- [Official MCP Rust SDK](https://github.com/modelcontextprotocol/rust-sdk)
