#!/usr/bin/env python3
import os
import shutil
import subprocess
import sys
import tempfile


ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def run(cmd, **kwargs):
    return subprocess.run(cmd, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **kwargs)


def main():
    with tempfile.TemporaryDirectory() as tmp:
        install_dir = os.path.join(tmp, ".roamer")
        bin_dir = os.path.join(install_dir, "bin")
        agent_dir = os.path.join(install_dir, "agent")
        os.makedirs(bin_dir)
        os.makedirs(agent_dir)

        launcher = os.path.join(bin_dir, "roamer-ask")
        shutil.copy2(os.path.join(ROOT_DIR, "roamer-ask"), launcher)

        fake_agent = os.path.join(agent_dir, "agent.py")
        with open(fake_agent, "w", encoding="utf-8") as f:
            f.write(
                "import json, sys\n"
                "print(json.dumps(sys.argv[1:]))\n"
            )

        help_result = run([launcher, "--help"])
        assert help_result.returncode == 0, help_result.stdout
        assert "--mode chat|assist|act" in help_result.stdout
        assert "--choose-mode" in help_result.stdout
        assert "--harness-components" in help_result.stdout
        assert "--session-recap" in help_result.stdout
        assert "--commands" in help_result.stdout
        assert "--recent-traces" in help_result.stdout
        assert "--skills" in help_result.stdout
        assert "--mcp-tools" in help_result.stdout
        assert "--workspace-diff" in help_result.stdout
        assert "--compact-history" in help_result.stdout

        invalid_result = run([launcher, "--backend", "cli", "--mode", "launch"])
        assert invalid_result.returncode == 2, invalid_result.stdout
        assert "Unknown run mode" in invalid_result.stdout

        quick_components = run([launcher, "--harness-components"])
        assert quick_components.returncode == 0, quick_components.stdout
        assert '"--harness-components"' in quick_components.stdout
        assert "Ask Clawd:" not in quick_components.stdout

        quick_status = run([launcher, "--harness-status"])
        assert quick_status.returncode == 0, quick_status.stdout
        assert '"--harness-status"' in quick_status.stdout
        assert "Ask Clawd:" not in quick_status.stdout

        quick_policy = run([launcher, "--tool-policy"])
        assert quick_policy.returncode == 0, quick_policy.stdout
        assert '"--tool-policy"' in quick_policy.stdout
        assert "Ask Clawd:" not in quick_policy.stdout

        quick_skills = run([launcher, "--skills"])
        assert quick_skills.returncode == 0, quick_skills.stdout
        assert '"--skills"' in quick_skills.stdout
        assert "Ask Clawd:" not in quick_skills.stdout

        quick_mcp_tools = run([launcher, "--mcp-tools"])
        assert quick_mcp_tools.returncode == 0, quick_mcp_tools.stdout
        assert '"--mcp-tools"' in quick_mcp_tools.stdout
        assert "Ask Clawd:" not in quick_mcp_tools.stdout

        quick_diff = run([launcher, "--workspace-diff"])
        assert quick_diff.returncode == 0, quick_diff.stdout
        assert '"--workspace-diff"' in quick_diff.stdout
        assert "Ask Clawd:" not in quick_diff.stdout

        quick_traces = run([launcher, "--recent-traces"])
        assert quick_traces.returncode == 0, quick_traces.stdout
        assert '"--recent-traces"' in quick_traces.stdout
        assert "Ask Clawd:" not in quick_traces.stdout

        quick_work = run([launcher, "--work-brief"])
        assert quick_work.returncode == 0, quick_work.stdout
        assert '"--work-brief"' in quick_work.stdout

        quick_recap = run([launcher, "--session-recap"])
        assert quick_recap.returncode == 0, quick_recap.stdout
        assert '"--session-recap"' in quick_recap.stdout

        quick_commands = run([launcher, "--commands"])
        assert quick_commands.returncode == 0, quick_commands.stdout
        assert "# Roamer Prompt Commands" in quick_commands.stdout
        assert "/note <text>" in quick_commands.stdout
        assert '"--query"' not in quick_commands.stdout
        assert "Ask Clawd:" not in quick_commands.stdout

        quick_compact = run([launcher, "--compact-history"])
        assert quick_compact.returncode == 0, quick_compact.stdout
        assert '"--compact-history"' in quick_compact.stdout
        assert "Ask Clawd:" not in quick_compact.stdout

        conflicting_actions = run([launcher, "--harness-status", "--context-health"])
        assert conflicting_actions.returncode == 2, conflicting_actions.stdout
        assert "Only one quick action" in conflicting_actions.stdout

        explicit = run(
            [launcher, "--mode", "chat", "--backend", "cli"],
            input="Think with me\n",
        )
        assert explicit.returncode == 0, explicit.stdout
        assert '"--query", "Think with me", "--mode", "chat"' in explicit.stdout

        env = os.environ.copy()
        env["ROAMER_INPUT_BACKEND"] = "cli"
        env["ROAMER_RUN_MODE"] = "act"
        from_env = run([launcher], env=env, input="Do the thing\n")
        assert from_env.returncode == 0, from_env.stdout
        assert '"--query", "Do the thing", "--mode", "act"' in from_env.stdout

        no_mode = run([launcher, "--backend", "cli"], input="Default mode\n")
        assert no_mode.returncode == 0, no_mode.stdout
        assert '"--mode"' not in no_mode.stdout

        chosen = run([launcher, "--backend", "cli", "--choose-mode"], input="chat\nThink safely\n")
        assert chosen.returncode == 0, chosen.stdout
        assert '"--query", "Think safely", "--mode", "chat"' in chosen.stdout

        invalid_chosen = run([launcher, "--backend", "cli", "--choose-mode"], input="launch\nNope\n")
        assert invalid_chosen.returncode == 2, invalid_chosen.stdout
        assert "Unknown run mode" in invalid_chosen.stdout
        assert '"--query"' not in invalid_chosen.stdout

        slash_status = run([launcher, "--backend", "cli"], input="/status\n")
        assert slash_status.returncode == 0, slash_status.stdout
        assert '"--harness-status"' in slash_status.stdout
        assert '"--query"' not in slash_status.stdout

        slash_components = run([launcher, "--backend", "cli"], input="/components\n")
        assert slash_components.returncode == 0, slash_components.stdout
        assert '"--harness-components"' in slash_components.stdout
        assert '"--query"' not in slash_components.stdout

        slash_harness = run([launcher, "--backend", "cli"], input="/harness\n")
        assert slash_harness.returncode == 0, slash_harness.stdout
        assert '"--harness-components"' in slash_harness.stdout

        slash_policy = run([launcher, "--backend", "cli"], input="/policy\n")
        assert slash_policy.returncode == 0, slash_policy.stdout
        assert '"--tool-policy"' in slash_policy.stdout
        assert '"--query"' not in slash_policy.stdout

        slash_permissions = run([launcher, "--backend", "cli"], input="/permissions\n")
        assert slash_permissions.returncode == 0, slash_permissions.stdout
        assert '"--tool-policy"' in slash_permissions.stdout

        slash_skills = run([launcher, "--backend", "cli"], input="/skills\n")
        assert slash_skills.returncode == 0, slash_skills.stdout
        assert '"--skills"' in slash_skills.stdout
        assert '"--query"' not in slash_skills.stdout

        slash_mcp = run([launcher, "--backend", "cli"], input="/mcp\n")
        assert slash_mcp.returncode == 0, slash_mcp.stdout
        assert '"--mcp-tools"' in slash_mcp.stdout
        assert '"--query"' not in slash_mcp.stdout

        slash_mcp_tools = run([launcher, "--backend", "cli"], input="/mcp-tools\n")
        assert slash_mcp_tools.returncode == 0, slash_mcp_tools.stdout
        assert '"--mcp-tools"' in slash_mcp_tools.stdout

        slash_diff = run([launcher, "--backend", "cli"], input="/diff\n")
        assert slash_diff.returncode == 0, slash_diff.stdout
        assert '"--workspace-diff"' in slash_diff.stdout
        assert '"--query"' not in slash_diff.stdout

        slash_traces = run([launcher, "--backend", "cli"], input="/traces\n")
        assert slash_traces.returncode == 0, slash_traces.stdout
        assert '"--recent-traces"' in slash_traces.stdout
        assert '"--query"' not in slash_traces.stdout

        slash_runs = run([launcher, "--backend", "cli"], input="/runs\n")
        assert slash_runs.returncode == 0, slash_runs.stdout
        assert '"--recent-traces"' in slash_runs.stdout

        slash_good = run([launcher, "--backend", "cli"], input="/good Nice answer\n")
        assert slash_good.returncode == 0, slash_good.stdout
        assert '"--feedback-latest", "--feedback-rating", "pass", "--feedback-note", "Nice answer"' in slash_good.stdout
        assert '"--query"' not in slash_good.stdout

        slash_bad = run([launcher, "--backend", "cli"], input="/bad Missed context\n")
        assert slash_bad.returncode == 0, slash_bad.stdout
        assert '"--feedback-latest", "--feedback-rating", "fail", "--feedback-note", "Missed context"' in slash_bad.stdout

        slash_feedback_pass = run([launcher, "--backend", "cli"], input="/feedback pass Helpful\n")
        assert slash_feedback_pass.returncode == 0, slash_feedback_pass.stdout
        assert '"--feedback-latest", "--feedback-rating", "pass", "--feedback-note", "Helpful"' in slash_feedback_pass.stdout

        slash_feedback_fail = run([launcher, "--backend", "cli"], input="/feedback fail Wrong tool\n")
        assert slash_feedback_fail.returncode == 0, slash_feedback_fail.stdout
        assert '"--feedback-latest", "--feedback-rating", "fail", "--feedback-note", "Wrong tool"' in slash_feedback_fail.stdout

        slash_health = run([launcher, "--backend", "cli"], input="/health\n")
        assert slash_health.returncode == 0, slash_health.stdout
        assert '"--context-health"' in slash_health.stdout

        slash_work = run([launcher, "--backend", "cli"], input="/work\n")
        assert slash_work.returncode == 0, slash_work.stdout
        assert '"--work-brief"' in slash_work.stdout

        slash_recap = run([launcher, "--backend", "cli"], input="/recap\n")
        assert slash_recap.returncode == 0, slash_recap.stdout
        assert '"--session-recap"' in slash_recap.stdout

        slash_compact = run([launcher, "--backend", "cli"], input="/compact\n")
        assert slash_compact.returncode == 0, slash_compact.stdout
        assert '"--compact-history"' in slash_compact.stdout
        assert '"--query"' not in slash_compact.stdout

        slash_help = run([launcher, "--backend", "cli"], input="/help\n")
        assert slash_help.returncode == 0, slash_help.stdout
        assert "# Roamer Prompt Commands" in slash_help.stdout
        assert '"--query"' not in slash_help.stdout

        slash_commands = run([launcher, "--backend", "cli"], input="/commands\n")
        assert slash_commands.returncode == 0, slash_commands.stdout
        assert "# Roamer Prompt Commands" in slash_commands.stdout

        slash_note = run([launcher, "--backend", "cli"], input="/note Remember this locally\n")
        assert slash_note.returncode == 0, slash_note.stdout
        assert '"--add-working-note", "Remember this locally"' in slash_note.stdout
        assert '"--query"' not in slash_note.stdout

        slash_goal = run([launcher, "--backend", "cli"], input="/goal Ship the harness slice\n")
        assert slash_goal.returncode == 0, slash_goal.stdout
        assert '"--set-work-focus", "Ship the harness slice"' in slash_goal.stdout
        assert '"--query"' not in slash_goal.stdout

        slash_focus = run([launcher, "--backend", "cli"], input="/focus Keep Roamer useful\n")
        assert slash_focus.returncode == 0, slash_focus.stdout
        assert '"--set-work-focus", "Keep Roamer useful"' in slash_focus.stdout

        slash_task = run([launcher, "--backend", "cli"], input="/task Add quick work commands\n")
        assert slash_task.returncode == 0, slash_task.stdout
        assert '"--add-work-task", "Add quick work commands"' in slash_task.stdout

        slash_blocker = run([launcher, "--backend", "cli"], input="/blocker Need user choice\n")
        assert slash_blocker.returncode == 0, slash_blocker.stdout
        assert '"--add-work-blocker", "Need user choice"' in slash_blocker.stdout

        slash_decision = run([launcher, "--backend", "cli"], input="/decision Keep commands explicit\n")
        assert slash_decision.returncode == 0, slash_decision.stdout
        assert '"--add-work-decision", "Keep commands explicit"' in slash_decision.stdout

        slash_done = run([launcher, "--backend", "cli"], input="/done 7\n")
        assert slash_done.returncode == 0, slash_done.stdout
        assert '"--complete-work-task", "7"' in slash_done.stdout

        slash_chat = run([launcher, "--backend", "cli"], input="/chat Think quietly\n")
        assert slash_chat.returncode == 0, slash_chat.stdout
        assert '"--query", "Think quietly", "--mode", "chat"' in slash_chat.stdout

        slash_assist = run([launcher, "--backend", "cli"], input="/assist Help me decide\n")
        assert slash_assist.returncode == 0, slash_assist.stdout
        assert '"--query", "Help me decide", "--mode", "assist"' in slash_assist.stdout

        slash_act = run([launcher, "--backend", "cli"], input="/act Do it\n")
        assert slash_act.returncode == 0, slash_act.stdout
        assert '"--query", "Do it", "--mode", "act"' in slash_act.stdout

        slash_mode = run([launcher, "--backend", "cli"], input="/mode assist Help\n")
        assert slash_mode.returncode == 0, slash_mode.stdout
        assert '"--query", "Help", "--mode", "assist"' in slash_mode.stdout

        slash_chat_status_text = run([launcher, "--backend", "cli"], input="/chat /status\n")
        assert slash_chat_status_text.returncode == 0, slash_chat_status_text.stdout
        assert '"--query", "/status", "--mode", "chat"' in slash_chat_status_text.stdout
        assert '"--harness-status"' not in slash_chat_status_text.stdout

        slash_chat_components_text = run([launcher, "--backend", "cli"], input="/chat /components\n")
        assert slash_chat_components_text.returncode == 0, slash_chat_components_text.stdout
        assert '"--query", "/components", "--mode", "chat"' in slash_chat_components_text.stdout
        assert '"--harness-components"' not in slash_chat_components_text.stdout

        slash_chat_goal_text = run([launcher, "--backend", "cli"], input="/chat /goal Explain goals\n")
        assert slash_chat_goal_text.returncode == 0, slash_chat_goal_text.stdout
        assert '"--query", "/goal Explain goals", "--mode", "chat"' in slash_chat_goal_text.stdout
        assert '"--set-work-focus"' not in slash_chat_goal_text.stdout

        slash_chat_note_text = run([launcher, "--backend", "cli"], input="/chat /note Explain notes\n")
        assert slash_chat_note_text.returncode == 0, slash_chat_note_text.stdout
        assert '"--query", "/note Explain notes", "--mode", "chat"' in slash_chat_note_text.stdout
        assert '"--add-working-note"' not in slash_chat_note_text.stdout

        slash_chat_help_text = run([launcher, "--backend", "cli"], input="/chat /help\n")
        assert slash_chat_help_text.returncode == 0, slash_chat_help_text.stdout
        assert '"--query", "/help", "--mode", "chat"' in slash_chat_help_text.stdout
        assert "# Roamer Prompt Commands" not in slash_chat_help_text.stdout

        slash_chat_policy_text = run([launcher, "--backend", "cli"], input="/chat /policy\n")
        assert slash_chat_policy_text.returncode == 0, slash_chat_policy_text.stdout
        assert '"--query", "/policy", "--mode", "chat"' in slash_chat_policy_text.stdout
        assert '"--tool-policy"' not in slash_chat_policy_text.stdout

        slash_chat_skills_text = run([launcher, "--backend", "cli"], input="/chat /skills\n")
        assert slash_chat_skills_text.returncode == 0, slash_chat_skills_text.stdout
        assert '"--query", "/skills", "--mode", "chat"' in slash_chat_skills_text.stdout
        assert '"--skills"' not in slash_chat_skills_text.stdout

        slash_chat_mcp_text = run([launcher, "--backend", "cli"], input="/chat /mcp\n")
        assert slash_chat_mcp_text.returncode == 0, slash_chat_mcp_text.stdout
        assert '"--query", "/mcp", "--mode", "chat"' in slash_chat_mcp_text.stdout
        assert '"--mcp-tools"' not in slash_chat_mcp_text.stdout

        slash_chat_diff_text = run([launcher, "--backend", "cli"], input="/chat /diff\n")
        assert slash_chat_diff_text.returncode == 0, slash_chat_diff_text.stdout
        assert '"--query", "/diff", "--mode", "chat"' in slash_chat_diff_text.stdout
        assert '"--workspace-diff"' not in slash_chat_diff_text.stdout

        slash_chat_traces_text = run([launcher, "--backend", "cli"], input="/chat /traces\n")
        assert slash_chat_traces_text.returncode == 0, slash_chat_traces_text.stdout
        assert '"--query", "/traces", "--mode", "chat"' in slash_chat_traces_text.stdout
        assert '"--recent-traces"' not in slash_chat_traces_text.stdout

        slash_chat_bad_text = run([launcher, "--backend", "cli"], input="/chat /bad Explain feedback\n")
        assert slash_chat_bad_text.returncode == 0, slash_chat_bad_text.stdout
        assert '"--query", "/bad Explain feedback", "--mode", "chat"' in slash_chat_bad_text.stdout
        assert '"--feedback-latest"' not in slash_chat_bad_text.stdout

        slash_chat_compact_text = run([launcher, "--backend", "cli"], input="/chat /compact\n")
        assert slash_chat_compact_text.returncode == 0, slash_chat_compact_text.stdout
        assert '"--query", "/compact", "--mode", "chat"' in slash_chat_compact_text.stdout
        assert '"--compact-history"' not in slash_chat_compact_text.stdout

        env_choose = os.environ.copy()
        env_choose["ROAMER_INPUT_BACKEND"] = "cli"
        env_choose["ROAMER_CHOOSE_MODE"] = "1"
        env_choose["ROAMER_RUN_MODE"] = "act"
        defaulted = run([launcher], env=env_choose, input="\nUse default act\n")
        assert defaulted.returncode == 0, defaulted.stdout
        assert '"--query", "Use default act", "--mode", "act"' in defaulted.stdout

    print("roamer-ask checks passed")


if __name__ == "__main__":
    sys.exit(main())
