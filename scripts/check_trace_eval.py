#!/usr/bin/env python3
import json
import os
import sys
import tempfile

ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT_DIR, "agent"))

from trace_eval import (
    append_latest_trace_feedback,
    append_trace_feedback,
    discover_trace_paths,
    evaluate_trace_events,
    evaluate_trace_paths,
    export_feedback_fixtures,
    format_harness_handoff,
    format_recent_trace_summary,
    format_replay_report,
    format_retrospective_report,
    format_trace_report,
    load_eval_fixtures,
    load_trace,
    load_trace_feedback,
    normalize_feedback_rating,
    replay_eval_fixtures,
    retrospective_recommendations,
    summarize_trace,
)


def write_trace(path, events):
    with open(path, "w", encoding="utf-8") as f:
        for event in events:
            f.write(json.dumps(event) + "\n")


def codes(issues):
    return {issue.code for issue in issues}


def main():
    ok_events = [
        {"event": "run_start", "query": "hello"},
        {"event": "model_call_start"},
        {"event": "model_call_end", "tool_calls": 0},
        {"event": "run_end", "status": "ok", "response_chars": 12, "display_preview": "hello"},
    ]
    assert evaluate_trace_events(ok_events) == []
    assert summarize_trace(ok_events)["model_calls"] == 1

    missing_final = [
        {"event": "run_start"},
        {"event": "run_end", "status": "ok", "response_chars": 0},
    ]
    assert "missing_final_response" in codes(evaluate_trace_events(missing_final))

    exhausted = [
        {"event": "run_start"},
        {"event": "tool_round_start"},
        {"event": "tool_budget_exhausted"},
        {"event": "run_end", "status": "ok", "response_chars": 20},
    ]
    assert "tool_budget_exhausted" in codes(evaluate_trace_events(exhausted))

    unhealthy_context = [
        {"event": "run_start"},
        {"event": "context_health_collected", "status": "warn", "issue_count": 2},
        {"event": "run_end", "status": "ok", "response_chars": 20},
    ]
    assert "context_health_warning" in codes(evaluate_trace_events(unhealthy_context))

    unsafe = [
        {"event": "run_start"},
        {
            "event": "tool_policy_decision",
            "tool_name": "write_file",
            "risk": "side_effect",
            "requires_approval": False,
        },
        {"event": "run_end", "status": "ok", "response_chars": 20},
    ]
    assert "unsafe_tool_without_approval" in codes(evaluate_trace_events(unsafe))

    rejected_then_started = [
        {"event": "run_start"},
        {"event": "tool_approval_result", "name": "write_file", "approved": False},
        {"event": "tool_call_start", "name": "write_file"},
        {"event": "run_end", "status": "ok", "response_chars": 20},
    ]
    assert "rejected_tool_executed" in codes(evaluate_trace_events(rejected_then_started))

    malformed_display = [
        {"event": "run_start"},
        {"event": "run_end", "status": "ok", "response_chars": 20, "display_preview": "| --- | --- |"},
    ]
    assert "raw_markdown_table_in_bubble" in codes(evaluate_trace_events(malformed_display))

    no_end = [{"event": "run_start"}]
    assert "missing_run_end" in codes(evaluate_trace_events(no_end))
    assert normalize_feedback_rating("good") == "pass"
    assert normalize_feedback_rating("bad") == "fail"
    assert normalize_feedback_rating("wat") == "unknown"

    with tempfile.TemporaryDirectory() as tmpdir:
        trace_path = os.path.join(tmpdir, "ok.jsonl")
        write_trace(trace_path, ok_events)

        # Add a sleep to ensure mtime is strictly greater for bad.jsonl
        import time
        time.sleep(0.01)

        loaded = load_trace(trace_path)
        assert loaded == ok_events
        report = format_trace_report(trace_path, loaded, evaluate_trace_events(loaded))
        assert "Result: PASS" in report
        assert discover_trace_paths(tmpdir, limit=1) == [trace_path]

        bad_path = os.path.join(tmpdir, "bad.jsonl")
        with open(bad_path, "w", encoding="utf-8") as f:
            f.write("{bad json\n")
        assert "malformed_trace_json" in codes(evaluate_trace_events(load_trace(bad_path)))

        feedback_path = os.path.join(tmpdir, "feedback.jsonl")
        feedback = append_trace_feedback(feedback_path, bad_path, "bad", note="Bad tool path.")
        assert feedback.rating == "fail"
        latest_feedback_path = os.path.join(tmpdir, "latest_feedback.jsonl")
        latest_feedback = append_latest_trace_feedback(tmpdir, latest_feedback_path, "good", note="Latest is good.")
        assert latest_feedback is not None
        assert latest_feedback.rating == "pass"
        assert latest_feedback.note == "Latest is good."
        assert latest_feedback.trace_path.endswith("bad.jsonl")
        assert append_latest_trace_feedback(os.path.join(tmpdir, "missing"), latest_feedback_path, "bad") is None
        loaded_feedback = load_trace_feedback(feedback_path)
        assert len(loaded_feedback) == 1
        assert loaded_feedback[0].note == "Bad tool path."

        aggregate = evaluate_trace_paths([trace_path, bad_path], feedback=loaded_feedback)
        assert aggregate["trace_count"] == 2
        assert aggregate["passed"] == 1
        assert aggregate["failed"] == 1
        assert aggregate["issue_counts"]["malformed_trace_json"] == 1
        assert aggregate["feedback_counts"]["fail"] == 1
        retro = format_retrospective_report([trace_path, bad_path], aggregate)
        assert "Suggested harness follow-ups" in retro
        assert "malformed_trace_json" in retro
        assert "Human feedback" in retro
        assert "Bad tool path." in retro
        assert retrospective_recommendations({})[0].startswith("- No recurring")

        recent = format_recent_trace_summary(tmpdir, feedback_path=feedback_path, limit=5)
        assert "# Roamer Recent Traces" in recent
        assert "Analyzed: 2" in recent
        assert "Passed: 1, failed: 1" in recent
        assert "bad.jsonl" in recent
        assert "malformed_trace_json" in recent
        assert "Feedback: fail - Bad tool path." in recent
        assert "--trace-retrospective" in recent

        fixture_path = os.path.join(tmpdir, "fixtures.jsonl")
        export_result = export_feedback_fixtures(
            [trace_path, bad_path],
            loaded_feedback,
            fixture_path,
            ratings={"fail"},
        )
        assert export_result["exported"] == 1
        with open(fixture_path, "r", encoding="utf-8") as f:
            fixtures = [json.loads(line) for line in f if line.strip()]
        assert len(fixtures) == 1
        assert fixtures[0]["expected_rating"] == "fail"
        assert fixtures[0]["feedback_note"] == "Bad tool path."
        assert fixtures[0]["source_trace"].endswith("bad.jsonl")
        assert fixtures[0]["issues"][0]["code"] == "malformed_trace_json"

        replay = replay_eval_fixtures([dict(fixtures[0], query="repair malformed trace handling")])
        assert replay["fixture_count"] == 1
        assert replay["ready"] == 1
        replay_report = format_replay_report(fixture_path, replay)
        assert "Mode: dry_run" in replay_report
        assert "Ready: 1, failed: 0" in replay_report

        broken_fixture_path = os.path.join(tmpdir, "broken_fixtures.jsonl")
        with open(broken_fixture_path, "w", encoding="utf-8") as f:
            f.write("{bad json\n")
            f.write(json.dumps({"id": "missing-query", "expected_rating": "pass"}) + "\n")
        broken_fixtures = load_eval_fixtures(broken_fixture_path)
        broken_replay = replay_eval_fixtures(broken_fixtures)
        assert broken_replay["failed"] == 2
        assert broken_replay["issue_counts"]["malformed_eval_fixture_json"] == 1
        assert broken_replay["issue_counts"]["invalid_eval_fixture"] >= 1
        handoff = format_harness_handoff(
            [trace_path, bad_path],
            aggregate,
            fixture_path=fixture_path,
            replay=broken_replay,
            generated_at="2026-07-06T00:00:00Z",
        )
        assert "# Roamer Harness Handoff" in handoff
        assert "Human Feedback To Preserve" in handoff
        assert "malformed_trace_json" in handoff
        assert "Fixture Gate" in handoff
        assert "malformed_eval_fixture_json" in handoff
        assert "Suggested Validation" in handoff

    print("trace eval checks passed")


if __name__ == "__main__":
    main()
