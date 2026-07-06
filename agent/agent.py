import sys
import os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import argparse
import json
import re
import subprocess
import time
import unicodedata
import atexit
from typing import Annotated, TypedDict

from config import load_config, get_api_key, SOCKET_PATH
from harness import (
    HarnessSettings,
    RunTracer,
    build_harness_context,
    evaluate_tool_call,
    format_run_mode_context,
    format_tool_approval_bubble,
    normalize_run_mode,
    preview_text,
    request_tool_approval,
    skill_metadata_for_path,
    truncate_tool_result,
)
from context_state import (
    add_working_note,
    add_work_item,
    apply_work_brief_proposal,
    append_history_summary,
    clear_work_brief,
    clear_working_notes,
    evaluate_context_health,
    format_context_health_report,
    format_context_state_for_prompt,
    format_session_recap,
    format_work_brief,
    format_work_brief_proposal,
    format_working_notes,
    load_work_brief_proposal,
    propose_work_brief_updates,
    set_work_focus,
    update_work_item,
    work_brief_proposal_has_updates,
    write_work_brief_proposal_files,
)
from trace_eval import (
    append_trace_feedback,
    append_latest_trace_feedback,
    discover_trace_paths,
    evaluate_trace_events,
    evaluate_trace_paths,
    export_feedback_fixtures,
    format_harness_handoff,
    format_recent_trace_summary,
    format_replay_report,
    format_retrospective_report,
    load_eval_fixtures,
    load_trace_feedback,
    replay_eval_fixtures,
    format_trace_report,
    load_trace,
)
from mcp_client import list_mcp_tools_from_config
from status_report import (
    format_harness_status,
    format_harness_components_report,
    format_skills_report,
    format_tool_policy_report,
    format_workspace_diff_report,
)
import socket

_roamer_socket: socket.socket | None = None


def _close_roamer_socket():
    global _roamer_socket
    if _roamer_socket is not None:
        try:
            _roamer_socket.close()
        except OSError:
            pass
        _roamer_socket = None


atexit.register(_close_roamer_socket)


def load_memory_runtime():
    try:
        from memory import (
            init_db,
            add_memory,
            forget_memory,
            format_memory_list,
            list_memories,
            query_memory,
            should_store_memory,
        )
    except ModuleNotFoundError as e:
        raise RuntimeError(
            "Memory commands require the Python agent dependencies. "
            "Run them with the Roamer venv or install agent/requirements.txt."
        ) from e
    return {
        "init_db": init_db,
        "add_memory": add_memory,
        "forget_memory": forget_memory,
        "format_memory_list": format_memory_list,
        "list_memories": list_memories,
        "query_memory": query_memory,
        "should_store_memory": should_store_memory,
    }


def load_agent_runtime():
    try:
        from openai import OpenAI
        from langgraph.errors import GraphRecursionError
        from langgraph.graph import END, StateGraph
        from langgraph.graph.message import add_messages
        from langchain_openai import ChatOpenAI
        from langchain_core.messages import AIMessage, HumanMessage, SystemMessage, ToolMessage
        from mcp_client import discover_mcp_tool_catalog, format_mcp_tool_catalog
        from tools import ALL_TOOLS
    except ModuleNotFoundError as e:
        raise RuntimeError(
            "Agent queries require the Python agent dependencies. "
            "Run with ~/.roamer/venv/bin/python, venv/bin/python, or install agent/requirements.txt."
        ) from e
    return {
        "OpenAI": OpenAI,
        "GraphRecursionError": GraphRecursionError,
        "StateGraph": StateGraph,
        "END": END,
        "add_messages": add_messages,
        "ChatOpenAI": ChatOpenAI,
        "AIMessage": AIMessage,
        "HumanMessage": HumanMessage,
        "SystemMessage": SystemMessage,
        "ToolMessage": ToolMessage,
        "ALL_TOOLS": ALL_TOOLS,
        "discover_mcp_tool_catalog": discover_mcp_tool_catalog,
        "format_mcp_tool_catalog": format_mcp_tool_catalog,
        **load_memory_runtime(),
    }

# Send state signals to the native roamer Unix socket. Keep one connection open so
# rapid STATE/TEXT updates preserve order during streaming.
def send_roamer_lines(lines: list[str]):
    global _roamer_socket
    payload = "".join(f"{line}\n" for line in lines).encode("utf-8")
    for _ in range(2):
        try:
            if _roamer_socket is None:
                _roamer_socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                _roamer_socket.connect(SOCKET_PATH)
            _roamer_socket.sendall(payload)
            return
        except OSError:
            _close_roamer_socket()
    pass

def send_roamer_state(state: str):
    send_roamer_lines([f"STATE {state}"])

def send_roamer_text(text: str):
    hex_text = text.encode("utf-8").hex()
    send_roamer_lines([f"TEXT {hex_text}"])

def send_roamer_text_and_state(text: str, state: str):
    hex_text = text.encode("utf-8").hex()
    send_roamer_lines([f"TEXT {hex_text}", f"STATE {state}"])

def maybe_send_approval_bubble(decision, status: str, source: str = "", settings=None, tracer=None):
    if not getattr(settings, "approval_bubble_updates", True):
        return
    if not getattr(decision, "requires_approval", False):
        return
    text = format_tool_approval_bubble(decision, status, source=source)
    display_text = markdown_to_display_text(text)
    send_roamer_text_and_state(display_text, "looping")
    if tracer is not None:
        tracer.emit(
            "approval_bubble_update",
            name=decision.tool_name,
            status=status,
            source=source,
            chars=len(display_text),
        )

HISTORY_PATH = os.path.expanduser("~/.roamer/history.json")

def load_history(max_messages: int = 16, human_message_cls=None, ai_message_cls=None) -> list:
    if human_message_cls is None or ai_message_cls is None:
        runtime = load_agent_runtime()
        human_message_cls = runtime["HumanMessage"]
        ai_message_cls = runtime["AIMessage"]
    if os.path.exists(HISTORY_PATH):
        try:
            with open(HISTORY_PATH, "r") as f:
                data = json.load(f)
                messages = []
                for msg in data:
                    role = msg.get("role")
                    content = msg.get("content")
                    if role == "human":
                        text = content_to_text(content).strip()
                        if text:
                            messages.append(human_message_cls(content=text))
                    elif role == "ai":
                        text = content_to_text(content).strip()
                        if text and not msg.get("tool_calls"):
                            messages.append(ai_message_cls(content=text))
                return messages[-max_messages:]
        except Exception:
            pass
    return []

def save_history(
    messages: list,
    max_messages: int = 16,
    summary_max_entries: int = 12,
    human_message_cls=None,
    ai_message_cls=None,
):
    if human_message_cls is None or ai_message_cls is None:
        runtime = load_agent_runtime()
        human_message_cls = runtime["HumanMessage"]
        ai_message_cls = runtime["AIMessage"]
    # Persist only user/assistant text. Tool-call protocol messages are valid
    # only inside one model turn and become invalid if replayed after truncation.
    data = []
    for msg in messages:
        if isinstance(msg, human_message_cls):
            text = content_to_text(msg.content).strip()
            if text:
                data.append({"role": "human", "content": text})
        elif isinstance(msg, ai_message_cls):
            text = content_to_text(msg.content).strip()
            if text and not getattr(msg, "tool_calls", None):
                data.append({"role": "ai", "content": text})
    if len(data) > max_messages:
        append_history_summary(data[:-max_messages], max_entries=summary_max_entries)
        data = data[-max_messages:]
    try:
        os.makedirs(os.path.dirname(HISTORY_PATH), exist_ok=True)
        with open(HISTORY_PATH, "w") as f:
            json.dump(data, f, indent=2)
    except Exception:
        pass

def config_int(config: dict, key: str, default: int) -> int:
    try:
        value = int(config.get(key, default))
        return value if value > 0 else default
    except (TypeError, ValueError):
        return default

def config_float(config: dict, key: str, default: float) -> float:
    try:
        value = float(config.get(key, default))
        return value if value > 0 else default
    except (TypeError, ValueError):
        return default

def config_bool(config: dict, key: str, default: bool) -> bool:
    value = config.get(key, default)
    if isinstance(value, bool):
        return value
    if isinstance(value, str):
        return value.strip().lower() in ("1", "true", "yes", "on")
    return bool(value)

def content_to_text(content) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        parts = []
        for item in content:
            if isinstance(item, dict) and "text" in item:
                parts.append(str(item["text"]))
            else:
                parts.append(str(item))
        return "".join(parts)
    return "" if content is None else str(content)


def load_history_records(max_records: int = 8) -> list[dict]:
    if not os.path.exists(HISTORY_PATH):
        return []
    try:
        with open(HISTORY_PATH, "r", encoding="utf-8") as f:
            data = json.load(f)
    except Exception:
        return []
    if not isinstance(data, list):
        return []
    records = []
    for item in data[-max(1, int(max_records)) :]:
        if not isinstance(item, dict):
            continue
        role = str(item.get("role", "message"))
        text = content_to_text(item.get("content", "")).strip()
        if text:
            records.append({"role": role, "content": text})
    return records


def format_history_records_for_proposal(records: list[dict]) -> str:
    return "\n".join(f"{item.get('role', 'message')}: {item.get('content', '')}" for item in records)


def compact_history(keep_messages: int = 4, summary_max_entries: int = 12) -> dict:
    keep_messages = max(0, int(keep_messages))
    summary_max_entries = max(1, int(summary_max_entries))
    if not os.path.exists(HISTORY_PATH):
        return {
            "history_path": HISTORY_PATH,
            "before": 0,
            "after": 0,
            "compacted": 0,
            "summary_entries": 0,
        }
    try:
        with open(HISTORY_PATH, "r", encoding="utf-8") as f:
            data = json.load(f)
    except Exception as e:
        raise ValueError(f"could not read history: {e}") from e
    if not isinstance(data, list):
        raise ValueError("history file must contain a JSON list")

    before = len(data)
    split_at = max(0, before - keep_messages)
    compacted = data[:split_at]
    retained = data[split_at:]
    records = []
    for item in compacted:
        if not isinstance(item, dict):
            continue
        role = str(item.get("role") or "message")
        text = content_to_text(item.get("content", "")).strip()
        if text:
            records.append({"role": role, "content": text})

    summary_entries = append_history_summary(records, max_entries=summary_max_entries)
    os.makedirs(os.path.dirname(HISTORY_PATH), exist_ok=True)
    with open(HISTORY_PATH, "w", encoding="utf-8") as f:
        json.dump(retained, f, indent=2, ensure_ascii=False)
    return {
        "history_path": HISTORY_PATH,
        "before": before,
        "after": len(retained),
        "compacted": len(compacted),
        "summary_entries": summary_entries,
    }


def format_compact_history_report(result: dict) -> str:
    lines = [
        "# Roamer Context Compact",
        "",
        f"- History path: {result.get('history_path', HISTORY_PATH)}",
        f"- Messages before: {result.get('before', 0)}",
        f"- Messages retained: {result.get('after', 0)}",
        f"- Messages compacted: {result.get('compacted', 0)}",
        f"- Summary entries added: {result.get('summary_entries', 0)}",
        "",
        "Older message snippets now live in the compacted conversation summary inside working_notes.json.",
        "This command is local and does not call the model.",
    ]
    return "\n".join(lines)


def maybe_write_turn_work_brief_proposal(config: dict, query: str, final_response: str, tracer=None) -> str:
    if not config_bool(config, "work_brief_auto_proposal_enabled", True):
        if tracer:
            tracer.emit("work_brief_proposal_skipped", reason="disabled")
        return ""

    source_text = "\n".join([
        "User query:",
        query,
        "",
        "Assistant response:",
        final_response,
    ])
    current_brief = format_work_brief()
    proposal_data = propose_work_brief_updates(source_text, current_brief=current_brief, infer_focus=False)
    if not work_brief_proposal_has_updates(proposal_data):
        if tracer:
            tracer.emit("work_brief_proposal_skipped", reason="no_structured_updates")
        return ""

    output_path = config.get("work_brief_proposal_path", "~/.roamer/work_brief_proposal.md")
    json_output_path = config.get("work_brief_proposal_json_path", "~/.roamer/work_brief_proposal.json")
    result = write_work_brief_proposal_files(
        output_path,
        json_output_path,
        source_text,
        current_brief=current_brief,
        infer_focus=False,
    )
    if tracer:
        tracer.emit(
            "work_brief_proposal_written",
            path=result["markdown_path"],
            json_path=result["json_path"],
        )
    return result["markdown_path"]

def strip_inline_markdown(text: str) -> str:
    text = re.sub(r"`([^`]+)`", r"\1", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"\1", text)
    text = re.sub(r"__([^_]+)__", r"\1", text)
    text = re.sub(r"~~([^~]+)~~", r"\1", text)
    text = re.sub(r"(?<!\*)\*([^*\n]+)\*(?!\*)", r"\1", text)
    text = re.sub(r"(?<!_)_([^_\n]+)_(?!_)", r"\1", text)
    return text

def display_width(text: str) -> int:
    width = 0
    for ch in text:
        if unicodedata.combining(ch):
            continue
        width += 2 if unicodedata.east_asian_width(ch) in ("F", "W") else 1
    return width

def fit_display_width(text: str, width: int) -> str:
    if display_width(text) <= width:
        return text
    if width <= 1:
        return text[:width]
    out = []
    used = 0
    for ch in text:
        char_w = 2 if ord(ch) >= 0x1100 else 1
        if used + char_w > width - 1:
            break
        out.append(ch)
        used += char_w
    return "".join(out) + "…"

def pad_display_width(text: str, width: int) -> str:
    return text + (" " * max(0, width - display_width(text)))

def is_markdown_table_separator(line: str) -> bool:
    stripped = line.strip()
    return bool(re.match(r"^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?$", stripped))

def parse_markdown_table_row(line: str):
    stripped = line.strip()
    if "|" not in stripped:
        return None
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    cells = [strip_inline_markdown(cell.strip()) for cell in stripped.split("|")]
    if len(cells) < 2:
        return None
    return cells

def format_markdown_table(rows: list[list[str]]) -> list[str]:
    if not rows:
        return []
    col_count = max(len(row) for row in rows)
    normalized = [row + [""] * (col_count - len(row)) for row in rows]
    max_total_width = 88
    min_col_width = 8
    widths = []
    for idx in range(col_count):
        widths.append(max(min_col_width, max(display_width(row[idx]) for row in normalized)))

    available = max_total_width - ((3 * col_count) + 1)
    if available < col_count * min_col_width:
        available = col_count * min_col_width
    while sum(widths) > available:
        largest = max(range(col_count), key=lambda i: widths[i])
        if widths[largest] <= min_col_width:
            break
        widths[largest] -= 1

    def border(left: str, middle: str, right: str) -> str:
        return left + middle.join("─" * (width + 2) for width in widths) + right

    def row_line(row: list[str]) -> str:
        cells = []
        for idx in range(col_count):
            cell = fit_display_width(row[idx].strip(), widths[idx])
            cells.append(" " + pad_display_width(cell, widths[idx]) + " ")
        return "│" + "│".join(cells) + "│"

    formatted = [border("┌", "┬", "┐")]
    for row in normalized:
        formatted.append(row_line(row))
        if row is normalized[0] and len(normalized) > 1:
            formatted.append(border("├", "┼", "┤"))
    formatted.append(border("└", "┴", "┘"))
    return formatted

def markdown_to_display_text(text: str) -> str:
    """Convert common Markdown into readable plain text for the tiny bubble UI."""
    text = content_to_text(text)
    text = text.replace("\r\n", "\n").replace("\r", "\n")

    # Code fences keep their contents but drop Markdown fence syntax.
    text = re.sub(r"```[^\n`]*\n?", "", text)
    text = text.replace("```", "")

    # Links/images: keep visible text, include URL only when it adds information.
    text = re.sub(r"!\[([^\]]*)\]\(([^)]+)\)", r"\1", text)

    def replace_link(match):
        label = match.group(1).strip()
        url = match.group(2).strip()
        return label if not url or label == url else f"{label} ({url})"

    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", replace_link, text)

    text = strip_inline_markdown(text)

    lines = []
    raw_lines = text.split("\n")
    idx = 0
    while idx < len(raw_lines):
        table_rows = []
        start_idx = idx
        while idx < len(raw_lines):
            raw_table_line = raw_lines[idx]
            if is_markdown_table_separator(raw_table_line):
                idx += 1
                continue
            row = parse_markdown_table_row(raw_table_line)
            if row is None:
                break
            table_rows.append(row)
            idx += 1

        if table_rows and idx > start_idx:
            lines.extend(format_markdown_table(table_rows))
            continue

        raw_line = raw_lines[idx]
        idx += 1
        line = raw_line.rstrip()
        if re.match(r"^\s{0,3}([-*_])(\s*\1){2,}\s*$", line):
            continue
        line = re.sub(r"^\s{0,3}#{1,6}\s+", "", line)
        line = re.sub(r"^\s{0,3}>\s?", "", line)
        line = re.sub(r"^(\s*)[-*+]\s+\[[ xX]\]\s+", r"\1- ", line)
        line = re.sub(r"^(\s*)[-*+]\s+", r"\1- ", line)
        lines.append(line)

    text = "\n".join(lines)
    text = re.sub(r"\n{3,}", "\n\n", text)
    return text.strip()

def run_agent(query: str, run_mode: str | None = None):
    try:
        runtime = load_agent_runtime()
    except RuntimeError as e:
        print(f"Error: {e}")
        send_roamer_state("idle")
        sys.exit(1)

    OpenAI = runtime["OpenAI"]
    GraphRecursionError = runtime["GraphRecursionError"]
    StateGraph = runtime["StateGraph"]
    END = runtime["END"]
    add_messages = runtime["add_messages"]
    ChatOpenAI = runtime["ChatOpenAI"]
    AIMessage = runtime["AIMessage"]
    HumanMessage = runtime["HumanMessage"]
    SystemMessage = runtime["SystemMessage"]
    ToolMessage = runtime["ToolMessage"]
    ALL_TOOLS = runtime["ALL_TOOLS"]
    discover_mcp_tool_catalog = runtime["discover_mcp_tool_catalog"]
    format_mcp_tool_catalog = runtime["format_mcp_tool_catalog"]
    init_db = runtime["init_db"]
    add_memory = runtime["add_memory"]
    query_memory = runtime["query_memory"]
    should_store_memory = runtime["should_store_memory"]
    tool_map = {tool.name: tool for tool in ALL_TOOLS}

    class AgentState(TypedDict):
        messages: Annotated[list, add_messages]

    config = load_config()
    active_run_mode = normalize_run_mode(run_mode or config.get("default_run_mode", "assist"))
    harness_settings = HarnessSettings.from_config(config)
    tracer = RunTracer(harness_settings)
    tracer.emit("run_start", query=query, cwd=os.getcwd(), model=config.get("model"), run_mode=active_run_mode)
    if tracer.path:
        print(f"🐾 Harness trace: {tracer.path}")

    api_key = get_api_key(config)
    request_timeout = config_float(config, "request_timeout_seconds", 30.0)
    max_retries = config_int(config, "max_retries", 1)
    graph_recursion_limit = config_int(config, "graph_recursion_limit", 8)
    max_tool_rounds = config_int(config, "max_tool_rounds", 3)
    max_tool_calls_per_round = config_int(config, "max_tool_calls_per_round", 4)
    history_max_messages = config_int(config, "history_max_messages", 16)
    history_summary_max_entries = config_int(config, "history_summary_max_entries", 12)
    stream_bubble_updates = config_bool(config, "stream_bubble_updates", True)
    memory_store_policy = str(config.get("memory_store_policy", "salient"))
    
    if not api_key:
        print("Error: OpenAI API key not found. Please set OPENAI_API_KEY environment variable or save it in ~/.roamer/config.json")
        tracer.emit("run_error", error="missing_openai_api_key")
        send_roamer_state("idle")
        sys.exit(1)
        
    # Init SQLite memory database
    init_db()
    
    # Init clients
    client = OpenAI(
        api_key=api_key,
        timeout=request_timeout,
        max_retries=max_retries,
    )
    model = ChatOpenAI(
        model=config["model"],
        api_key=api_key,
        timeout=request_timeout,
        max_retries=max_retries,
        max_completion_tokens=config_int(config, "max_tokens", 1000),
        stream_chunk_timeout=request_timeout,
        streaming=True,
    )
    
    # Chat mode is a true no-tool Q&A mode; assist/act still pass through policy.
    model_with_tools = model if active_run_mode == "chat" else model.bind_tools(ALL_TOOLS)
    
    # 1. Fetch relevant memories from sqlite-vec
    memories = []
    if config.get("memory_enabled", True):
        try:
            tracer.emit("memory_lookup_start")
            memories = query_memory(client, query, limit=3)
            tracer.emit("memory_lookup_end", count=len(memories))
        except Exception as e:
            print(f"🐾 Memory lookup skipped: {e}")
            tracer.emit("memory_lookup_error", error=str(e))
    memory_context = ""
    if memories:
        memory_context = "\n\nRelevant past memories:\n" + "\n".join(
            f"- [{m['timestamp']}] ({m.get('memory_type', 'memory')}) {m['content']}" for m in memories
        )

    working_context = format_context_state_for_prompt()
    tracer.emit(
        "working_context_collected",
        enabled=bool(working_context),
        chars=len(working_context),
    )
    context_health = evaluate_context_health()
    context_health_context = ""
    context_health_issues = context_health.get("issues", [])
    if config_bool(config, "context_health_in_prompt", True) and context_health_issues:
        context_health_context = (
            "Context health report:\n"
            + format_context_health_report(context_health)
            + "\nUse these warnings to decide whether to ask a clarifying question, resolve a blocker, or refresh the work brief before continuing."
        )
    tracer.emit(
        "context_health_collected",
        status=context_health.get("status", "pass"),
        issue_count=len(context_health_issues),
        chars=len(context_health_context),
    )

    mcp_context = ""
    if config_bool(config, "mcp_catalog_enabled", True) and config.get("mcp_servers"):
        schema_max_chars = config_int(config, "mcp_tool_schema_max_chars", 1000)
        catalog_max_chars = config_int(config, "mcp_catalog_max_chars", 6000)
        try:
            mcp_catalog = discover_mcp_tool_catalog(config, schema_max_chars=schema_max_chars)
            mcp_context = format_mcp_tool_catalog(mcp_catalog, max_chars=catalog_max_chars)
            tracer.emit(
                "mcp_catalog_collected",
                server_count=len(mcp_catalog),
                tool_count=sum(len(server.get("tools", [])) for server in mcp_catalog),
                error_count=sum(1 for server in mcp_catalog if server.get("error")),
                chars=len(mcp_context),
            )
        except Exception as e:
            tracer.emit("mcp_catalog_error", error=str(e))
        
    # 2. Setup system prompt
    harness_context = build_harness_context(harness_settings)
    tracer.emit(
        "harness_context_collected",
        enabled=bool(harness_context),
        chars=len(harness_context),
    )
    prompt_parts = [
        config["system_prompt"],
        format_run_mode_context(active_run_mode),
        harness_context,
        working_context,
        context_health_context,
        mcp_context,
        memory_context,
    ]
    system_prompt = "\n\n".join(part.strip() for part in prompt_parts if part and part.strip())
    
    # 3. Define LangGraph nodes
    tool_round_counter = {"count": 0}
    streamed_state = {"sent": False, "started_at": 0.0}
    streamed_bubble_update = {"sent": False}

    def call_model(state: AgentState):
        send_roamer_state("thinking")
        messages = state["messages"]
        
        # Prepend system prompt fresh (removing any old SystemMessages)
        clean_messages = [m for m in messages if not isinstance(m, SystemMessage)]
        messages = [SystemMessage(content=system_prompt)] + clean_messages
        tracer.emit(
            "model_call_start",
            message_count=len(messages),
            tool_count=0 if active_run_mode == "chat" else len(ALL_TOOLS),
            run_mode=active_run_mode,
        )
        started = time.monotonic()
        response = None
        try:
            first_chunk = True
            last_bubble_update_at = 0.0
            last_bubble_text = ""
            for chunk in model_with_tools.stream(messages):
                if response is None:
                    response = chunk
                else:
                    response += chunk
                    
                if chunk.content:
                    if first_chunk:
                        send_roamer_state("streaming")
                        streamed_state["sent"] = True
                        streamed_state["started_at"] = time.monotonic()
                        first_chunk = False
                    partial_text = content_to_text(response.content)
                    if stream_bubble_updates:
                        display_text = markdown_to_display_text(partial_text)
                        now = time.monotonic()
                        if display_text and (
                            now - last_bubble_update_at >= 0.03 or
                            len(display_text) - len(last_bubble_text) >= 20
                        ):
                            send_roamer_text(display_text)
                            streamed_bubble_update["sent"] = True
                            last_bubble_update_at = now
                            last_bubble_text = display_text
                    print(content_to_text(chunk.content), end="", flush=True)
        except Exception as e:
            tracer.emit("model_call_error", error=str(e))
            raise
                
        if response and content_to_text(response.content):
            if stream_bubble_updates:
                display_text = markdown_to_display_text(content_to_text(response.content))
                if display_text and display_text != last_bubble_text:
                    send_roamer_text(display_text)
                    streamed_bubble_update["sent"] = True
            print() # Print final newline

        if response is None:
            response = AIMessage(content="")

        tracer.emit(
            "model_call_end",
            duration_ms=int((time.monotonic() - started) * 1000),
            output_chars=len(content_to_text(response.content)),
            tool_calls=len(getattr(response, "tool_calls", None) or []),
        )
            
        return {"messages": [response]}
        
    def execute_tools(state: AgentState):
        send_roamer_state("looping")
        tool_round_counter["count"] += 1
        last_message = state["messages"][-1]
        tool_calls = getattr(last_message, "tool_calls", None) or []
        tool_messages = []
        tracer.emit(
            "tool_round_start",
            round=tool_round_counter["count"],
            call_count=len(tool_calls),
        )

        if tool_round_counter["count"] > max_tool_rounds:
            tracer.emit(
                "tool_budget_exhausted",
                round=tool_round_counter["count"],
                max_tool_rounds=max_tool_rounds,
            )
            for tool_call in tool_calls:
                tool_messages.append(
                    ToolMessage(
                        content="Tool loop budget exhausted. Stop calling tools and answer the user with what is known.",
                        tool_call_id=tool_call["id"],
                        name=tool_call["name"]
                    )
                )
            return {"messages": tool_messages}
        
        for index, tool_call in enumerate(tool_calls):
            tool_name = tool_call["name"]
            tool_args = tool_call["args"]
            if index >= max_tool_calls_per_round:
                tracer.emit(
                    "tool_call_skipped",
                    name=tool_name,
                    reason="per_round_budget",
                    max_tool_calls_per_round=max_tool_calls_per_round,
                )
                tool_messages.append(
                    ToolMessage(
                        content="Tool call skipped because the per-round tool budget was reached.",
                        tool_call_id=tool_call["id"],
                        name=tool_name
                    )
                )
                continue

            tool = tool_map.get(tool_name)
            if tool is None:
                tracer.emit("tool_call_error", name=tool_name, error="unknown_tool")
                tool_messages.append(
                    ToolMessage(
                        content=f"Error: Unknown tool requested by model: {tool_name}",
                        tool_call_id=tool_call["id"],
                        name=tool_name
                    )
                )
                continue
            
            # Inject OpenAI client for screenshot analysis if requested
            if tool_name == "capture_and_analyze_screen":
                tool_args = {"client_ref": client}
            elif tool_name == "remember_note":
                tool_args = dict(tool_args)
                tool_args["client_ref"] = client
                
            print(f"🐾 Tool Call: {tool_name}({tool_args})")
            policy_decision = evaluate_tool_call(tool_name, tool_call["args"], harness_settings)
            tracer.emit("tool_policy_decision", **policy_decision.as_dict())
            maybe_send_approval_bubble(
                policy_decision,
                "pending",
                settings=harness_settings,
                tracer=tracer,
            )
            approved, approval_source = request_tool_approval(
                policy_decision,
                tool_call["args"],
                harness_settings,
            )
            tracer.emit(
                "tool_approval_result",
                name=tool_name,
                approved=approved,
                source=approval_source,
            )
            if not approved:
                maybe_send_approval_bubble(
                    policy_decision,
                    "rejected",
                    source=approval_source,
                    settings=harness_settings,
                    tracer=tracer,
                )
                result_text = (
                    "Tool call rejected by Roamer's harness policy. "
                    f"Reason: {policy_decision.reason}. "
                    "Ask the user for explicit permission or use a safer read-only approach."
                )
                tool_messages.append(
                    ToolMessage(
                        content=result_text,
                        tool_call_id=tool_call["id"],
                        name=tool_name
                    )
                )
                continue

            maybe_send_approval_bubble(
                policy_decision,
                "approved",
                source=approval_source,
                settings=harness_settings,
                tracer=tracer,
            )

            if tool_name == "read_file":
                skill = skill_metadata_for_path(
                    harness_settings,
                    str(tool_call["args"].get("path", "")),
                )
                if skill is not None:
                    tracer.emit(
                        "skill_activation",
                        name=skill.name,
                        path=skill.path,
                        description=skill.description,
                    )

            tracer.emit("tool_call_start", name=tool_name, args=tool_call["args"])
            started = time.monotonic()
            
            try:
                # Execute tool
                result = tool.invoke(tool_args)
            except Exception as e:
                result = f"Error executing tool: {e}"

            result_text = str(result)
            result_text, truncated = truncate_tool_result(
                result_text,
                harness_settings.tool_result_max_chars,
            )
            tracer.emit(
                "tool_call_end",
                name=tool_name,
                duration_ms=int((time.monotonic() - started) * 1000),
                result_chars=len(str(result)),
                returned_chars=len(result_text),
                truncated=truncated,
                result_preview=preview_text(result_text, harness_settings.trace_preview_chars),
            )
                
            tool_messages.append(
                ToolMessage(
                    content=result_text,
                    tool_call_id=tool_call["id"],
                    name=tool_name
                )
            )
        return {"messages": tool_messages}
        
    # Define routing edge
    def should_continue(state: AgentState):
        last_message = state["messages"][-1]
        if hasattr(last_message, "tool_calls") and last_message.tool_calls:
            return "execute_tools"
        return END
        
    # 4. Construct LangGraph state machine
    workflow = StateGraph(AgentState)
    
    workflow.add_node("call_model", call_model)
    workflow.add_node("execute_tools", execute_tools)
    
    workflow.set_entry_point("call_model")
    workflow.add_conditional_edges(
        "call_model",
        should_continue,
        {
            "execute_tools": "execute_tools",
            END: END
        }
    )
    workflow.add_edge("execute_tools", "call_model")
    
    app = workflow.compile()
    
    # 5. Load history & Execute agent
    history = load_history(
        max_messages=history_max_messages,
        human_message_cls=HumanMessage,
        ai_message_cls=AIMessage,
    )
    history.append(HumanMessage(content=query))
    
    print(f"🐾 Querying agent: '{query}'")
    initial_state = {"messages": history}
    status = "ok"
    
    try:
        final_state = app.invoke(
            initial_state,
            {"recursion_limit": graph_recursion_limit}
        )
        final_response = content_to_text(final_state["messages"][-1].content)
        if not final_response:
            final_response = "I finished, but I did not receive a text response from the model."
    except GraphRecursionError:
        status = "graph_recursion_limit"
        tracer.emit("run_error", error=status, graph_recursion_limit=graph_recursion_limit)
        final_state = initial_state
        final_response = "I hit my tool loop limit before finishing. Try asking again with a smaller or more specific request."
    except Exception as e:
        status = "error"
        tracer.emit("run_error", error=str(e))
        final_state = initial_state
        final_response = f"Sorry, I hit an error while answering: {e}"
    
    # Save history
    if final_state is not initial_state:
        save_history(
            final_state["messages"],
            max_messages=history_max_messages,
            summary_max_entries=history_summary_max_entries,
            human_message_cls=HumanMessage,
            ai_message_cls=AIMessage,
        )

    print(f"\n🐾 Response:\n{final_response}")
    display_response = markdown_to_display_text(final_response)
    if status == "ok" and streamed_state["sent"]:
        min_streaming_seconds = config_float(config, "min_streaming_animation_seconds", 0.8)
        elapsed = time.monotonic() - streamed_state["started_at"]
        if elapsed < min_streaming_seconds:
            time.sleep(min_streaming_seconds - elapsed)
    if status == "ok" and stream_bubble_updates and streamed_bubble_update["sent"]:
        send_roamer_state("done")
    else:
        send_roamer_text_and_state(display_response, "done")

    try:
        proposal_path = maybe_write_turn_work_brief_proposal(config, query, final_response, tracer=tracer)
        if proposal_path:
            print(f"🐾 Work brief proposal: {proposal_path}")
    except Exception as e:
        tracer.emit("work_brief_proposal_error", error=str(e))
    
    # 6. Store interaction in sqlite-vec memory for long-term recall
    if config.get("memory_enabled", True):
        should_store, memory_reason = should_store_memory(
            query,
            final_response,
            memory_store_policy,
        )
        tracer.emit(
            "memory_write_decision",
            should_store=should_store,
            reason=memory_reason,
            policy=memory_store_policy,
        )
        try:
            if should_store:
                tracer.emit("memory_write_start")
                memory_text = f"User asked: {query}. Assistant responded: {final_response}"
                add_memory(
                    client,
                    memory_text,
                    {
                        "type": "episodic",
                        "source": "auto_turn",
                        "reason": memory_reason,
                    },
                )
                tracer.emit("memory_write_end")
        except Exception as e:
            print(f"🐾 Memory write skipped: {e}")
            tracer.emit("memory_write_error", error=str(e))
    
    # Optional desktop notification for response
    try:
        subprocess.run(["notify-send", "🐾 Clawd", display_response], timeout=3)
    except:
        pass

    tracer.emit(
        "run_end",
        status=status,
        response_chars=len(final_response),
        display_chars=len(display_response),
        response_preview=preview_text(final_response, harness_settings.trace_preview_chars),
        display_preview=preview_text(display_response, harness_settings.trace_preview_chars),
        trace_path=tracer.path,
    )
        
    return final_response

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Roamer AI Agent Brain")
    parser.add_argument("--query", type=str, help="Input prompt or question for the agent")
    parser.add_argument("--mode", choices=["chat", "assist", "act"], help="Run mode for --query: chat disables tools, assist is work-support default, act allows policy-gated tools")
    parser.add_argument("--list-memories", action="store_true", help="List recent long-term memories and exit")
    parser.add_argument("--forget-memory", type=int, help="Forget a long-term memory by numeric id and exit")
    parser.add_argument("--memory-limit", type=int, default=20, help="Maximum memories to list with --list-memories")
    parser.add_argument("--list-working-notes", action="store_true", help="List short-term working notes and exit")
    parser.add_argument("--add-working-note", type=str, help="Add a short-term working note and exit")
    parser.add_argument("--clear-working-notes", action="store_true", help="Clear short-term working notes and exit")
    parser.add_argument("--compact-history", action="store_true", help="Compact older chat history into working_notes.json and exit")
    parser.add_argument("--compact-keep-messages", type=int, default=4, help="Recent history messages to keep with --compact-history")
    parser.add_argument("--work-brief", action="store_true", help="List structured short-term work focus, tasks, blockers, decisions, and links")
    parser.add_argument("--set-work-focus", type=str, help="Set structured short-term work focus and exit")
    parser.add_argument("--add-work-task", type=str, help="Add a task to the structured short-term work brief and exit")
    parser.add_argument("--complete-work-task", type=int, help="Mark a work brief task as done by numeric id and exit")
    parser.add_argument("--add-work-blocker", type=str, help="Add a blocker to the structured short-term work brief and exit")
    parser.add_argument("--add-work-decision", type=str, help="Record a decision in the structured short-term work brief and exit")
    parser.add_argument("--add-work-link", nargs=2, metavar=("LABEL", "TARGET"), help="Record a useful link, file path, or reference in the work brief")
    parser.add_argument("--clear-work-brief", action="store_true", help="Clear the structured short-term work brief and exit")
    parser.add_argument("--propose-work-brief", nargs="?", const="", help="Draft reviewed work-brief updates from text, or recent history when omitted")
    parser.add_argument("--proposal-output", type=str, help="Output Markdown path for --propose-work-brief")
    parser.add_argument("--proposal-json-output", type=str, help="Output JSON sidecar path for --propose-work-brief")
    parser.add_argument("--proposal-history-limit", type=int, default=8, help="Recent history records to inspect when --propose-work-brief has no text")
    parser.add_argument("--apply-work-brief-proposal", nargs="?", const="", help="Apply a reviewed work-brief proposal JSON sidecar and exit")
    parser.add_argument("--force-work-brief-proposal", action="store_true", help="Apply a stale work-brief proposal even if the current brief changed")
    parser.add_argument("--context-health", action="store_true", help="Report health of short-term work context and compacted history")
    parser.add_argument("--session-recap", action="store_true", help="Print a read-only recap of current work state, health, and recent context")
    parser.add_argument("--harness-components", action="store_true", help="List Roamer harness-agent components and their current local status")
    parser.add_argument("--harness-status", action="store_true", help="Report current Roamer harness, permissions, context, work, and observability status")
    parser.add_argument("--tool-policy", action="store_true", help="Report local and external tool risk classes and approval behavior")
    parser.add_argument("--skills", action="store_true", help="List discovered Roamer skills/workflows without calling the model")
    parser.add_argument("--mcp-tools", nargs="?", const="", help="List tools exposed by configured MCP servers without calling the model")
    parser.add_argument("--workspace-diff", action="store_true", help="Show current git status and diff without calling the model")
    parser.add_argument("--trace-report", type=str, help="Evaluate a Roamer JSONL trace and exit")
    parser.add_argument("--recent-traces", action="store_true", help="Summarize recent Roamer traces without calling the model")
    parser.add_argument("--trace-retrospective", nargs="*", help="Evaluate multiple JSONL traces, or omit paths to use recent traces")
    parser.add_argument("--trace-limit", type=int, default=20, help="Maximum recent traces for --trace-retrospective with no paths")
    parser.add_argument("--trace-feedback", type=str, help="Attach human feedback to a Roamer JSONL trace and exit")
    parser.add_argument("--feedback-latest", action="store_true", help="Attach human feedback to the most recent Roamer trace and exit")
    parser.add_argument("--feedback-rating", type=str, default="unknown", help="Feedback rating for --trace-feedback: pass, fail, or unknown")
    parser.add_argument("--feedback-note", type=str, default="", help="Optional note for --trace-feedback")
    parser.add_argument("--export-eval-fixtures", nargs="*", help="Export feedback-labeled traces to JSONL fixtures")
    parser.add_argument("--fixture-output", type=str, help="Output JSONL path for --export-eval-fixtures")
    parser.add_argument("--fixture-ratings", type=str, default="fail", help="Comma-separated feedback ratings to export")
    parser.add_argument("--replay-eval-fixtures", nargs="?", const="", help="Validate eval fixture JSONL for local replay")
    parser.add_argument("--replay-limit", type=int, default=0, help="Maximum fixtures to inspect with --replay-eval-fixtures")
    parser.add_argument("--harness-handoff", nargs="*", help="Write a Markdown handoff from traces, feedback, and fixtures")
    parser.add_argument("--handoff-output", type=str, help="Output Markdown path for --harness-handoff")
    parser.add_argument("--handoff-fixtures", nargs="?", const="", help="Fixture JSONL path to include in --harness-handoff")
    args = parser.parse_args()
    if args.list_memories:
        runtime = load_memory_runtime()
        init_db = runtime["init_db"]
        format_memory_list = runtime["format_memory_list"]
        list_memories = runtime["list_memories"]
        init_db()
        print(format_memory_list(list_memories(limit=args.memory_limit)))
    elif args.forget_memory is not None:
        runtime = load_memory_runtime()
        init_db = runtime["init_db"]
        forget_memory = runtime["forget_memory"]
        init_db()
        if forget_memory(args.forget_memory):
            print(f"Forgot memory {args.forget_memory}.")
        else:
            print(f"No active memory found with id {args.forget_memory}.")
    elif args.list_working_notes:
        print(format_working_notes())
    elif args.add_working_note is not None:
        note_id = add_working_note(args.add_working_note, source="cli")
        print(f"Added working note {note_id}." if note_id else "No working note added.")
    elif args.clear_working_notes:
        count = clear_working_notes()
        print(f"Cleared {count} working note(s).")
    elif args.compact_history:
        try:
            print(format_compact_history_report(compact_history(
                keep_messages=args.compact_keep_messages,
                summary_max_entries=load_config().get("history_summary_max_entries", 12),
            )))
        except Exception as e:
            print(f"Error compacting history: {e}")
            sys.exit(1)
    elif args.work_brief:
        print(format_work_brief())
    elif args.set_work_focus is not None:
        saved = set_work_focus(args.set_work_focus)
        print(f"Work focus set: {saved}" if saved else "Cleared work focus.")
    elif args.add_work_task is not None:
        item_id = add_work_item("task", args.add_work_task, status="open")
        print(f"Added work task {item_id}." if item_id else "No work task added.")
    elif args.complete_work_task is not None:
        if update_work_item(args.complete_work_task, "done"):
            print(f"Completed work task {args.complete_work_task}.")
        else:
            print(f"No work task found with id {args.complete_work_task}.")
    elif args.add_work_blocker is not None:
        item_id = add_work_item("blocker", args.add_work_blocker, status="open")
        print(f"Added work blocker {item_id}." if item_id else "No work blocker added.")
    elif args.add_work_decision is not None:
        item_id = add_work_item("decision", args.add_work_decision, status="noted")
        print(f"Added work decision {item_id}." if item_id else "No work decision added.")
    elif args.add_work_link is not None:
        label, target = args.add_work_link
        item_id = add_work_item("link", f"{label}: {target}", status="noted")
        print(f"Added work link {item_id}." if item_id else "No work link added.")
    elif args.clear_work_brief:
        count = clear_work_brief()
        print(f"Cleared {count} work brief entr{'y' if count == 1 else 'ies'}.")
    elif args.propose_work_brief is not None:
        config = load_config()
        source_text = args.propose_work_brief
        if not source_text:
            source_text = format_history_records_for_proposal(load_history_records(args.proposal_history_limit))
        output_path = args.proposal_output or config.get("work_brief_proposal_path", "~/.roamer/work_brief_proposal.md")
        json_output_path = (
            args.proposal_json_output
            or config.get("work_brief_proposal_json_path", "~/.roamer/work_brief_proposal.json")
        )
        result = write_work_brief_proposal_files(
            output_path,
            json_output_path,
            source_text,
            current_brief=format_work_brief(),
            infer_focus=True,
        )
        if result["written"]:
            print(f"Wrote work brief proposal to {result['markdown_path']}.")
            print(f"Wrote work brief proposal JSON to {result['json_path']}.")
            with open(result["markdown_path"], "r", encoding="utf-8") as f:
                print(f.read().rstrip())
        else:
            print(format_work_brief_proposal(source_text, current_brief=format_work_brief()))
    elif args.apply_work_brief_proposal is not None:
        config = load_config()
        proposal_path = os.path.expanduser(
            args.apply_work_brief_proposal
            or config.get("work_brief_proposal_json_path", "~/.roamer/work_brief_proposal.json")
        )
        try:
            counts = apply_work_brief_proposal(
                load_work_brief_proposal(proposal_path),
                allow_stale=args.force_work_brief_proposal,
            )
        except Exception as e:
            print(f"Error applying work brief proposal: {e}")
            sys.exit(1)
        print(
            "Applied work brief proposal: "
            f"focus={counts['focus']}, tasks={counts['tasks']}, blockers={counts['blockers']}, "
            f"decisions={counts['decisions']}, links={counts['links']}, "
            f"done_task_notes_skipped={counts['done_tasks_skipped']}."
        )
    elif args.context_health:
        print(format_context_health_report())
    elif args.session_recap:
        print(format_session_recap())
    elif args.harness_components:
        print(format_harness_components_report(load_config()))
    elif args.harness_status:
        print(format_harness_status(load_config()))
    elif args.tool_policy:
        print(format_tool_policy_report(load_config()))
    elif args.skills:
        print(format_skills_report(load_config()))
    elif args.mcp_tools is not None:
        print(list_mcp_tools_from_config(load_config(), server_name=(args.mcp_tools or "").strip()))
    elif args.workspace_diff:
        print(format_workspace_diff_report())
    elif args.trace_report:
        events = load_trace(args.trace_report)
        issues = evaluate_trace_events(events)
        print(format_trace_report(args.trace_report, events, issues))
        if any(issue.severity == "error" for issue in issues):
            sys.exit(1)
    elif args.recent_traces:
        config = load_config()
        harness_settings = HarnessSettings.from_config(config)
        print(
            format_recent_trace_summary(
                harness_settings.trace_dir,
                feedback_path=os.path.expanduser(config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl")),
                limit=args.trace_limit,
            )
        )
    elif args.trace_feedback:
        config = load_config()
        feedback_path = os.path.expanduser(config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl"))
        feedback = append_trace_feedback(
            feedback_path,
            args.trace_feedback,
            args.feedback_rating,
            note=args.feedback_note,
        )
        print(f"Recorded {feedback.rating} feedback for {feedback.trace_path}.")
    elif args.feedback_latest:
        config = load_config()
        harness_settings = HarnessSettings.from_config(config)
        feedback_path = os.path.expanduser(config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl"))
        feedback = append_latest_trace_feedback(
            harness_settings.trace_dir,
            feedback_path,
            args.feedback_rating,
            note=args.feedback_note,
        )
        if feedback is None:
            print("No recent trace found to label.")
            sys.exit(1)
        print(f"Recorded {feedback.rating} feedback for latest trace: {feedback.trace_path}.")
    elif args.trace_retrospective is not None:
        config = load_config()
        harness_settings = HarnessSettings.from_config(config)
        paths = args.trace_retrospective or discover_trace_paths(
            harness_settings.trace_dir,
            limit=args.trace_limit,
        )
        feedback_path = os.path.expanduser(config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl"))
        aggregate = evaluate_trace_paths(paths, feedback=load_trace_feedback(feedback_path))
        print(format_retrospective_report(paths, aggregate))
        if aggregate["failed"]:
            sys.exit(1)
    elif args.export_eval_fixtures is not None:
        config = load_config()
        harness_settings = HarnessSettings.from_config(config)
        paths = args.export_eval_fixtures or discover_trace_paths(
            harness_settings.trace_dir,
            limit=args.trace_limit,
        )
        feedback_path = os.path.expanduser(config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl"))
        output_path = os.path.expanduser(
            args.fixture_output
            or config.get("eval_fixtures_path", "~/.roamer/eval_fixtures.jsonl")
        )
        ratings = {item.strip() for item in args.fixture_ratings.split(",") if item.strip()}
        result = export_feedback_fixtures(
            paths,
            load_trace_feedback(feedback_path),
            output_path,
            ratings=ratings,
        )
        print(
            f"Exported {result['exported']} eval fixture(s) to {result['output_path']} "
            f"for ratings: {', '.join(result['ratings'])}."
        )
    elif args.replay_eval_fixtures is not None:
        config = load_config()
        fixture_path = os.path.expanduser(
            args.replay_eval_fixtures
            or config.get("eval_fixtures_path", "~/.roamer/eval_fixtures.jsonl")
        )
        fixtures = load_eval_fixtures(fixture_path)
        replay = replay_eval_fixtures(fixtures, limit=args.replay_limit)
        print(format_replay_report(fixture_path, replay))
        if replay["failed"]:
            sys.exit(1)
    elif args.harness_handoff is not None:
        config = load_config()
        harness_settings = HarnessSettings.from_config(config)
        paths = args.harness_handoff or discover_trace_paths(
            harness_settings.trace_dir,
            limit=args.trace_limit,
        )
        feedback_path = os.path.expanduser(config.get("trace_feedback_path", "~/.roamer/trace_feedback.jsonl"))
        aggregate = evaluate_trace_paths(paths, feedback=load_trace_feedback(feedback_path))

        fixture_path = ""
        replay = None
        default_fixture_path = os.path.expanduser(config.get("eval_fixtures_path", "~/.roamer/eval_fixtures.jsonl"))
        if args.handoff_fixtures is not None:
            fixture_path = os.path.expanduser(args.handoff_fixtures or default_fixture_path)
        elif os.path.exists(default_fixture_path):
            fixture_path = default_fixture_path
        if fixture_path and os.path.exists(fixture_path):
            replay = replay_eval_fixtures(load_eval_fixtures(fixture_path), limit=args.replay_limit)

        output_path = os.path.expanduser(
            args.handoff_output
            or config.get("harness_handoff_path", "~/.roamer/harness_handoff.md")
        )
        output_dir = os.path.dirname(output_path)
        if output_dir:
            os.makedirs(output_dir, exist_ok=True)
        with open(output_path, "w", encoding="utf-8") as f:
            f.write(format_harness_handoff(paths, aggregate, fixture_path=fixture_path, replay=replay))
            f.write("\n")
        print(f"Wrote harness handoff to {output_path}.")
    elif args.query:
        run_agent(args.query, run_mode=args.mode)
    else:
        parser.error("--query is required unless a memory, work-context, recap, or trace command is used")
