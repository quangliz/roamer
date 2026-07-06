# Roamer Harness Agent Roadmap

This document tracks the direction for evolving Roamer from a desktop pet with
an AI helper into a small work-assistant harness. The target is not a
coding-only agent. Roamer should be useful for questions, planning, lightweight
desktop help, research, and work support while keeping local actions visible and
bounded.

## Research Snapshot

The term "harness engineering" is still settling, but current agent systems
describe a similar control plane around the model:

- OpenAI Agents SDK: an agent combines model instructions, tools, and optional
  runtime behavior such as handoffs, guardrails, structured outputs, sessions,
  and tracing. The SDK track is recommended when the application owns tool
  execution, state, approvals, and orchestration.
  https://developers.openai.com/api/docs/guides/agents
- OpenAI guardrails and human review: automatic checks and human approvals
  define when a run should continue, pause, or stop; side effects like shell
  commands and edits are approval candidates.
  https://developers.openai.com/api/docs/guides/agents/guardrails-approvals
- OpenAI Agents SDK human-in-the-loop: sensitive tool calls are surfaced as
  pending interruptions, a person approves or rejects them, and the run resumes
  from stored state.
  https://openai.github.io/openai-agents-python/human_in_the_loop/
- LangGraph human-in-the-loop: policy-checked tool calls can interrupt the
  graph, save state through persistence, and resume after approve/edit/reject
  decisions.
  https://docs.langchain.com/oss/python/langchain/human-in-the-loop
- OpenAI tracing: useful traces include LLM generations, tool calls, handoffs,
  guardrails, and custom events for debugging and improvement.
  https://openai.github.io/openai-agents-python/tracing/
- OpenAI agent improvement loop: start with real traces, add feedback/evals,
  and use that evidence to propose targeted harness changes.
  https://developers.openai.com/cookbook/examples/agents_sdk/agent_improvement_loop
- Codex CLI slash commands: local commands such as `/status`, `/goal`, and
  `/compact` act as keyboard-first control surfaces for session state, task
  goals, and long-context management.
  https://developers.openai.com/codex/cli/slash-commands
- OpenAI agent evals: start with traces while debugging behavior, then add
  graders, datasets, and eval runs as the workflow matures.
  https://developers.openai.com/api/docs/guides/agent-evals
- Anthropic effective agents: the core building block is an augmented LLM with
  retrieval, tools, and memory; start simple and add agentic complexity only
  when it improves the task.
  https://www.anthropic.com/engineering/building-effective-agents
- Anthropic context engineering: effective agents use progressive disclosure,
  gathering only the context needed and adding notes or persistence when the
  run gets long.
  https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
- OpenAI Agents SDK sessions: session memory maintains conversation history
  across runs and context-management examples focus on trimming and compression
  for short-term history.
  https://openai.github.io/openai-agents-python/sessions/
- OpenAI cookbook on session memory: covers trimming and compression as
  context-management techniques for short-term memory.
  https://developers.openai.com/cookbook/examples/agents_sdk/session_memory
- LangChain memory concepts: distinguishes short-term conversation state from
  long-term semantic, episodic, and procedural memory.
  https://docs.langchain.com/oss/python/concepts/memory
- LangChain context engineering: frames agent context work as write, select,
  compress, and isolate.
  https://www.langchain.com/blog/context-engineering-for-agents
- LangGraph: a low-level runtime for long-running stateful agents, with durable
  execution, streaming, human-in-the-loop, and memory.
  https://docs.langchain.com/oss/python/langgraph/overview
- LangChain Deep Agents: describes an agent harness as a loop plus execution
  environment, context management, delegation, and steering.
  https://docs.langchain.com/oss/python/deepagents/overview
- LangChain skills: skills package reusable instructions, scripts, reference
  docs, and templates while loading only summaries at startup and details only
  when relevant.
  https://docs.langchain.com/oss/python/deepagents/skills
- Agent Skills specification: standardizes `SKILL.md` folders with frontmatter
  metadata and progressive disclosure through metadata, instructions, and
  resources.
  https://agentskills.io/specification
- MCP: a standard way for hosts to connect models to resources, prompts, and
  tools, with explicit user consent and control as trust principles.
  https://modelcontextprotocol.io/specification/2025-06-18
- MCP lifecycle and transport: stdio clients launch servers as subprocesses,
  exchange newline-delimited JSON-RPC messages, initialize first, and use
  request timeouts to avoid hung connections.
  https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle
  https://modelcontextprotocol.io/specification/2025-06-18/basic/transports
- MCP tools: clients discover tools with `tools/list` and invoke them with
  `tools/call`; tool annotations are not trusted unless the server is trusted.
  https://modelcontextprotocol.io/specification/2025-06-18/server/tools

## Local Baseline

Roamer already has several harness pieces:

- A native status surface: `STATE thinking|looping|done|idle` and speech text
  over the Unix socket.
- A LangGraph model/tool loop in `agent/agent.py`.
- Tool budgets: recursion limit, max tool rounds, and max tool calls per round.
- Long-term sqlite-vec memory.
- Desktop/local tools for shell, files, clipboard, screenshots, notifications,
  web search, and page reads.
- A smoke harness for the native loop and socket protocol.

The main gap was that the loop had little durable observability and the prompt
did not explicitly load work-context rules before acting.

## Milestones

### M0: Harness Foundation

Status: first pass implemented.

- Add per-run JSONL traces under `~/.roamer/traces`.
- Record run start/end, model calls, tool rounds, tool calls, budget skips,
  memory lookup/write, and errors.
- Load high-signal workspace context into the prompt: current cwd, git root,
  branch/status, and nearby `AGENTS.override.md` or `AGENTS.md` files.
- Add compact local tool policy hints so the model sees read-only,
  side-effecting, network, and sensitive-read boundaries before choosing tools.
- Truncate oversized tool results with an explicit notice so the model can make
  narrower follow-up calls instead of drowning in low-signal context.
- Add `--harness-status` and `harness_status` as a read-only control-plane
  snapshot for permissions, budgets, context, work state, integrations, and
  observability paths.
- Add `--harness-components`, `harness_components`, `/components`, and
  `/harness` as a read-only component inventory for the full harness-agent
  surface: loop, control plane, tools, policy, approvals, context, memory,
  skills, integrations, work state, observability, feedback, evals, and handoff.
- Add `--tool-policy`, `tool_policy_report`, `/policy`, and `/permissions` as
  a read-only permission surface for local and external tool risk classes.
- Add `--skills`, `skills_report`, and `/skills` as a read-only workflow
  catalog, mirroring Codex-style skill metadata plus progressive disclosure of
  full `SKILL.md` files.
- Add `--mcp-tools`, `/mcp`, and `/mcp-tools` as a read-only integration
  catalog, matching Codex-style MCP inspection before the model uses external
  tools.
- Add `--workspace-diff`, `workspace_diff`, and `/diff` as a read-only
  workspace review surface for git status, diff stats, tracked diff previews,
  and untracked file paths.
- Add explicit run modes: `chat` disables tool binding for pure Q&A, `assist`
  is the default work-support loop, and `act` is a tool-forward mode that still
  honors harness policy and approvals.
- Expose launcher-level control-plane shortcuts in `roamer-ask` for harness
  status, context health, and work brief without opening the query prompt or
  calling the model.
- Route prompt slash commands `/status`, `/health`, and `/work` to those same
  local control-plane actions and mirror the output to the native bubble when
  the socket is available.
- Add prompt mode directives `/chat ...`, `/assist ...`, `/act ...`, and
  `/mode <mode> ...` so a user can switch between Q&A, support, and action
  posture without reopening the launcher or changing persistent config.
- Add `--session-recap` plus `/recap` as a read-only current-state handoff that
  combines work brief, context health, recent compacted history, notes, and a
  suggested next step without calling the model.
- Add `--commands` plus `/help` and `/commands` as a local command-discovery
  surface, giving the desktop prompt a small equivalent of Codex's slash
  command popup.
- Add `--compact-history` plus `/compact` as a local context-management command
  for manually summarizing older chat turns without calling the model.
- Add `/note ...` and `--add-working-note` so the user can add short-term
  scratchpad context from the desktop prompt without creating durable memory.
- Add explicit work-state prompt commands `/goal`, `/focus`, `/task`,
  `/blocker`, `/decision`, and `/done` so the desktop prompt can steer the
  support loop without sending every state update through the model.

### M1: Central Tool Policy and Approvals

Status: first pass implemented.

- Move side-effect policy out of individual tools and into the harness.
- Classify tools as read-only, side effect, network read, sensitive read,
  variable shell execution, or unknown.
- Expose the effective classification through a local report so approval
  behavior is inspectable before the model chooses a tool.
- Require approval for side-effecting tools, sensitive reads, risky or
  unclassified shell commands, sensitive file reads, local/internal page reads,
  and unknown tools.
- Support three approval modes: `on_request`, `auto`, and `reject`.
- Surface approvals through `zenity` first, then terminal input, and fail closed
  when no interactive approval path exists.
- Mirror pending, approved, and rejected approval-required tool calls into the
  native speech bubble through the existing socket `TEXT`/`STATE` protocol.
- Follow-up: add edit/resume semantics if the native bubble grows controls.

### M2: Skills and Workflows

Status: first pass implemented.

- Add lightweight local skills for repeatable support tasks: research with
  citations, workspace briefs, debugging notes, and screen help.
- Use progressive disclosure: list only `name`, `description`, and path in
  context, then read a matching `SKILL.md` only when useful.
- Support built-in skills under `agent/skills/` and user skills under
  `~/.roamer/skills/`.
- Store reusable guidance in small files rather than expanding the global
  system prompt.
- Follow-up: add explicit skill activation traces when the model reads a skill
  file, and add optional skill resources/scripts once there is a repeated need.
- Skill activation traces are now emitted when `read_file` opens a discovered
  `SKILL.md` path.

### M3: Better Context and Memory Lifecycle

Status: first pass implemented.

- Keep short-term chat history in `~/.roamer/history.json`.
- Store durable memories in sqlite-vec with `memory_type`, `source`, and
  `deleted_at` fields.
- Default automatic writes to `memory_store_policy=salient` so not every small
  turn becomes durable memory.
- Add user-visible memory controls: `--list-memories`, `--forget-memory`, and
  agent tools `list_memories`, `remember_note`, `forget_memory`.
- Add short-term working notes in `working_notes.json` plus agent tools
  `list_working_notes`, `add_working_note`, and `clear_working_notes`.
- Expose direct user controls for short-term notes through
  `--add-working-note` and `/note ...`, keeping scratchpad context separate
  from sqlite-vec long-term memory.
- Compact old chat turns into `working_notes.json` before trimming
  `history.json`.
- Add manual compaction through `--compact-history` and `/compact`, retaining
  the newest messages in `history.json` while moving older snippets into the
  compacted conversation summary.
- Log memory lookup/write/decision events in traces.
- Follow-up: replace deterministic snippets with model-assisted summaries once
  quality can be evaluated, and add explicit skill-activation traces when a
  skill file is read.

### M4: Integrations Through MCP

Status: first stdio-adapter pass implemented.

- Treat MCP as the preferred path for external systems such as docs, issue
  trackers, calendars, and browser automation.
- Keep local file/shell tools available, but prefer scoped MCP tools when they
  provide clearer schemas and permissions.
- Store MCP tool policy metadata alongside local tool policy metadata.
- Add `external_tool_policies` so MCP-style or connector tools can declare
  `read`, `side_effect`, `network_read`, `sensitive_read`, `variable`, or
  `unknown` risk classes in config.
- Invalid external risk classes fail closed as `unknown`, preserving approval
  behavior before a full MCP client is added.
- Add a minimal stdio MCP adapter that performs `initialize`,
  `notifications/initialized`, `tools/list`, and `tools/call` with request
  timeouts.
- Expose configured MCP servers through `list_mcp_tools` and `call_mcp_tool`;
  `call_mcp_tool` is policy-gated by `mcp_servers` and
  `external_tool_policies`.
- Add run-start MCP catalog discovery so enabled server/tool schemas are added
  to the harness context and traced as `mcp_catalog_collected`.
- Expose MCP tool listing directly through `--mcp-tools`, `/mcp`, and
  `/mcp-tools` so users can inspect configured integrations without invoking
  the model.
- Keep execution behind `call_mcp_tool` for now so dynamic schemas do not bypass
  approval and policy checks.
- Follow-up: add Streamable HTTP/OAuth support and richer direct tool binding
  once concrete integrations are selected and schema conversion can be tested.

### M5: Evaluations and Retrospectives

Status: first trace-eval pass implemented.

- Add replayable trace fixtures for common requests.
- Build checks for loop budget exhaustion, missing final response, unsafe tool
  requests, and malformed Markdown-to-bubble output.
- Add a retrospective command that summarizes recurring failure modes and
  proposes small updates to config, skills, or `AGENTS.md`.
- Add offline trace reports through `agent/trace_eval.py` and
  `python3 agent/agent.py --trace-report <trace.jsonl>`.
- Add recent trace summaries through `--recent-traces`, `recent_traces`,
  `/traces`, and `/runs` so users can inspect the latest run health before
  opening individual trace files.
- Add offline trace retrospectives through
  `python3 agent/agent.py --trace-retrospective [trace.jsonl ...]`.
- Add local human feedback labels through
  `python3 agent/agent.py --trace-feedback <trace.jsonl> --feedback-rating pass|fail`.
- Add latest-trace feedback through `--feedback-latest`, `/good`, `/bad`, and
  `/feedback pass|fail` so users can label a run without copying trace paths.
- Export labeled traces to JSONL fixtures through
  `python3 agent/agent.py --export-eval-fixtures [trace.jsonl ...]`.
- Dry-run replay exported fixtures through
  `python3 agent/agent.py --replay-eval-fixtures [eval_fixtures.jsonl]`.
- Generate reviewed-change handoffs through
  `python3 agent/agent.py --harness-handoff [trace.jsonl ...]`.
- Add fixture-style regression checks in `scripts/check_trace_eval.py` for loop
  exhaustion, missing final response, unsafe policy decisions, rejected tool
  execution, malformed trace JSON, raw Markdown table separators, and invalid
  eval fixtures.
- Retrospectives aggregate recurring issues into proposed config, skill, or
  project-guidance follow-ups.
- Handoffs combine trace evidence, human feedback, fixture readiness, ranked
  harness changes, and validation commands into `harness_handoff.md`.
- Follow-up: extend replay from structural dry-run into model/tool replay and
  model-scored evals once enough real traces exist to justify a less
  deterministic evaluator.

### M6: Structured Work State

Status: first work-brief pass implemented.

- Treat Q&A and work support as an ongoing work stream, not only isolated
  prompt/response turns.
- Add a structured work brief inside `working_notes.json` with focus, tasks,
  blockers, decisions, and links.
- Include the work brief in prompt context before compacted conversation
  summaries so current intent stays visible even after history trimming.
- Add a work-support loop to the harness prompt: use brief and health warnings
  as state, keep ongoing work oriented around focus/blockers/next actions, and
  draft reviewed updates instead of silently changing state.
- Expose offline CLI controls:
  `--work-brief`, `--set-work-focus`, `--add-work-task`,
  `--complete-work-task`, `--add-work-blocker`, `--add-work-decision`,
  `--add-work-link`, `--propose-work-brief`, `--apply-work-brief-proposal`,
  `--context-health`, `--harness-status`, and `--clear-work-brief`.
- Expose matching agent tools: `list_work_brief`, `set_work_focus`,
  `add_work_task`, `complete_work_task`, `add_work_blocker`,
  `add_work_decision`, `add_work_link`, `propose_work_brief_update`, and
  `apply_work_brief_proposal`, `context_health_check`, `harness_status`, and
  `clear_work_brief`.
- Keep work-brief mutations policy-gated as side effects while reads remain
  ordinary local reads.
- Draft reviewed update proposals from text or recent history before applying
  changes to the work brief.
- Automatically write a reviewed proposal after a normal run when the turn
  contains structured work markers, while skipping plain Q&A to avoid noisy
  artifacts.
- Store a structured proposal JSON sidecar and apply it only through an explicit
  CLI/tool action, preserving the human-in-the-loop review boundary.
- Reject stale proposal applies when the work brief changed after proposal
  creation, with an explicit force flag for intentional overrides.
- Add deterministic context health checks for missing focus, too many open
  tasks, open blockers, stale context, and scratchpad/history capacity.
- Inject context-health warnings into the run prompt only when issues are
  present, and trace the status as `context_health_collected`.
- Add `session_recap` and `--session-recap` as a compact, deterministic
  read-only handoff for resuming or shifting work streams.
- Map launcher `/goal ...` and related prompt commands to structured work brief
  mutations, keeping the user-visible control surface close to Codex-style
  session steering while preserving Roamer's explicit state model.
- Follow-up: add model-assisted brief refresh after turns, using the proposal
  boundary and trace fixtures to evaluate whether summaries preserve the user's
  real intent.

## Design Principles

- Roamer is a companion surface first. The harness should make work feel
  supported, not turn every question into an autonomous project.
- Prefer small, inspectable Python modules over a large framework jump until
  the local requirements are clearer.
- Side effects must be visible and bounded.
- Context is finite. Load durable guidance first, inspect additional context
  progressively, and truncate or offload bulky tool results.
- The trace should explain the run without becoming a second source of truth.
