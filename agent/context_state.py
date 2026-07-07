import datetime as _dt
import json
import os
import re

try:
    from config import CONFIG_DIR
except ModuleNotFoundError:
    from .config import CONFIG_DIR


WORKING_NOTES_PATH = os.path.join(CONFIG_DIR, "working_notes.json")
DEFAULT_MAX_WORKING_NOTES = 20
DEFAULT_MAX_SUMMARY_ENTRIES = 12
DEFAULT_MAX_WORK_ITEMS = 40
DEFAULT_MAX_OPEN_TASKS = 7
DEFAULT_STALE_CONTEXT_DAYS = 14
MAX_NOTE_CHARS = 1200
MAX_SUMMARY_SNIPPET_CHARS = 180
MAX_WORK_ITEM_CHARS = 500
MAX_PROPOSAL_SOURCE_CHARS = 6000


def _now():
    return _dt.datetime.now(_dt.UTC).isoformat(timespec="seconds")


def _empty_state():
    return {
        "version": 1,
        "updated_at": _now(),
        "notes": [],
        "conversation_summary": [],
        "work": {
            "focus": "",
            "items": [],
        },
    }


def _trim_text(text, max_chars):
    text = str(text or "").strip()
    if len(text) <= max_chars:
        return text
    return text[: max_chars - 3].rstrip() + "..."


def _shell_quote(text):
    return "'" + str(text).replace("'", "'\"'\"'") + "'"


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
        work = data.get("work")
        if isinstance(work, dict):
            state["work"] = {
                "focus": str(work.get("focus", "") or ""),
                "items": work.get("items") if isinstance(work.get("items"), list) else [],
            }
    return state


def save_context_state(state):
    os.makedirs(os.path.dirname(WORKING_NOTES_PATH), exist_ok=True)
    state = dict(state)
    state["updated_at"] = _now()
    tmp_path = WORKING_NOTES_PATH + ".tmp"
    try:
        with open(tmp_path, "w", encoding="utf-8") as f:
            json.dump(state, f, indent=2, ensure_ascii=False)
        os.replace(tmp_path, WORKING_NOTES_PATH)
    except Exception:
        if os.path.exists(tmp_path):
            try:
                os.remove(tmp_path)
            except Exception:
                pass
        raise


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


def set_work_focus(focus):
    state = load_context_state()
    state["work"]["focus"] = _trim_text(focus, MAX_WORK_ITEM_CHARS)
    save_context_state(state)
    return state["work"]["focus"]


def add_work_item(kind, text, status="open", max_items=DEFAULT_MAX_WORK_ITEMS):
    kind = str(kind or "").strip().lower()
    if kind not in {"task", "blocker", "decision", "link"}:
        raise ValueError("kind must be task, blocker, decision, or link")
    text = _trim_text(text, MAX_WORK_ITEM_CHARS)
    if not text:
        return None
    state = load_context_state()
    items = state["work"].get("items", [])
    item_id = 1 + max([int(item.get("id", 0)) for item in items] or [0])
    normalized_status = str(status or "open").strip().lower() or "open"
    if kind in {"decision", "link"} and normalized_status == "open":
        normalized_status = "noted"
    items.append({
        "id": item_id,
        "kind": kind,
        "text": text,
        "status": normalized_status,
        "created_at": _now(),
        "updated_at": _now(),
    })
    state["work"]["items"] = items[-max(1, int(max_items)) :]
    save_context_state(state)
    return item_id


def update_work_item(item_id, status):
    state = load_context_state()
    target_id = int(item_id)
    normalized_status = str(status or "").strip().lower()
    if not normalized_status:
        return False
    for item in state["work"].get("items", []):
        if int(item.get("id", 0)) == target_id:
            item["status"] = normalized_status
            item["updated_at"] = _now()
            save_context_state(state)
            return True
    return False


def clear_work_brief():
    state = load_context_state()
    count = len(state["work"].get("items", []))
    had_focus = bool(state["work"].get("focus"))
    state["work"] = {"focus": "", "items": []}
    save_context_state(state)
    return count + (1 if had_focus else 0)


def _work_items_by_kind(state, kind):
    return [
        item for item in state.get("work", {}).get("items", [])
        if item.get("kind") == kind
    ]


def format_work_brief():
    state = load_context_state()
    work = state.get("work", {})
    focus = str(work.get("focus", "") or "").strip()
    items = work.get("items", [])
    if not focus and not items:
        return "No work brief found."

    lines = ["Work brief:"]
    if focus:
        lines.append(f"Focus: {focus}")
    for kind, label in [
        ("task", "Tasks"),
        ("blocker", "Blockers"),
        ("decision", "Decisions"),
        ("link", "Links"),
    ]:
        kind_items = _work_items_by_kind(state, kind)
        if kind_items:
            lines.append(f"{label}:")
            for item in kind_items:
                status = item.get("status", "open")
                lines.append(f"- [{item.get('id')}] ({status}) {item.get('text', '')}")
    return "\n".join(lines)


def _parse_link_value(value):
    if "|" in value:
        label, target = value.split("|", 1)
        return label.strip(), target.strip()
    if ":" in value:
        label, target = value.split(":", 1)
        return label.strip(), target.strip()
    return "reference", value.strip()


def propose_work_brief_updates(source_text, current_brief=None, infer_focus=True):
    text = _trim_text(source_text, MAX_PROPOSAL_SOURCE_CHARS)
    proposals = {
        "focus": "",
        "tasks": [],
        "done_tasks": [],
        "blockers": [],
        "decisions": [],
        "links": [],
    }
    for raw_line in text.splitlines():
        line = raw_line.strip().lstrip("-*").strip()
        if not line:
            continue
        lower = line.lower()

        checkbox = re.match(r"^\[(?P<mark>[ xX])\]\s+(?P<text>.+)$", line)
        if checkbox:
            item_text = _trim_text(checkbox.group("text"), MAX_WORK_ITEM_CHARS)
            if checkbox.group("mark").lower() == "x":
                proposals["done_tasks"].append(item_text)
            else:
                proposals["tasks"].append(item_text)
            continue

        key_match = re.match(
            r"^(focus|task|todo|next|blocker|blocked|decision|decided|link|ref|reference)\s*:\s*(.+)$",
            line,
            flags=re.IGNORECASE,
        )
        if not key_match:
            continue
        key = key_match.group(1).lower()
        value = _trim_text(key_match.group(2), MAX_WORK_ITEM_CHARS)
        if not value:
            continue
        if key == "focus":
            proposals["focus"] = value
        elif key in {"task", "todo", "next"}:
            proposals["tasks"].append(value)
        elif key in {"blocker", "blocked"}:
            proposals["blockers"].append(value)
        elif key in {"decision", "decided"}:
            proposals["decisions"].append(value)
        elif key in {"link", "ref", "reference"}:
            label, target = _parse_link_value(value)
            if target:
                proposals["links"].append({"label": label or "reference", "target": target})

    if infer_focus and not proposals["focus"]:
        for raw_line in reversed(text.splitlines()):
            line = raw_line.strip()
            if line and len(line) <= MAX_WORK_ITEM_CHARS:
                proposals["focus"] = line
                break

    if current_brief:
        proposals["current_brief"] = current_brief
    return proposals


def work_brief_proposal_has_updates(proposal):
    return bool(
        proposal.get("focus")
        or proposal.get("tasks")
        or proposal.get("done_tasks")
        or proposal.get("blockers")
        or proposal.get("decisions")
        or proposal.get("links")
    )


def work_brief_proposal_payload(source_text, current_brief=None, infer_focus=True):
    state = load_context_state()
    current = current_brief or format_work_brief()
    proposal = propose_work_brief_updates(source_text, current_brief=current, infer_focus=infer_focus)
    return {
        "version": 1,
        "created_at": _now(),
        "current_state_updated_at": state.get("updated_at", ""),
        "current_brief": current,
        "proposal": proposal,
    }


def format_work_brief_proposal(source_text, current_brief=None, infer_focus=True):
    payload = work_brief_proposal_payload(source_text, current_brief=current_brief, infer_focus=infer_focus)
    proposal = payload["proposal"]
    lines = [
        "# Roamer Work Brief Proposal",
        "",
        "Review these suggested updates before applying them to the short-term work brief.",
        "",
        "## Current Brief",
        "",
        current_brief or format_work_brief(),
        "",
        "## Suggested Updates",
        "",
    ]
    if proposal.get("focus"):
        lines.append(f"- Focus: {proposal['focus']}")
    for label, key in [
        ("Task", "tasks"),
        ("Completed task note", "done_tasks"),
        ("Blocker", "blockers"),
        ("Decision", "decisions"),
    ]:
        for item in proposal.get(key, []):
            lines.append(f"- {label}: {item}")
    for item in proposal.get("links", []):
        lines.append(f"- Link: {item['label']} -> {item['target']}")
    if not work_brief_proposal_has_updates(proposal):
        lines.append("- No structured markers found. Add lines like `focus:`, `task:`, `blocker:`, `decision:`, or `link:`.")

    lines.extend(["", "## Apply Commands", ""])
    commands = []
    if proposal.get("focus"):
        commands.append(f"python3 agent/agent.py --set-work-focus {_shell_quote(proposal['focus'])}")
    for item in proposal.get("tasks", []):
        commands.append(f"python3 agent/agent.py --add-work-task {_shell_quote(item)}")
    for item in proposal.get("blockers", []):
        commands.append(f"python3 agent/agent.py --add-work-blocker {_shell_quote(item)}")
    for item in proposal.get("decisions", []):
        commands.append(f"python3 agent/agent.py --add-work-decision {_shell_quote(item)}")
    for item in proposal.get("links", []):
        commands.append(
            f"python3 agent/agent.py --add-work-link {_shell_quote(item['label'])} {_shell_quote(item['target'])}"
        )
    if commands:
        lines.extend(f"- `{command}`" for command in commands)
    else:
        lines.append("- No apply commands generated.")

    if proposal.get("done_tasks"):
        lines.extend(
            [
                "",
                "Completed task notes were detected. Match them to existing task IDs before running `--complete-work-task <id>`.",
            ]
        )
    return "\n".join(lines)


def write_work_brief_proposal_files(markdown_path, json_path, source_text, current_brief=None, infer_focus=True):
    payload = work_brief_proposal_payload(source_text, current_brief=current_brief, infer_focus=infer_focus)
    if not work_brief_proposal_has_updates(payload["proposal"]):
        return {"written": False, "markdown_path": "", "json_path": "", "payload": payload}

    markdown = format_work_brief_proposal(source_text, current_brief=current_brief, infer_focus=infer_focus)
    markdown_target = os.path.expanduser(markdown_path)
    json_target = os.path.expanduser(json_path)
    for target in [markdown_target, json_target]:
        parent = os.path.dirname(target)
        if parent:
            os.makedirs(parent, exist_ok=True)
    tmp_markdown = markdown_target + ".tmp"
    tmp_json = json_target + ".tmp"
    try:
        with open(tmp_markdown, "w", encoding="utf-8") as f:
            f.write(markdown)
            f.write("\n")
        os.replace(tmp_markdown, markdown_target)
    except Exception:
        if os.path.exists(tmp_markdown):
            try:
                os.remove(tmp_markdown)
            except Exception:
                pass
        raise

    try:
        with open(tmp_json, "w", encoding="utf-8") as f:
            json.dump(payload, f, indent=2, ensure_ascii=False)
            f.write("\n")
        os.replace(tmp_json, json_target)
    except Exception:
        if os.path.exists(tmp_json):
            try:
                os.remove(tmp_json)
            except Exception:
                pass
        raise
    return {
        "written": True,
        "markdown_path": markdown_target,
        "json_path": json_target,
        "payload": payload,
    }


def load_work_brief_proposal(path):
    with open(os.path.expanduser(path), "r", encoding="utf-8") as f:
        data = json.load(f)
    if not isinstance(data, dict):
        raise ValueError("work brief proposal must be a JSON object")
    proposal = data.get("proposal")
    if not isinstance(proposal, dict):
        raise ValueError("work brief proposal is missing a proposal object")
    return data


def apply_work_brief_proposal(payload, allow_stale=False):
    proposal = payload.get("proposal", payload)
    if not isinstance(proposal, dict):
        raise ValueError("proposal must be a JSON object")
    expected_brief = str(payload.get("current_brief") or proposal.get("current_brief") or "").strip()
    if expected_brief and not allow_stale:
        actual_brief = format_work_brief().strip()
        if actual_brief != expected_brief:
            raise ValueError(
                "work brief changed since proposal was created; rerun the proposal or pass "
                "--force-work-brief-proposal"
            )

    counts = {
        "focus": 0,
        "tasks": 0,
        "blockers": 0,
        "decisions": 0,
        "links": 0,
        "done_tasks_skipped": len(proposal.get("done_tasks") or []),
    }
    focus = str(proposal.get("focus") or "").strip()
    if focus:
        set_work_focus(focus)
        counts["focus"] = 1
    for text in proposal.get("tasks") or []:
        if add_work_item("task", text, status="open") is not None:
            counts["tasks"] += 1
    for text in proposal.get("blockers") or []:
        if add_work_item("blocker", text, status="open") is not None:
            counts["blockers"] += 1
    for text in proposal.get("decisions") or []:
        if add_work_item("decision", text, status="noted") is not None:
            counts["decisions"] += 1
    for item in proposal.get("links") or []:
        if isinstance(item, dict):
            label = str(item.get("label") or "reference").strip() or "reference"
            target = str(item.get("target") or "").strip()
        else:
            label, target = _parse_link_value(str(item))
        if target and add_work_item("link", f"{label}: {target}", status="noted") is not None:
            counts["links"] += 1
    return counts


def _parse_iso_datetime(value):
    try:
        text = str(value or "")
        if text.endswith("Z"):
            text = text[:-1] + "+00:00"
        parsed = _dt.datetime.fromisoformat(text)
        if parsed.tzinfo is None:
            parsed = parsed.replace(tzinfo=_dt.UTC)
        return parsed
    except Exception:
        return None


def _health_issue(severity, code, message, suggestion):
    return {
        "severity": severity,
        "code": code,
        "message": message,
        "suggestion": suggestion,
    }


def evaluate_context_health(
    max_open_tasks=DEFAULT_MAX_OPEN_TASKS,
    max_notes=DEFAULT_MAX_WORKING_NOTES,
    max_summary_entries=DEFAULT_MAX_SUMMARY_ENTRIES,
    stale_days=DEFAULT_STALE_CONTEXT_DAYS,
):
    state = load_context_state()
    work = state.get("work", {})
    items = work.get("items", [])
    focus = str(work.get("focus", "") or "").strip()
    notes = state.get("notes", [])
    summary = state.get("conversation_summary", [])
    tasks = [item for item in items if item.get("kind") == "task"]
    open_tasks = [
        item for item in tasks
        if str(item.get("status", "open")).lower() not in {"done", "closed", "complete", "completed"}
    ]
    blockers = [
        item for item in items
        if item.get("kind") == "blocker"
        and str(item.get("status", "open")).lower() not in {"done", "closed", "resolved"}
    ]

    issues = []
    has_context = bool(focus or items or notes or summary)
    if has_context and not focus:
        issues.append(_health_issue(
            "warning",
            "missing_work_focus",
            "Work context exists but no current focus is set.",
            "Set one with `python3 agent/agent.py --set-work-focus ...`.",
        ))
    if len(open_tasks) > max_open_tasks:
        issues.append(_health_issue(
            "warning",
            "too_many_open_tasks",
            f"{len(open_tasks)} open tasks may distract the agent.",
            "Complete stale tasks or move low-priority items out of the short-term brief.",
        ))
    if blockers:
        issues.append(_health_issue(
            "warning",
            "open_blockers",
            f"{len(blockers)} blocker(s) are still open.",
            "Resolve blockers, record a decision, or ask the user for input before continuing.",
        ))
    if len(notes) >= max_notes:
        issues.append(_health_issue(
            "warning",
            "working_notes_at_capacity",
            f"{len(notes)} working notes are stored; older notes may be trimmed soon.",
            "Promote durable facts to memory or clear notes that no longer matter.",
        ))
    if len(summary) >= max_summary_entries:
        issues.append(_health_issue(
            "info",
            "conversation_summary_at_capacity",
            f"{len(summary)} compacted history snippets are stored.",
            "Refresh the work brief so important intent is preserved outside older summaries.",
        ))

    updated_at = _parse_iso_datetime(state.get("updated_at"))
    if has_context and updated_at is None:
        issues.append(_health_issue(
            "warning",
            "invalid_context_timestamp",
            "Context state has an invalid updated_at timestamp.",
            "Touch the work brief or clear/recreate the context state.",
        ))
    elif has_context and stale_days > 0:
        age = _dt.datetime.now(_dt.UTC) - updated_at
        if age.days >= stale_days:
            issues.append(_health_issue(
                "warning",
                "stale_context_state",
                f"Context state has not changed for {age.days} day(s).",
                "Review the brief before relying on it for current work.",
            ))

    return {
        "status": "warn" if any(issue["severity"] == "warning" for issue in issues) else "pass",
        "updated_at": state.get("updated_at", ""),
        "has_context": has_context,
        "counts": {
            "notes": len(notes),
            "conversation_summary": len(summary),
            "work_items": len(items),
            "tasks": len(tasks),
            "open_tasks": len(open_tasks),
            "open_blockers": len(blockers),
        },
        "focus": focus,
        "issues": issues,
    }


def format_context_health_report(health=None):
    health = health or evaluate_context_health()
    lines = [
        f"Context health: {str(health.get('status', 'pass')).upper()}",
        f"Updated: {health.get('updated_at') or 'unknown'}",
        f"Focus: {health.get('focus') or '(none)'}",
    ]
    counts = health.get("counts", {})
    lines.append(
        "Counts: "
        f"notes={counts.get('notes', 0)}, "
        f"summaries={counts.get('conversation_summary', 0)}, "
        f"work_items={counts.get('work_items', 0)}, "
        f"open_tasks={counts.get('open_tasks', 0)}, "
        f"open_blockers={counts.get('open_blockers', 0)}"
    )
    issues = health.get("issues", [])
    if not issues:
        lines.append("Issues: none")
        lines.append("Suggested action: keep collecting focused notes and update the brief when the work stream changes.")
        return "\n".join(lines)

    lines.append("Issues:")
    for issue in issues:
        lines.append(f"- {issue['severity'].upper()} {issue['code']}: {issue['message']}")
    lines.append("Suggested actions:")
    for issue in issues:
        lines.append(f"- {issue['suggestion']}")
    return "\n".join(lines)


def _item_is_open(item):
    status = str(item.get("status", "open") or "open").strip().lower()
    return status not in {"done", "closed", "complete", "completed", "resolved"}


def _format_recent_entries(title, entries, max_entries):
    lines = [title]
    if not entries:
        lines.append("- none")
        return lines
    for item in entries[-max(1, int(max_entries)) :]:
        if isinstance(item, dict):
            text = str(item.get("text", "") or "").strip()
            created = str(item.get("created_at", "") or "").strip()
            prefix = f"{created}: " if created else ""
            lines.append(f"- {prefix}{text}")
        else:
            lines.append(f"- {str(item).strip()}")
    return lines


def format_session_recap(max_notes=5, max_summaries=5, max_items=8):
    state = load_context_state()
    health = evaluate_context_health()
    work = state.get("work", {})
    items = work.get("items", [])
    open_items = [item for item in items if _item_is_open(item)]
    blockers = [item for item in open_items if item.get("kind") == "blocker"]
    tasks = [item for item in open_items if item.get("kind") == "task"]

    lines = [
        "# Roamer Session Recap",
        "",
        f"Generated: {_now()}",
        "",
        "## Current State",
        "",
        f"- Focus: {health.get('focus') or '(none)'}",
        f"- Context health: {str(health.get('status', 'pass')).upper()}",
        f"- Updated: {health.get('updated_at') or 'unknown'}",
    ]
    counts = health.get("counts", {})
    lines.append(
        "- Counts: "
        f"notes={counts.get('notes', 0)}, "
        f"summaries={counts.get('conversation_summary', 0)}, "
        f"work_items={counts.get('work_items', 0)}, "
        f"open_tasks={counts.get('open_tasks', 0)}, "
        f"open_blockers={counts.get('open_blockers', 0)}"
    )

    lines.extend(["", "## Work Brief", "", format_work_brief()])

    issues = health.get("issues", [])
    lines.extend(["", "## Health Notes", ""])
    if issues:
        for issue in issues:
            lines.append(f"- {issue['severity'].upper()} {issue['code']}: {issue['message']}")
    else:
        lines.append("- none")

    lines.extend(["", "## Open Items", ""])
    selected_items = blockers + [item for item in tasks if item not in blockers]
    selected_items = selected_items[: max(1, int(max_items))]
    if selected_items:
        for item in selected_items:
            lines.append(
                f"- [{item.get('id')}] {item.get('kind', 'item')} "
                f"({item.get('status', 'open')}): {item.get('text', '')}"
            )
    else:
        lines.append("- none")

    lines.extend(["", "## Recent Context", ""])
    lines.extend(_format_recent_entries("Compacted conversation summary:", state.get("conversation_summary", []), max_summaries))
    lines.append("")
    lines.extend(_format_recent_entries("Working notes:", state.get("notes", []), max_notes))

    lines.extend(["", "## Suggested Next Step", ""])
    if blockers:
        lines.append("- Resolve or clarify the open blocker(s) before expanding the work.")
    elif tasks:
        first_task = tasks[0]
        lines.append(f"- Continue with task [{first_task.get('id')}]: {first_task.get('text', '')}")
    elif not health.get("focus"):
        lines.append("- Set a current work focus before starting a long support loop.")
    else:
        lines.append("- Ask the next question or update the work brief when the work stream changes.")
    lines.extend(
        [
            "",
            "## Commands",
            "",
            "- `python3 agent/agent.py --context-health`",
            "- `python3 agent/agent.py --work-brief`",
            "- `python3 agent/agent.py --propose-work-brief`",
            "",
            "This recap is read-only and does not call the model.",
        ]
    )
    return "\n".join(lines)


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
    work_brief = format_work_brief()
    if work_brief != "No work brief found.":
        lines.append(work_brief)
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
