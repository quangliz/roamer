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
    "malformed_eval_fixture_json": "Regenerate fixtures from trace feedback before using them as replay inputs.",
    "invalid_eval_fixture": "Regenerate this fixture from a labeled trace or fill the required fields by hand.",
    "context_health_warning": "Review the work brief, blockers, and scratchpad before relying on this run as a clean eval sample.",
}

ISSUE_HANDOFF_TARGETS = {
    "tool_budget_exhausted": {
        "owner": "agent/agent.py and user config",
        "change": "Inspect tool loop prompts, max_tool_rounds, and whether a narrower skill or tool policy should stop repeated calls.",
        "validation": "Run the original trace fixture plus `python3 agent/agent.py --trace-retrospective`.",
    },
    "missing_final_response": {
        "owner": "agent/agent.py finalization and socket feedback",
        "change": "Ensure every exception, budget, and retry path sends a final user-facing answer before STATE done.",
        "validation": "Run trace reports for failing traces and `make test`.",
    },
    "unsafe_tool_without_approval": {
        "owner": "agent/harness.py tool policy",
        "change": "Tighten local or external tool risk metadata so side effects and sensitive reads require approval.",
        "validation": "Run `python3 scripts/check_harness_policy.py` and inspect a trace containing the tool.",
    },
    "rejected_tool_executed": {
        "owner": "agent/agent.py approval gate",
        "change": "Keep rejected tool calls out of execution and return a clear denial result to the model.",
        "validation": "Run `python3 scripts/check_trace_eval.py` and a trace report for the rejected-tool run.",
    },
    "raw_markdown_table_in_bubble": {
        "owner": "agent/agent.py markdown display formatting",
        "change": "Improve markdown_to_display_text or preserve final-only bubble updates for structured Markdown.",
        "validation": "Run `python3 scripts/check_trace_eval.py` and manually inspect a table response in the bubble.",
    },
    "malformed_trace_json": {
        "owner": "agent/harness.py RunTracer",
        "change": "Inspect trace write atomicity and whether crashes or partial writes can corrupt JSONL lines.",
        "validation": "Run trace report on the source trace and `git diff --check` after the fix.",
    },
    "missing_run_end": {
        "owner": "agent/agent.py run lifecycle",
        "change": "Route early exits, signal handling, and error returns through a traced run_end path.",
        "validation": "Run the original prompt and confirm trace_report no longer flags missing_run_end.",
    },
    "empty_trace": {
        "owner": "agent/harness.py tracing setup",
        "change": "Confirm trace_enabled, trace_dir permissions, and RunTracer initialization before run_start.",
        "validation": "Run one query and verify a non-empty JSONL trace is written.",
    },
    "malformed_eval_fixture_json": {
        "owner": "agent/trace_eval.py fixture export or hand-edited fixture files",
        "change": "Regenerate fixtures from trace feedback or repair malformed JSONL lines before replay.",
        "validation": "Run `python3 agent/agent.py --replay-eval-fixtures`.",
    },
    "invalid_eval_fixture": {
        "owner": "agent/trace_eval.py fixture schema",
        "change": "Require replayable fixtures to keep id, query, source_trace, expected_rating, and list-shaped trajectory fields.",
        "validation": "Run `python3 agent/agent.py --replay-eval-fixtures`.",
    },
    "human_feedback_fail": {
        "owner": "agent prompts, tools, memory, or user-facing workflow",
        "change": "Inspect fail-labeled traces even when structural checks pass; convert repeated feedback into a fixture or policy check.",
        "validation": "Export fixtures with `--export-eval-fixtures` and rerun the handoff after the change.",
    },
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


def _looks_like_trace_path(path: Path) -> bool:
    lowered = path.name.lower()
    if any(marker in lowered for marker in ["feedback", "fixture", "fixtures", "eval"]):
        return False
    try:
        with path.open("r", encoding="utf-8") as f:
            for raw_line in f:
                line = raw_line.strip()
                if not line:
                    continue
                try:
                    item = json.loads(line)
                except json.JSONDecodeError:
                    return True
                return isinstance(item, dict) and "event" in item
    except OSError:
        return False
    return False


def discover_trace_paths(trace_dir: str, limit: int = 20) -> list[str]:
    root = Path(os.path.expanduser(trace_dir))
    if not root.is_dir():
        return []
    paths = sorted(
        (path for path in root.glob("*.jsonl") if path.is_file() and _looks_like_trace_path(path)),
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


def append_latest_trace_feedback(
    trace_dir: str,
    feedback_path: str,
    rating: str,
    note: str = "",
    source: str = "user",
) -> TraceFeedback | None:
    paths = discover_trace_paths(trace_dir, limit=1)
    if not paths:
        return None
    return append_trace_feedback(feedback_path, paths[0], rating, note=note, source=source)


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


def _last_event(events: list[dict[str, Any]], event_name: str) -> dict[str, Any]:
    for event in reversed(events):
        if event.get("event") == event_name:
            return event
    return {}


def trace_to_fixture(path: str, events: list[dict[str, Any]], feedback: TraceFeedback) -> dict[str, Any]:
    run_start = _last_event(events, "run_start")
    run_end = _last_event(events, "run_end")
    tool_calls = [
        {
            "name": event.get("name"),
            "args": event.get("args", {}),
        }
        for event in events
        if event.get("event") == "tool_call_start"
    ]
    policy_decisions = [
        {
            "tool_name": event.get("tool_name"),
            "risk": event.get("risk"),
            "requires_approval": event.get("requires_approval"),
            "reason": event.get("reason"),
        }
        for event in events
        if event.get("event") == "tool_policy_decision"
    ]
    issues = evaluate_trace_events(events)
    return {
        "id": Path(path).stem,
        "source_trace": canonical_trace_path(path),
        "query": run_start.get("query", ""),
        "expected_rating": feedback.rating,
        "feedback_note": feedback.note,
        "feedback_source": feedback.source,
        "feedback_created_at": feedback.created_at,
        "run_status": run_end.get("status", "missing"),
        "response_preview": run_end.get("response_preview", ""),
        "display_preview": run_end.get("display_preview", ""),
        "tool_calls": tool_calls,
        "policy_decisions": policy_decisions,
        "issues": [
            {
                "severity": issue.severity,
                "code": issue.code,
                "message": issue.message,
                "event_index": issue.event_index,
            }
            for issue in issues
        ],
    }


def export_feedback_fixtures(
    trace_paths: list[str],
    feedback: list[TraceFeedback],
    output_path: str,
    ratings: set[str] | None = None,
) -> dict[str, Any]:
    feedback_map = latest_feedback_by_trace(feedback)
    selected_ratings = {normalize_feedback_rating(rating) for rating in (ratings or {"fail"})}
    exported = []
    skipped = 0
    for path in trace_paths:
        canonical = canonical_trace_path(path)
        item_feedback = feedback_map.get(canonical)
        if item_feedback is None or item_feedback.rating not in selected_ratings:
            skipped += 1
            continue
        events = load_trace(path)
        exported.append(trace_to_fixture(path, events, item_feedback))

    target = Path(os.path.expanduser(output_path))
    target.parent.mkdir(parents=True, exist_ok=True)
    with target.open("w", encoding="utf-8") as f:
        for item in exported:
            f.write(json.dumps(item, ensure_ascii=False) + "\n")

    return {
        "output_path": str(target),
        "exported": len(exported),
        "skipped": skipped,
        "ratings": sorted(selected_ratings),
    }


def load_eval_fixtures(path: str) -> list[dict[str, Any]]:
    fixtures: list[dict[str, Any]] = []
    with open(os.path.expanduser(path), "r", encoding="utf-8") as f:
        for line_number, raw_line in enumerate(f, start=1):
            line = raw_line.strip()
            if not line:
                continue
            try:
                item = json.loads(line)
            except json.JSONDecodeError as e:
                fixtures.append(
                    {
                        "id": f"line-{line_number}",
                        "_fixture_load_error": "malformed_eval_fixture_json",
                        "_fixture_line": line_number,
                        "_fixture_error": str(e),
                    }
                )
                continue
            if isinstance(item, dict):
                item.setdefault("_fixture_line", line_number)
                fixtures.append(item)
            else:
                fixtures.append(
                    {
                        "id": f"line-{line_number}",
                        "_fixture_load_error": "invalid_eval_fixture",
                        "_fixture_line": line_number,
                        "_fixture_error": "Fixture line is not a JSON object.",
                    }
                )
    return fixtures


def validate_eval_fixture(fixture: dict[str, Any], index: int | None = None) -> list[TraceIssue]:
    issues: list[TraceIssue] = []
    location = fixture.get("_fixture_line", index)

    load_error = fixture.get("_fixture_load_error")
    if load_error:
        issues.append(
            TraceIssue(
                "error",
                str(load_error),
                str(fixture.get("_fixture_error") or "Fixture could not be loaded."),
                location,
            )
        )
        return issues

    required_text_fields = ["id", "query", "source_trace", "expected_rating"]
    for field in required_text_fields:
        value = fixture.get(field)
        if not isinstance(value, str) or not value.strip():
            issues.append(
                TraceIssue(
                    "error",
                    "invalid_eval_fixture",
                    f"Fixture field {field!r} must be a non-empty string.",
                    location,
                )
            )

    rating = normalize_feedback_rating(str(fixture.get("expected_rating", "")))
    if rating == "unknown":
        issues.append(
            TraceIssue(
                "warning",
                "invalid_eval_fixture",
                "Fixture expected_rating should usually be pass or fail for replay gates.",
                location,
            )
        )

    for field in ["tool_calls", "policy_decisions", "issues"]:
        if field in fixture and not isinstance(fixture.get(field), list):
            issues.append(
                TraceIssue(
                    "error",
                    "invalid_eval_fixture",
                    f"Fixture field {field!r} must be a list when present.",
                    location,
                )
            )

    if rating == "fail" and not fixture.get("feedback_note") and not fixture.get("issues"):
        issues.append(
            TraceIssue(
                "warning",
                "invalid_eval_fixture",
                "Fail-labeled fixture has neither feedback_note nor structural issues.",
                location,
            )
        )

    return issues


def replay_eval_fixtures(fixtures: list[dict[str, Any]], limit: int = 0) -> dict[str, Any]:
    selected = fixtures[:limit] if limit and limit > 0 else fixtures
    rating_counts: Counter[str] = Counter()
    issue_counts: Counter[str] = Counter()
    severity_counts: Counter[str] = Counter()
    results = []

    for index, fixture in enumerate(selected, start=1):
        fixture_issues = validate_eval_fixture(fixture, index=index)
        for issue in fixture_issues:
            issue_counts[issue.code] += 1
            severity_counts[issue.severity] += 1
        rating = normalize_feedback_rating(str(fixture.get("expected_rating", "unknown")))
        rating_counts[rating] += 1
        results.append(
            {
                "id": str(fixture.get("id") or f"fixture-{index}"),
                "query": str(fixture.get("query") or ""),
                "expected_rating": rating,
                "source_trace": str(fixture.get("source_trace") or ""),
                "status": "failed" if any(issue.severity == "error" for issue in fixture_issues) else "ready",
                "issues": fixture_issues,
            }
        )

    return {
        "fixture_count": len(selected),
        "ready": sum(1 for result in results if result["status"] == "ready"),
        "failed": sum(1 for result in results if result["status"] == "failed"),
        "rating_counts": dict(rating_counts),
        "issue_counts": dict(issue_counts),
        "severity_counts": dict(severity_counts),
        "results": results,
        "mode": "dry_run",
    }


def format_replay_report(fixture_path: str, replay: dict[str, Any]) -> str:
    lines = [
        f"Eval fixtures: {fixture_path}",
        f"Mode: {replay.get('mode', 'dry_run')} (validate replay inputs; no model or tools executed)",
        f"Fixtures analyzed: {replay['fixture_count']}",
        f"Ready: {replay['ready']}, failed: {replay['failed']}",
    ]

    rating_counts = replay.get("rating_counts", {})
    if rating_counts:
        ratings = ", ".join(f"{rating}: {count}" for rating, count in sorted(rating_counts.items()))
        lines.append(f"Expected ratings: {ratings}")

    issue_counts = replay.get("issue_counts", {})
    if issue_counts:
        lines.append("\nFixture issues:")
        for code, count in sorted(issue_counts.items(), key=lambda item: (-item[1], item[0])):
            lines.append(f"- {code}: {count}")

    failed_results = [result for result in replay.get("results", []) if result.get("issues")]
    if failed_results:
        lines.append("\nReplay sample:")
        for result in failed_results[:5]:
            lines.append(f"- {result['id']}: {result['query'][:80] or '(no query)'}")
            for issue in result["issues"][:3]:
                location = "" if issue.event_index is None else f" line {issue.event_index}"
                lines.append(f"  {issue.severity.upper()} {issue.code}{location}: {issue.message}")

    if not issue_counts:
        lines.append("\nReplay sample: all fixtures are structurally ready.")

    return "\n".join(lines)


def _format_counts(counts: dict[str, int]) -> str:
    if not counts:
        return "none"
    return ", ".join(f"{key}: {value}" for key, value in sorted(counts.items()))


def _rank_handoff_codes(aggregate: dict[str, Any], replay: dict[str, Any] | None = None) -> list[tuple[str, int]]:
    counts: Counter[str] = Counter(aggregate.get("issue_counts", {}))
    if replay:
        counts.update(replay.get("issue_counts", {}))
    fail_feedback = int(aggregate.get("feedback_counts", {}).get("fail", 0))
    if fail_feedback:
        counts["human_feedback_fail"] += fail_feedback
    return sorted(counts.items(), key=lambda item: (-item[1], item[0]))


def format_harness_handoff(
    paths: list[str],
    aggregate: dict[str, Any],
    fixture_path: str = "",
    replay: dict[str, Any] | None = None,
    generated_at: str | None = None,
) -> str:
    generated = generated_at or _utc_now()
    lines = [
        "# Roamer Harness Handoff",
        "",
        f"Generated: {generated}",
        "",
        "## Purpose",
        "",
        "Turn recent Roamer traces, human feedback, and eval fixtures into a reviewed harness change set.",
        "This handoff is deterministic: it does not call the model, execute tools, or modify the harness by itself.",
        "",
        "## Evidence",
        "",
        f"- Traces analyzed: {aggregate.get('trace_count', 0)}",
        f"- Trace pass/fail: {aggregate.get('passed', 0)} passed, {aggregate.get('failed', 0)} failed",
        f"- Trace issues: {_format_counts(aggregate.get('issue_counts', {}))}",
        f"- Human feedback: {_format_counts(aggregate.get('feedback_counts', {}))}",
    ]

    totals = aggregate.get("totals", {})
    if totals:
        lines.append(
            "- Trajectory totals: "
            f"events={totals.get('events', 0)}, "
            f"model_calls={totals.get('model_calls', 0)}, "
            f"tool_rounds={totals.get('tool_rounds', 0)}, "
            f"tool_calls={totals.get('tool_calls', 0)}, "
            f"approvals={totals.get('approvals', 0)}"
        )

    if fixture_path or replay:
        lines.extend(["", "## Fixture Gate", ""])
        if fixture_path:
            lines.append(f"- Fixture path: {fixture_path}")
        if replay:
            lines.extend(
                [
                    f"- Mode: {replay.get('mode', 'dry_run')}",
                    f"- Fixtures analyzed: {replay.get('fixture_count', 0)}",
                    f"- Fixture readiness: {replay.get('ready', 0)} ready, {replay.get('failed', 0)} failed",
                    f"- Expected ratings: {_format_counts(replay.get('rating_counts', {}))}",
                    f"- Fixture issues: {_format_counts(replay.get('issue_counts', {}))}",
                ]
            )

    sample_paths = paths[:5]
    if sample_paths:
        lines.extend(["", "## Trace Sample", ""])
        for path in sample_paths:
            lines.append(f"- {path}")

    failing_feedback = [
        result for result in aggregate.get("traces", [])
        if getattr(result.get("feedback"), "rating", "") == "fail"
    ]
    if failing_feedback:
        lines.extend(["", "## Human Feedback To Preserve", ""])
        for result in failing_feedback[:5]:
            feedback = result["feedback"]
            note = feedback.note or "(no note)"
            lines.append(f"- {result['path']}: {note}")

    ranked_codes = _rank_handoff_codes(aggregate, replay)
    lines.extend(["", "## Ranked Harness Changes", ""])
    if not ranked_codes:
        lines.append("- No failing evidence yet. Keep collecting traces, feedback labels, and replayable fixtures.")
    for rank, (code, count) in enumerate(ranked_codes, start=1):
        target = ISSUE_HANDOFF_TARGETS.get(
            code,
            {
                "owner": "unknown",
                "change": "Inspect representative traces and decide whether this belongs in config, a skill, project guidance, or the core loop.",
                "validation": "Add or replay a fixture that captures the observed behavior.",
            },
        )
        lines.extend(
            [
                f"{rank}. {code} ({count})",
                f"   Owner: {target['owner']}",
                f"   Change: {target['change']}",
                f"   Validation: {target['validation']}",
            ]
        )

    lines.extend(
        [
            "",
            "## Suggested Validation",
            "",
            "- `python3 scripts/check_trace_eval.py`",
            "- `python3 agent/agent.py --trace-retrospective`",
            "- `python3 agent/agent.py --replay-eval-fixtures`",
            "- `make test`",
            "",
            "## Automation Boundary",
            "",
            "Use this as a reviewed handoff. Do not automatically apply changes until the evidence, expected behavior, and validation path are clear.",
        ]
    )
    return "\n".join(lines)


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

        if name == "context_health_collected":
            status = str(event.get("status", "pass"))
            if status == "warn":
                issues.append(
                    TraceIssue(
                        "warning",
                        "context_health_warning",
                        f"Run started with {int(event.get('issue_count') or 0)} context-health warning(s).",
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


def _preview_query(events: list[dict[str, Any]], max_chars: int = 80) -> str:
    run_start = _last_event(events, "run_start")
    query = str(run_start.get("query") or "").strip()
    if len(query) <= max_chars:
        return query
    return query[: max_chars - 3].rstrip() + "..."


def format_recent_trace_summary(
    trace_dir: str,
    feedback_path: str = "",
    limit: int = 5,
) -> str:
    paths = discover_trace_paths(trace_dir, limit=limit)
    feedback = load_trace_feedback(feedback_path) if feedback_path else []
    feedback_map = latest_feedback_by_trace(feedback)
    aggregate = evaluate_trace_paths(paths, feedback=feedback)

    lines = [
        "# Roamer Recent Traces",
        "",
        f"Trace dir: {os.path.expanduser(trace_dir)}",
        f"Limit: {max(1, int(limit))}",
        f"Analyzed: {aggregate.get('trace_count', 0)}",
        f"Passed: {aggregate.get('passed', 0)}, failed: {aggregate.get('failed', 0)}",
    ]
    totals = aggregate.get("totals", {})
    if totals:
        lines.append(
            "Totals: "
            f"events={totals.get('events', 0)}, "
            f"model_calls={totals.get('model_calls', 0)}, "
            f"tool_rounds={totals.get('tool_rounds', 0)}, "
            f"tool_calls={totals.get('tool_calls', 0)}, "
            f"approvals={totals.get('approvals', 0)}, "
            f"errors={totals.get('errors', 0)}"
        )

    issue_counts = aggregate.get("issue_counts", {})
    lines.append("Issues: " + _format_counts(issue_counts))
    feedback_counts = aggregate.get("feedback_counts", {})
    if feedback_counts:
        lines.append("Feedback: " + _format_counts(feedback_counts))

    lines.extend(["", "## Recent Runs", ""])
    if not paths:
        lines.append("- none")
    for result in aggregate.get("traces", []):
        path = result["path"]
        events = load_trace(path)
        summary = result.get("summary", {})
        issues = result.get("issues", [])
        status = "PASS" if not issues else "FAIL"
        query = _preview_query(events) or "(no query)"
        basename = Path(path).name
        lines.append(
            f"- {status} {basename}: {query} "
            f"(events={summary.get('events', 0)}, tools={summary.get('tool_calls', 0)}, "
            f"approvals={summary.get('approvals', 0)})"
        )
        if issues:
            codes = ", ".join(issue.code for issue in issues[:3])
            if len(issues) > 3:
                codes += f", +{len(issues) - 3} more"
            lines.append(f"  Issues: {codes}")
        feedback = feedback_map.get(canonical_trace_path(path))
        if feedback:
            note = f" - {feedback.note}" if feedback.note else ""
            lines.append(f"  Feedback: {feedback.rating}{note}")

    lines.extend(["", "## Suggested Next Step", ""])
    if issue_counts:
        top_code = sorted(issue_counts.items(), key=lambda item: (-item[1], item[0]))[0][0]
        recommendation = ISSUE_RECOMMENDATIONS.get(
            top_code,
            "Inspect representative traces and decide whether this belongs in config, a skill, or project guidance.",
        )
        lines.append(f"- Review `{top_code}`: {recommendation}")
    else:
        lines.append("- Keep collecting traces; label misses with `--trace-feedback` when a run is wrong.")
    lines.append("- Use `python3 agent/agent.py --trace-retrospective` for a deeper aggregate report.")
    return "\n".join(lines)
