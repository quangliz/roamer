import os
import json
from config import HISTORY_PATH
from display import content_to_text
from context_state import append_history_summary

def _get_history_path():
    try:
        import agent
        return getattr(agent, "HISTORY_PATH", HISTORY_PATH)
    except Exception:
        return HISTORY_PATH

def load_history(max_messages: int = 16, human_message_cls=None, ai_message_cls=None) -> list:
    if human_message_cls is None or ai_message_cls is None:
        from langchain_core.messages import AIMessage, HumanMessage
        human_message_cls = HumanMessage
        ai_message_cls = AIMessage
    path = _get_history_path()
    if os.path.exists(path):
        try:
            with open(path, "r") as f:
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
        from langchain_core.messages import AIMessage, HumanMessage
        human_message_cls = HumanMessage
        ai_message_cls = AIMessage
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
    path = _get_history_path()
    try:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            json.dump(data, f, indent=2)
    except Exception:
        pass

def load_history_records(max_records: int = 8) -> list[dict]:
    path = _get_history_path()
    if not os.path.exists(path):
        return []
    try:
        with open(path, "r", encoding="utf-8") as f:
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
    path = _get_history_path()
    if not os.path.exists(path):
        return {
            "history_path": path,
            "before": 0,
            "after": 0,
            "compacted": 0,
            "summary_entries": 0,
        }
    try:
        with open(path, "r", encoding="utf-8") as f:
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
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(retained, f, indent=2, ensure_ascii=False)
    return {
        "history_path": path,
        "before": before,
        "after": len(retained),
        "compacted": len(compacted),
        "summary_entries": summary_entries,
    }

def format_compact_history_report(result: dict) -> str:
    path = _get_history_path()
    lines = [
        "# Roamer Context Compact",
        "",
        f"- History path: {result.get('history_path', path)}",
        f"- Messages before: {result.get('before', 0)}",
        f"- Messages retained: {result.get('after', 0)}",
        f"- Messages compacted: {result.get('compacted', 0)}",
        f"- Summary entries added: {result.get('summary_entries', 0)}",
        "",
        "Older message snippets now live in the compacted conversation summary inside working_notes.json.",
        "This command is local and does not call the model.",
    ]
    return "\n".join(lines)
