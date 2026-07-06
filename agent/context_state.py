import datetime as _dt
import json
import os

try:
    from config import CONFIG_DIR
except ModuleNotFoundError:
    from .config import CONFIG_DIR


WORKING_NOTES_PATH = os.path.join(CONFIG_DIR, "working_notes.json")
DEFAULT_MAX_WORKING_NOTES = 20
DEFAULT_MAX_SUMMARY_ENTRIES = 12
MAX_NOTE_CHARS = 1200
MAX_SUMMARY_SNIPPET_CHARS = 180


def _now():
    return _dt.datetime.now(_dt.UTC).isoformat(timespec="seconds")


def _empty_state():
    return {
        "version": 1,
        "updated_at": _now(),
        "notes": [],
        "conversation_summary": [],
    }


def _trim_text(text, max_chars):
    text = str(text or "").strip()
    if len(text) <= max_chars:
        return text
    return text[: max_chars - 3].rstrip() + "..."


def load_context_state():
    if not os.path.exists(WORKING_NOTES_PATH):
        return _empty_state()
    try:
        with open(WORKING_NOTES_PATH, "r", encoding="utf-8") as f:
            data = json.load(f)
    except Exception:
        return _empty_state()
    state = _empty_state()
    if isinstance(data, dict):
        state.update({
            "version": data.get("version", 1),
            "updated_at": data.get("updated_at") or state["updated_at"],
            "notes": data.get("notes") if isinstance(data.get("notes"), list) else [],
            "conversation_summary": data.get("conversation_summary")
            if isinstance(data.get("conversation_summary"), list)
            else [],
        })
    return state


def save_context_state(state):
    os.makedirs(os.path.dirname(WORKING_NOTES_PATH), exist_ok=True)
    state = dict(state)
    state["updated_at"] = _now()
    with open(WORKING_NOTES_PATH, "w", encoding="utf-8") as f:
        json.dump(state, f, indent=2, ensure_ascii=False)


def add_working_note(note, source="agent", max_notes=DEFAULT_MAX_WORKING_NOTES):
    text = _trim_text(note, MAX_NOTE_CHARS)
    if not text:
        return None
    state = load_context_state()
    notes = state.get("notes", [])
    note_id = 1 + max([int(item.get("id", 0)) for item in notes] or [0])
    notes.append({
        "id": note_id,
        "text": text,
        "source": source,
        "created_at": _now(),
    })
    state["notes"] = notes[-max(1, int(max_notes)) :]
    save_context_state(state)
    return note_id


def clear_working_notes():
    state = load_context_state()
    count = len(state.get("notes", []))
    state["notes"] = []
    save_context_state(state)
    return count


def summarize_history_records(records, max_entries=DEFAULT_MAX_SUMMARY_ENTRIES):
    entries = []
    for record in records:
        role = record.get("role", "message")
        text = _trim_text(record.get("content", ""), MAX_SUMMARY_SNIPPET_CHARS)
        if text:
            entries.append(f"{role}: {text}")
    return entries[-max(1, int(max_entries)) :]


def append_history_summary(records, max_entries=DEFAULT_MAX_SUMMARY_ENTRIES):
    entries = summarize_history_records(records, max_entries=max_entries)
    if not entries:
        return 0
    state = load_context_state()
    summary = state.get("conversation_summary", [])
    for entry in entries:
        summary.append({
            "text": entry,
            "created_at": _now(),
        })
    state["conversation_summary"] = summary[-max(1, int(max_entries)) :]
    save_context_state(state)
    return len(entries)


def format_context_state_for_prompt():
    state = load_context_state()
    lines = []
    summary = state.get("conversation_summary", [])
    notes = state.get("notes", [])
    if summary:
        lines.append("Compacted conversation summary:")
        for item in summary:
            lines.append(f"- {item.get('text', '').strip()}")
    if notes:
        lines.append("Working notes:")
        for item in notes:
            lines.append(f"- [{item.get('id')}] {item.get('text', '').strip()}")
    if not lines:
        return ""
    return "\n".join(lines)


def format_working_notes():
    state = load_context_state()
    notes = state.get("notes", [])
    if not notes:
        return "No working notes found."
    return "\n".join(
        f"[{item.get('id')}] {item.get('created_at')} ({item.get('source', 'agent')}): {item.get('text', '')}"
        for item in notes
    )
