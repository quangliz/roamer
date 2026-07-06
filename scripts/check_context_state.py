#!/usr/bin/env python3
import json
import os
import sys
import tempfile

ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT_DIR)
sys.path.insert(0, os.path.join(ROOT_DIR, "agent"))

import agent
import context_state
from langchain_core.messages import AIMessage, HumanMessage


def main():
    with tempfile.TemporaryDirectory() as tmp:
        agent.HISTORY_PATH = os.path.join(tmp, "history.json")
        context_state.WORKING_NOTES_PATH = os.path.join(tmp, "working_notes.json")

        first_id = context_state.add_working_note("Investigate context compaction.", source="test")
        second_id = context_state.add_working_note("Keep the final answer concise.", source="test")
        cli_id = context_state.add_working_note("Remember this from launcher.", source="cli")
        assert first_id == 1
        assert second_id == 2
        assert cli_id == 3
        rendered = context_state.format_working_notes()
        assert "Investigate context compaction." in rendered
        assert "Keep the final answer concise." in rendered
        assert "(cli): Remember this from launcher." in rendered

        assert context_state.format_work_brief() == "No work brief found."
        focus = context_state.set_work_focus("Prepare a release brief for Roamer.")
        assert focus == "Prepare a release brief for Roamer."
        task_id = context_state.add_work_item("task", "Collect validation commands.", status="open")
        blocker_id = context_state.add_work_item("blocker", "Need DISPLAY for live smoke.", status="open")
        decision_id = context_state.add_work_item("decision", "Keep work state short-term.", status="noted")
        link_id = context_state.add_work_item("link", "Roadmap: docs/harness-roadmap.md", status="noted")
        assert [task_id, blocker_id, decision_id, link_id] == [1, 2, 3, 4]
        assert context_state.update_work_item(task_id, "done")
        brief = context_state.format_work_brief()
        assert "Focus: Prepare a release brief for Roamer." in brief
        assert "[1] (done) Collect validation commands." in brief
        assert "[2] (open) Need DISPLAY for live smoke." in brief
        assert "[3] (noted) Keep work state short-term." in brief
        assert "[4] (noted) Roadmap: docs/harness-roadmap.md" in brief
        proposal = context_state.format_work_brief_proposal(
            "\n".join([
                "focus: Finish the work brief proposal",
                "task: Add CLI smoke coverage",
                "blocker: Need real traces for model-scored evals",
                "decision: Keep proposal review-only",
                "link: Roadmap | docs/harness-roadmap.md",
                "- [x] Existing task done",
            ]),
            current_brief=brief,
        )
        assert "# Roamer Work Brief Proposal" in proposal
        assert "Focus: Finish the work brief proposal" in proposal
        assert "Task: Add CLI smoke coverage" in proposal
        assert "Blocker: Need real traces for model-scored evals" in proposal
        assert "Decision: Keep proposal review-only" in proposal
        assert "Link: Roadmap -> docs/harness-roadmap.md" in proposal
        assert "--add-work-task 'Add CLI smoke coverage'" in proposal
        assert "Completed task notes were detected" in proposal
        no_infer = context_state.propose_work_brief_updates("A plain answer with no markers.", infer_focus=False)
        assert not context_state.work_brief_proposal_has_updates(no_infer)

        context_state.add_work_item("task", "Keep one open task for health checks.", status="open")
        health = context_state.evaluate_context_health(max_open_tasks=0)
        assert health["status"] == "warn"
        assert health["counts"]["open_blockers"] == 1
        assert any(issue["code"] == "open_blockers" for issue in health["issues"])
        assert any(issue["code"] == "too_many_open_tasks" for issue in health["issues"])
        report = context_state.format_context_health_report(health)
        assert "Context health: WARN" in report
        assert "open_blockers" in report
        recap = context_state.format_session_recap()
        assert "# Roamer Session Recap" in recap
        assert "Context health: WARN" in recap
        assert "Focus: Prepare a release brief for Roamer." in recap
        assert "Need DISPLAY for live smoke." in recap
        assert "Resolve or clarify the open blocker" in recap

        messages = []
        for idx in range(6):
            messages.append(HumanMessage(content=f"user turn {idx}"))
            messages.append(AIMessage(content=f"assistant turn {idx}"))
        agent.save_history(messages, max_messages=4, summary_max_entries=6)

        loaded = agent.load_history(max_messages=4)
        assert len(loaded) == 4
        assert loaded[0].content == "user turn 4"
        prompt_context = context_state.format_context_state_for_prompt()
        assert "Work brief" in prompt_context
        assert "Compacted conversation summary" in prompt_context
        assert "user turn 3" in prompt_context
        assert "Working notes" in prompt_context
        recap_with_history = context_state.format_session_recap()
        assert "Compacted conversation summary:" in recap_with_history
        assert "Working notes:" in recap_with_history
        assert "assistant turn 3" in recap_with_history

        with open(agent.HISTORY_PATH, "w", encoding="utf-8") as f:
            json.dump(
                [
                    {"role": "human", "content": "manual compact user 0"},
                    {"role": "ai", "content": "manual compact assistant 0"},
                    {"role": "human", "content": "manual compact user 1"},
                    {"role": "ai", "content": "manual compact assistant 1"},
                    {"role": "human", "content": "manual compact user 2"},
                ],
                f,
            )
        compact_result = agent.compact_history(keep_messages=2, summary_max_entries=8)
        assert compact_result["before"] == 5
        assert compact_result["after"] == 2
        assert compact_result["compacted"] == 3
        assert compact_result["summary_entries"] == 3
        compact_report = agent.format_compact_history_report(compact_result)
        assert "# Roamer Context Compact" in compact_report
        assert "Messages retained: 2" in compact_report
        with open(agent.HISTORY_PATH, "r", encoding="utf-8") as f:
            retained_history = json.load(f)
        assert [item["content"] for item in retained_history] == [
            "manual compact assistant 1",
            "manual compact user 2",
        ]
        prompt_after_manual_compact = context_state.format_context_state_for_prompt()
        assert "manual compact user 0" in prompt_after_manual_compact

        proposal_path = os.path.join(tmp, "proposal.md")
        proposal_json_path = os.path.join(tmp, "proposal.json")
        config = {
            "work_brief_auto_proposal_enabled": True,
            "work_brief_proposal_path": proposal_path,
            "work_brief_proposal_json_path": proposal_json_path,
        }
        assert agent.maybe_write_turn_work_brief_proposal(config, "hello", "Plain answer.") == ""
        assert not os.path.exists(proposal_path)
        assert not os.path.exists(proposal_json_path)
        written = agent.maybe_write_turn_work_brief_proposal(
            config,
            "plan release",
            "task: Run final validation\ndecision: Keep proposal review-only",
        )
        assert written == proposal_path
        with open(proposal_path, "r", encoding="utf-8") as f:
            proposal_file = f.read()
        assert "Task: Run final validation" in proposal_file
        assert "Decision: Keep proposal review-only" in proposal_file
        assert os.path.exists(proposal_json_path)
        counts = context_state.apply_work_brief_proposal(
            context_state.load_work_brief_proposal(proposal_json_path)
        )
        assert counts["tasks"] == 1
        assert counts["decisions"] == 1
        applied_brief = context_state.format_work_brief()
        assert "Run final validation" in applied_brief
        assert "Keep proposal review-only" in applied_brief

        cleared = context_state.clear_working_notes()
        assert cleared == 3
        assert context_state.format_working_notes() == "No working notes found."
        assert "Compacted conversation summary" in context_state.format_context_state_for_prompt()
        cleared_brief = context_state.clear_work_brief()
        assert cleared_brief == 8
        assert context_state.format_work_brief() == "No work brief found."

        context_state.set_work_focus("Original stale-check focus.")
        stale_md_path = os.path.join(tmp, "stale-proposal.md")
        stale_json_path = os.path.join(tmp, "stale-proposal.json")
        stale_result = context_state.write_work_brief_proposal_files(
            stale_md_path,
            stale_json_path,
            "focus: Forced stale-check focus\ntask: Apply only with force",
            current_brief=context_state.format_work_brief(),
        )
        assert stale_result["written"]
        context_state.set_work_focus("Changed stale-check focus.")
        try:
            context_state.apply_work_brief_proposal(
                context_state.load_work_brief_proposal(stale_json_path)
            )
            assert False, "stale work brief proposal should be rejected"
        except ValueError as e:
            assert "work brief changed" in str(e)
        forced_counts = context_state.apply_work_brief_proposal(
            context_state.load_work_brief_proposal(stale_json_path),
            allow_stale=True,
        )
        assert forced_counts["focus"] == 1
        assert forced_counts["tasks"] == 1
        forced_brief = context_state.format_work_brief()
        assert "Focus: Forced stale-check focus" in forced_brief
        assert "Apply only with force" in forced_brief
        assert context_state.clear_work_brief() == 2

    print("context state checks passed")


if __name__ == "__main__":
    main()
