#!/usr/bin/env python3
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
        assert first_id == 1
        assert second_id == 2
        rendered = context_state.format_working_notes()
        assert "Investigate context compaction." in rendered
        assert "Keep the final answer concise." in rendered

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

        cleared = context_state.clear_working_notes()
        assert cleared == 2
        assert context_state.format_working_notes() == "No working notes found."
        assert "Compacted conversation summary" in context_state.format_context_state_for_prompt()
        cleared_brief = context_state.clear_work_brief()
        assert cleared_brief == 5
        assert context_state.format_work_brief() == "No work brief found."

    print("context state checks passed")


if __name__ == "__main__":
    main()
