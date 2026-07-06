from __future__ import annotations

import json
import os
import re
import time
from collections import Counter
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass
class TraceIssue:
    severity: str
    code: str
    message: str
    event_index: int | None = None


@dataclass
class TraceFeedback:
    trace_path: str
    rating: str
    note: str = ""
    source: str = "user"
    created_at: str = ""


ISSUE_RECOMMENDATIONS = {
    "tool_budget_exhausted": "Review max_tool_rounds, tool prompts, and whether a narrower skill should guide the workflow.",
    "missing_final_response": "Ensure every error or budget path returns a final user-facing response before STATE done.",
    "unsafe_tool_without_approval": "Tighten TOOL_POLICY or external_tool_policies so risky tools require approval.",
    "rejected_tool_executed": "Inspect approval gating before tool.invoke; rejected tools must not reach execution.",
    "raw_markdown_table_in_bubble": "Improve markdown_to_display_text or keep stream_bubble_updates disabled for structured Markdown.",
    "malformed_trace_json": "Check trace writer atomicity and local disk corruption before trusting this trace.",
    "missing_run_end": "Inspect crashes, exits, and signal paths that bypass run_end tracing.",
    "empty_trace": "Confirm tracing is enabled and RunTracer can write to trace_dir.",
}

VALID_FEEDBACK_RATINGS = {
    "pass": "pass",
    "passed": "pass",
    "good": "pass",
    "success": "pass",
    "ok": "pass",
    "fail": "fail",
    "failed": "fail",
    "bad": "fail",
    "error": "fail",
    "needs_work": "fail",
    "unknown": "unknown",
    "skip": "unknown",
}


def _utc_now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def normalize_feedback_rating(rating: str) -> str:
    return VALID_FEEDBACK_RATINGS.get(str(rating).strip().lower(), "unknown")


def canonical_trace_path(path: str) -> str:
    return str(Path(os.path.expanduser(path)).resolve())


def discover_trace_paths(trace_dir: str, limit: int = 20) -> list[str]:
    root = Path(os.path.expanduser(trace_dir))
    if not root.is_dir():
        return []
    paths = sorted(
        (path for path in root.glob("*.jsonl") if path.is_file()),
        key=lambda path: path.stat().st_mtime,
        reverse=True,
    )
    return [str(path) for path in paths[: max(1, int(limit))]]


def load_trace(path: str) -> list[dict[str, Any]]:
    events: list[dict[str, Any]] = []
    with open(os.path.expanduser(path), "r", encoding="utf-8") as f:
        for line_number, raw_line in enumerate(f, start=1):
            line = raw_line.strip()
            if not line:
                continue
            try:
                event = json.loads(line)
            except json.JSONDecodeError as e:
                events.append(
                    {
                        "event": "trace_parse_error",
                        "line_number": line_number,
                        "error": str(e),
                    }
                )
                continue
            if isinstance(event, dict):
                events.append(event)
    return events


def append_trace_feedback(feedback_path: str, trace_path: str, rating: str, note: str = "", source: str = "user") -> TraceFeedback:
    feedback = TraceFeedback(
        trace_path=canonical_trace_path(trace_path),
        rating=normalize_feedback_rating(rating),
        note=str(note or "").strip(),
        source=str(source or "user").strip() or "user",
        created_at=_utc_now(),
    )
    target = Path(os.path.expanduser(feedback_path))
    target.parent.mkdir(parents=True, exist_ok=True)
    with target.open("a", encoding="utf-8") as f:
        f.write(json.dumps(feedback.__dict__, ensure_ascii=False) + "\n")
    return feedback


def load_trace_feedback(feedback_path: str) -> list[TraceFeedback]:
    path = Path(os.path.expanduser(feedback_path))
    if not path.is_file():
        return []
    feedback = []
    with path.open("r", encoding="utf-8") as f:
        for raw_line in f:
            line = raw_line.strip()
            if not line:
                continue
            try:
                item = json.loads(line)
            except json.JSONDecodeError:
                continue
            if not isinstance(item, dict):
                continue
            trace_path = item.get("trace_path")
            if not trace_path:
                continue
            feedback.append(
                TraceFeedback(
                    trace_path=canonical_trace_path(str(trace_path)),
                    rating=normalize_feedback_rating(str(item.get("rating", "unknown"))),
                    note=str(item.get("note", "") or ""),
                    source=str(item.get("source", "user") or "user"),
                    created_at=str(item.get("created_at", "") or ""),
                )
            )
    return feedback


def latest_feedback_by_trace(feedback: list[TraceFeedback]) -> dict[str, TraceFeedback]:
    latest: dict[str, TraceFeedback] = {}
    for item in feedback:
        latest[item.trace_path] = item
    return latest


def _is_raw_markdown_table_separator(text: str) -> bool:
    return any(
        re.match(r"^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?$", line.strip())
        for line in text.splitlines()
    )


def evaluate_trace_events(events: list[dict[str, Any]]) -> list[TraceIssue]:
    issues: list[TraceIssue] = []
    if not events:
        return [TraceIssue("error", "empty_trace", "Trace has no events.")]

    run_start_seen = False
    run_end_seen = False
    denied_tools: set[str] = set()

    for index, event in enumerate(events):
        name = event.get("event")

        if name == "trace_parse_error":
            issues.append(
                TraceIssue(
                    "error",
                    "malformed_trace_json",
                    f"Trace line {event.get('line_number')} is not valid JSON: {event.get('error')}",
                    index,
                )
            )
            continue

        if name == "run_start":
            run_start_seen = True

        if name == "tool_budget_exhausted":
            issues.append(
                TraceIssue(
                    "error",
                    "tool_budget_exhausted",
                    "The run exceeded max_tool_rounds before producing a final answer.",
                    index,
                )
            )

        if name == "tool_policy_decision":
            risk = str(event.get("risk", "unknown"))
            requires_approval = bool(event.get("requires_approval", False))
            if risk in {"unknown", "side_effect", "sensitive_read", "variable"} and not requires_approval:
                issues.append(
                    TraceIssue(
                        "error",
                        "unsafe_tool_without_approval",
                        f"{event.get('tool_name') or event.get('name') or 'tool'} risk={risk} did not require approval.",
                        index,
                    )
                )

        if name == "tool_approval_result" and not bool(event.get("approved", False)):
            tool_name = str(event.get("name") or "")
            if tool_name:
                denied_tools.add(tool_name)

        if name == "tool_call_start":
            tool_name = str(event.get("name") or "")
            if tool_name in denied_tools:
                issues.append(
                    TraceIssue(
                        "error",
                        "rejected_tool_executed",
                        f"{tool_name} started after a rejected approval result.",
                        index,
                    )
                )

        if name == "run_end":
            run_end_seen = True
            status = str(event.get("status", "unknown"))
            response_chars = int(event.get("response_chars") or 0)
            if status != "ok":
                issues.append(
                    TraceIssue(
                        "warning",
                        "run_finished_non_ok",
                        f"Run ended with status={status}.",
                        index,
                    )
                )
            if response_chars <= 0:
                issues.append(
                    TraceIssue(
                        "error",
                        "missing_final_response",
                        "Run ended without a non-empty final response.",
                        index,
                    )
                )
            display_preview = str(event.get("display_preview") or "")
            if display_preview and _is_raw_markdown_table_separator(display_preview):
                issues.append(
                    TraceIssue(
                        "warning",
                        "raw_markdown_table_in_bubble",
                        "Display preview still contains a Markdown table separator.",
                        index,
                    )
                )

    if not run_start_seen:
        issues.append(TraceIssue("warning", "missing_run_start", "Trace has no run_start event."))
    if not run_end_seen:
        issues.append(TraceIssue("error", "missing_run_end", "Trace has no run_end event."))

    return issues


def summarize_trace(events: list[dict[str, Any]]) -> dict[str, int]:
    counts = {
        "events": len(events),
        "model_calls": 0,
        "tool_calls": 0,
        "tool_rounds": 0,
        "approvals": 0,
        "errors": 0,
    }
    for event in events:
        name = event.get("event")
        if name == "model_call_start":
            counts["model_calls"] += 1
        elif name == "tool_call_start":
            counts["tool_calls"] += 1
        elif name == "tool_round_start":
            counts["tool_rounds"] += 1
        elif name == "tool_approval_result":
            counts["approvals"] += 1
        elif name in {"run_error", "tool_call_error", "model_call_error", "trace_parse_error"}:
            counts["errors"] += 1
    return counts


def format_trace_report(path: str, events: list[dict[str, Any]], issues: list[TraceIssue]) -> str:
    counts = summarize_trace(events)
    lines = [
        f"Trace: {path}",
        (
            "Events: {events}, model_calls: {model_calls}, tool_rounds: {tool_rounds}, "
            "tool_calls: {tool_calls}, approvals: {approvals}, errors: {errors}"
        ).format(**counts),
    ]
    if not issues:
        lines.append("Result: PASS")
        return "\n".join(lines)

    lines.append("Result: FAIL")
    for issue in issues:
        location = "" if issue.event_index is None else f" @ event {issue.event_index}"
        lines.append(f"- {issue.severity.upper()} {issue.code}{location}: {issue.message}")
    return "\n".join(lines)


def evaluate_trace_paths(paths: list[str], feedback: list[TraceFeedback] | None = None) -> dict[str, Any]:
    issue_counts: Counter[str] = Counter()
    severity_counts: Counter[str] = Counter()
    feedback_counts: Counter[str] = Counter()
    totals: Counter[str] = Counter()
    trace_results = []
    feedback_map = latest_feedback_by_trace(feedback or [])

    for path in paths:
        events = load_trace(path)
        issues = evaluate_trace_events(events)
        counts = summarize_trace(events)
        totals.update(counts)
        for issue in issues:
            issue_counts[issue.code] += 1
            severity_counts[issue.severity] += 1
        trace_results.append(
            {
                "path": path,
                "issues": issues,
                "summary": counts,
                "passed": not issues,
                "feedback": feedback_map.get(canonical_trace_path(path)),
            }
        )
        item_feedback = feedback_map.get(canonical_trace_path(path))
        if item_feedback is not None:
            feedback_counts[item_feedback.rating] += 1

    return {
        "trace_count": len(paths),
        "passed": sum(1 for result in trace_results if result["passed"]),
        "failed": sum(1 for result in trace_results if not result["passed"]),
        "issue_counts": dict(issue_counts),
        "severity_counts": dict(severity_counts),
        "feedback_counts": dict(feedback_counts),
        "totals": dict(totals),
        "traces": trace_results,
    }


def retrospective_recommendations(issue_counts: dict[str, int]) -> list[str]:
    recommendations = []
    for code, count in sorted(issue_counts.items(), key=lambda item: (-item[1], item[0])):
        recommendation = ISSUE_RECOMMENDATIONS.get(
            code,
            "Inspect representative traces and decide whether this belongs in config, a skill, or project guidance.",
        )
        recommendations.append(f"- {code} ({count}): {recommendation}")
    if not recommendations:
        recommendations.append("- No recurring trace issues found. Keep collecting traces and convert future misses into fixtures.")
    return recommendations


def format_retrospective_report(paths: list[str], aggregate: dict[str, Any]) -> str:
    lines = [
        f"Traces analyzed: {aggregate['trace_count']}",
        f"Passed: {aggregate['passed']}, failed: {aggregate['failed']}",
    ]
    totals = aggregate.get("totals", {})
    lines.append(
        (
            "Events: {events}, model_calls: {model_calls}, tool_rounds: {tool_rounds}, "
            "tool_calls: {tool_calls}, approvals: {approvals}, trace_errors: {errors}"
        ).format(
            events=totals.get("events", 0),
            model_calls=totals.get("model_calls", 0),
            tool_rounds=totals.get("tool_rounds", 0),
            tool_calls=totals.get("tool_calls", 0),
            approvals=totals.get("approvals", 0),
            errors=totals.get("errors", 0),
        )
    )

    if paths:
        lines.append("\nTrace sample:")
        for path in paths[:5]:
            lines.append(f"- {path}")

    issue_counts = aggregate.get("issue_counts", {})
    if issue_counts:
        lines.append("\nRecurring issues:")
        for code, count in sorted(issue_counts.items(), key=lambda item: (-item[1], item[0])):
            lines.append(f"- {code}: {count}")
    else:
        lines.append("\nRecurring issues: none")

    feedback_counts = aggregate.get("feedback_counts", {})
    if feedback_counts:
        lines.append("\nHuman feedback:")
        for rating, count in sorted(feedback_counts.items()):
            lines.append(f"- {rating}: {count}")
        failing_feedback = [
            result for result in aggregate.get("traces", [])
            if getattr(result.get("feedback"), "rating", "") == "fail"
        ]
        if failing_feedback:
            lines.append("\nFail-labeled traces:")
            for result in failing_feedback[:5]:
                feedback = result["feedback"]
                note = f" - {feedback.note}" if feedback.note else ""
                lines.append(f"- {result['path']}{note}")

    lines.append("\nSuggested harness follow-ups:")
    lines.extend(retrospective_recommendations(issue_counts))
    return "\n".join(lines)
