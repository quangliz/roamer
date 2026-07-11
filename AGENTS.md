# AGENTS.md

Guidance for coding agents working in this repository.

## Project summary

Roamer is a Linux/X11 desktop companion implemented as one Rust crate and one
runtime executable. `argv[0]` exposes the same binary as `roamer`,
`roamer-ask`, `roamer-agent`, and `roamerctl`. Agent queries are separate
processes from the renderer daemon.

There is no maintained Python runtime. Do not reintroduce Python, PyQt,
LangChain, LangGraph, NumPy, sqlite-vec extension loading, venv, pip, or
PyInstaller for application/control behavior.

## Source boundaries

- `src/main.rs`: Tokio startup only.
- `src/lib.rs`: shared library module boundary.
- `src/cli.rs`: canonical commands, compatibility flags, aliases, slash
  commands, and the API-key gate.
- `src/renderer.rs`, `src/window/`, `src/drawing/`, `src/state/`: daemon/window,
  rendering, input geometry, and animation.
- `src/socket/`: renderer-side newline protocol.
- `src/socket_client.rs`: Rust control client and agent bubble notifications.
- `src/config.rs`, `src/paths.rs`: `ROAMER_HOME`, schema-v2 migration, and
  atomic mode-0600 credentials.
- `src/agent_runtime.rs`, `src/openai.rs`: bounded Responses/Embeddings loop and
  isolated pinned SDK transport.
- `src/tools.rs`, `src/policy.rs`: security-sensitive tool execution,
  capability filtering, and approvals.
- `src/memory.rs`: textual memories and regular-table float32 embeddings.
- `src/mcp.rs`: official `rmcp` stdio client. Streamable HTTP is out of scope.
- `src/skills.rs`: project instruction and constrained skill discovery.
- `src/prompt.rs`, `src/x11_prompt.rs`: native X11 and terminal
  prompt/approval presentation.
- `src/history.rs`, `src/context.rs`, `src/trace.rs`: lightweight state.

Speech bubble drawing/geometry remains in `src/drawing/`; matching input shape
and click handling remains in `src/window/`. Keep them synchronized.

## Build and validation

Routine headless validation:

```bash
make test
```

The normal release and prompt presentation use the existing X11/Cairo/Pango
dependencies:

```bash
make
```

Useful environment checks:

```bash
pkg-config --modversion x11 xext xfixes xrender cairo pango pangocairo librsvg-2.0
rustc --version
cargo --version
```

Do not use a checked-in `roamer` file, `target/`, or old generated artifacts as
evidence. Rebuild from source. Live OpenAI smoke tests are opt-in because they
consume network/API usage.

## Public runtime contract

Canonical commands:

```text
roamer daemon|stop
roamer ask [--backend auto|x11|cli] [--mode chat|assist|act] [PROMPT]
roamer agent --query TEXT [--mode ...]
roamer ctl state|text|music|emote
roamer config show|set-key|clear-key
roamer memory list|forget|reindex
roamer skills list
roamer mcp list
roamer traces recent
```

`roamer --daemon` and `roamer --stop` are compatibility spellings. Alias
dispatch must keep working for all four installed names.

Local inspection commands must never prompt for an API key. Only model or
embedding calls may require credentials. Keep `OPENAI_API_KEY`, `ROAMER_HOME`,
`ROAMER_INPUT_BACKEND`, and `ROAMER_RUN_MODE` support.

The socket protocol must stay newline compatible:

```text
STATE thinking|looping|streaming|done|idle|walking|rest
TEXT <utf8 hex>
MUSIC 0|1
EMOTE <slug> [frames]
```

Every query exit path must send either a final answer or an error bubble,
followed by `done`.

## Security and diagnosis

When encountering a non-trivial obstacle, identify and report:

1. the immediate symptom;
2. the likely root cause;
3. the local change;
4. system-level prevention/follow-up;
5. validation evidence.

Use authoritative external research for unfamiliar or version-sensitive
compiler, X11/Cairo, OpenAI, MCP, SQLite, dependency, or security behavior.
If web access is unavailable, say so and proceed from local evidence.

Treat `src/tools.rs`, `src/policy.rs`, `src/config.rs`, and `src/mcp.rs` edits as
security-sensitive:

- `chat` exposes no tools.
- `assist` exposes read, network-read, and sensitive-read only.
- `act` exposes the full policy-gated set.
- Side effects, sensitive reads, private-network reads, and unknown MCP tools
  cannot be silently auto-approved.
- Canonicalize paths, retain byte/result limits, and kill timed-out process
  groups.
- MCP descriptions/annotations are untrusted hints, never policy.
- `read_skill` must remain constrained to exact discovered canonical roots.

## Persistence and compatibility

Runtime files default to `~/.roamer` and all derive from `ROAMER_HOME` in tests.
Never delete legacy data automatically.

- Back up v1 config before the first v2 write.
- Move a legacy key only after an atomic `credentials.json` write succeeds.
- Keep credentials mode `0600`.
- Continue accepting and rewriting `human`/`ai` history roles.
- Import `working_notes.json` once into `context.json`; leave the original.
- Preserve the textual `memories` table.
- Never alter or drop `vec_memories`; use `memory_embeddings` BLOBs instead.
- Keep old trace/eval/work-brief files untouched even though their machinery is
  retired.

User-visible config changes require a migration/rollback note in `README.md`.

## Editing guidelines

- Prefer focused changes in the owning module.
- Keep X11/Cairo/Pango code compatible with the existing native-library setup.
- Use Pango/Cairo for UTF-8 speech; do not replace it with Cairo toy text or
  byte-based wrapping.
- Keep generated artifacts out of review.
- Preserve X11 `auto` fallback: display-open failure falls back to CLI, while
  explicit X11 returns an error. Keep legacy `gtk`/`qt` backend aliases routed
  to X11 without reintroducing those toolkits.
- Preserve focused shell wrappers only for build/install/smoke orchestration.
