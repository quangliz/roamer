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
- OpenAI tracing: useful traces include LLM generations, tool calls, handoffs,
  guardrails, and custom events for debugging and improvement.
  https://openai.github.io/openai-agents-python/tracing/
- Anthropic effective agents: the core building block is an augmented LLM with
  retrieval, tools, and memory; start simple and add agentic complexity only
  when it improves the task.
  https://www.anthropic.com/engineering/building-effective-agents
- Anthropic context engineering: effective agents use progressive disclosure,
  gathering only the context needed and adding notes or persistence when the
  run gets long.
  https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
- LangGraph: a low-level runtime for long-running stateful agents, with durable
  execution, streaming, human-in-the-loop, and memory.
  https://docs.langchain.com/oss/python/langgraph/overview
- LangChain Deep Agents: describes an agent harness as a loop plus execution
  environment, context management, delegation, and steering.
  https://docs.langchain.com/oss/python/deepagents/overview
- MCP: a standard way for hosts to connect models to resources, prompts, and
  tools, with explicit user consent and control as trust principles.
  https://modelcontextprotocol.io/specification/2025-06-18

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

### M1: Central Tool Policy and Approvals

Status: first pass implemented.

- Move side-effect policy out of individual tools and into the harness.
- Classify tools as read-only, side effect, network read, sensitive read,
  variable shell execution, or unknown.
- Require approval for side-effecting tools, sensitive reads, risky or
  unclassified shell commands, sensitive file reads, local/internal page reads,
  and unknown tools.
- Support three approval modes: `on_request`, `auto`, and `reject`.
- Surface approvals through `zenity` first, then terminal input, and fail closed
  when no interactive approval path exists.
- Follow-up: add socket-level approval messages and edit/resume semantics if the
  native bubble grows controls.

### M2: Skills and Workflows

- Add lightweight local skills for repeatable support tasks such as "summarize
  current repo", "prepare a debugging note", "research with citations", and
  "explain active window".
- Use progressive disclosure: list skill metadata in context, load full skill
  instructions only when selected.
- Store user-approved reusable guidance in small files rather than expanding
  the global system prompt.

### M3: Better Context and Memory Lifecycle

- Separate conversation history, working notes, and durable memories.
- Add compaction for long sessions before context rot appears.
- Log what memory was read and written in traces.
- Add a user-visible way to inspect or forget memories.

### M4: Integrations Through MCP

- Treat MCP as the preferred path for external systems such as docs, issue
  trackers, calendars, and browser automation.
- Keep local file/shell tools available, but prefer scoped MCP tools when they
  provide clearer schemas and permissions.
- Store MCP tool policy metadata alongside local tool policy metadata.

### M5: Evaluations and Retrospectives

- Add replayable trace fixtures for common requests.
- Build checks for loop budget exhaustion, missing final response, unsafe tool
  requests, and malformed Markdown-to-bubble output.
- Add a retrospective command that summarizes recurring failure modes and
  proposes small updates to config, skills, or `AGENTS.md`.

## Design Principles

- Roamer is a companion surface first. The harness should make work feel
  supported, not turn every question into an autonomous project.
- Prefer small, inspectable Python modules over a large framework jump until
  the local requirements are clearer.
- Side effects must be visible and bounded.
- Context is finite. Load durable guidance first, inspect additional context
  progressively, and truncate or offload bulky tool results.
- The trace should explain the run without becoming a second source of truth.
