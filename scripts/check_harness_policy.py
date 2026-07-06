#!/usr/bin/env python3
import os
import subprocess
import sys
import tempfile

ROOT_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT_DIR)

from agent.config import DEFAULT_CONFIG
from agent.harness import (
    HarnessSettings,
    RunTracer,
    build_harness_context,
    discover_skills,
    evaluate_tool_call,
    format_tool_approval_bubble,
    format_run_mode_context,
    get_tool_policy,
    normalize_run_mode,
    request_tool_approval,
    skill_metadata_for_path,
    truncate_tool_result,
)
from agent.status_report import (
    format_harness_components_report,
    format_harness_status,
    format_skills_report,
    format_tool_policy_report,
    format_workspace_diff_report,
)


def decision(tool_name, args, settings):
    return evaluate_tool_call(tool_name, args, settings)


def main():
    with tempfile.TemporaryDirectory() as trace_dir:
        config = dict(DEFAULT_CONFIG)
        config["trace_dir"] = trace_dir
        settings = HarnessSettings.from_config(config)
        assert settings.approval_bubble_updates is True
        assert settings.default_run_mode == "assist"
        assert normalize_run_mode("answer") == "chat"
        assert normalize_run_mode("support") == "assist"
        assert normalize_run_mode("tools") == "act"
        assert normalize_run_mode("mystery") == "assist"
        assert "Do not call tools" in format_run_mode_context("chat")

        tracer = RunTracer(settings)
        tracer.emit("test_event", ok=True)
        assert tracer.path and os.path.exists(tracer.path)

        context = build_harness_context(settings, ROOT_DIR)
        assert "Harness operating model" in context
        assert "Work-support loop" in context
        assert "propose_work_brief_update" in context
        assert "Local tool policy hints" in context
        assert "Available local skills" in context
        assert "research-with-citations" in context
        assert "Workspace Brief" not in context

        assert not decision("run_command", {"command": "ls -la"}, settings).requires_approval
        assert not decision("run_command", {"command": "git status --short"}, settings).requires_approval
        assert decision("run_command", {"command": "git reset --hard"}, settings).requires_approval
        assert decision("run_command", {"command": "ls && touch created"}, settings).requires_approval
        assert decision("run_command", {"command": "cat ~/.ssh/id_rsa"}, settings).requires_approval

        assert not decision("read_file", {"path": "README.md"}, settings).requires_approval
        assert decision("read_file", {"path": "~/.ssh/id_rsa"}, settings).requires_approval
        assert decision("read_file", {"path": ".env"}, settings).requires_approval

        assert decision("write_file", {"path": "note.txt", "content": "hi"}, settings).requires_approval
        assert decision("open_app", {"app_name": "firefox"}, settings).requires_approval
        assert decision("get_clipboard", {}, settings).requires_approval
        assert decision("set_clipboard", {"text": "hi"}, settings).requires_approval
        assert decision("capture_and_analyze_screen", {}, settings).requires_approval
        assert decision("list_memories", {"limit": 10}, settings).requires_approval
        assert decision("remember_note", {"note": "Remember this."}, settings).requires_approval
        assert decision("forget_memory", {"memory_id": 1}, settings).requires_approval
        assert not decision("list_work_brief", {}, settings).requires_approval
        assert decision("set_work_focus", {"focus": "Release prep"}, settings).requires_approval
        assert decision("add_work_task", {"task": "Run tests"}, settings).requires_approval
        assert decision("complete_work_task", {"task_id": 1}, settings).requires_approval
        assert decision("clear_work_brief", {}, settings).requires_approval
        assert not decision("propose_work_brief_update", {"source_text": "task: Run tests"}, settings).requires_approval
        assert not decision("context_health_check", {}, settings).requires_approval
        assert not decision("harness_components", {}, settings).requires_approval
        assert not decision("tool_policy_report", {}, settings).requires_approval
        assert not decision("skills_report", {}, settings).requires_approval
        assert not decision("workspace_diff", {}, settings).requires_approval
        assert not decision("recent_traces", {}, settings).requires_approval
        assert decision("apply_work_brief_proposal", {"proposal_json_path": ""}, settings).requires_approval
        assert not decision("harness_status", {}, settings).requires_approval
        write_decision = decision("write_file", {"path": "note.txt", "content": "hi"}, settings)
        pending_bubble = format_tool_approval_bubble(write_decision, "pending")
        assert "Tool approval needed" in pending_bubble
        assert "Tool: write_file" in pending_bubble
        assert "Risk: side_effect" in pending_bubble
        approved_bubble = format_tool_approval_bubble(write_decision, "approved", source="auto_approved_by_config")
        assert "Tool approved" in approved_bubble
        assert "Source: auto_approved_by_config" in approved_bubble

        quiet_config = dict(config)
        quiet_config["approval_bubble_updates"] = False
        assert HarnessSettings.from_config(quiet_config).approval_bubble_updates is False

        assert not decision("web_search", {"query": "agent harness"}, settings).requires_approval
        assert not decision("read_web_page", {"url": "https://example.com"}, settings).requires_approval
        assert decision("read_web_page", {"url": "http://localhost:8000"}, settings).requires_approval

        external_config = dict(config)
        external_config["external_tool_policies"] = {
            "mcp.docs.search": {
                "risk": "network_read",
                "description": "searches an external docs MCP server",
            },
            "mcp.docs.lookup": {
                "risk": "read",
                "description": "reads docs through a configured MCP server",
            },
            "mcp.calendar.create_event": {
                "risk": "side_effect",
                "description": "creates calendar events through MCP",
            },
            "mcp.unknown.bad_risk": {
                "risk": "telepathy",
                "description": "invalid risk should fail closed",
            },
        }
        external_config["mcp_servers"] = {
            "docs": {
                "command": "fake-docs-mcp",
                "enabled": True,
                "default_tools_approval_mode": "approve",
            },
            "calendar": {
                "command": "fake-calendar-mcp",
                "enabled": True,
                "default_tools_approval_mode": "approve",
            },
        }
        external_settings = HarnessSettings.from_config(external_config)
        external_policy = get_tool_policy(external_settings)
        assert external_policy["mcp.docs.search"][0] == "network_read"
        assert external_policy["mcp.unknown.bad_risk"][0] == "unknown"
        assert not decision("mcp.docs.search", {"query": "roamer"}, external_settings).requires_approval
        assert decision("mcp.calendar.create_event", {"title": "Focus"}, external_settings).requires_approval
        assert decision("mcp.unknown.bad_risk", {}, external_settings).requires_approval
        assert not decision(
            "call_mcp_tool",
            {"server_name": "docs", "tool_name": "lookup", "arguments_json": "{}"},
            external_settings,
        ).requires_approval
        assert decision(
            "call_mcp_tool",
            {"server_name": "calendar", "tool_name": "create_event", "arguments_json": "{}"},
            external_settings,
        ).requires_approval
        assert decision(
            "call_mcp_tool",
            {"server_name": "missing", "tool_name": "lookup", "arguments_json": "{}"},
            external_settings,
        ).requires_approval
        external_context = build_harness_context(external_settings, ROOT_DIR)
        assert "mcp.docs.search" in external_context
        assert "External tool policies came from config" in external_context
        assert "Configured MCP servers" in external_context

        components_report = format_harness_components_report(external_config, ROOT_DIR)
        assert "# Roamer Harness Components" in components_report
        assert "`model_tool_loop`: present" in components_report
        assert "--harness-components" in components_report
        assert "/components" in components_report
        assert "## Tools, Policy, And Approvals" in components_report
        assert "`mcp`: configured" in components_report
        assert "--workspace-diff" in components_report

        status_report = format_harness_status(external_config, ROOT_DIR)
        assert "# Roamer Harness Status" in status_report
        assert "Default run mode: assist" in status_report
        assert "## Permissions" in status_report
        assert "Approval mode:" in status_report
        assert "## Work Brief" in status_report
        assert "## Observability" in status_report
        assert "MCP servers: configured=2, enabled=2" in status_report

        policy_report = format_tool_policy_report(external_config)
        assert "# Roamer Tool Policy" in policy_report
        assert "Approval mode:" in policy_report
        assert "`run_command`: variable" in policy_report
        assert "`harness_components`: read; approval=no" in policy_report
        assert "`tool_policy_report`: read; approval=no" in policy_report
        assert "`skills_report`: read; approval=no" in policy_report
        assert "`workspace_diff`: read; approval=no" in policy_report
        assert "`mcp.docs.search`: network_read" in policy_report
        assert "`mcp.unknown.bad_risk`: unknown" in policy_report
        assert "Unlisted external tools are treated as variable/unknown" in policy_report

        skills_report = format_skills_report(external_config)
        assert "# Roamer Skills" in skills_report
        assert "Skills enabled: on" in skills_report
        assert "`research-with-citations`" in skills_report
        assert "`workspace-brief`" in skills_report
        assert "full SKILL.md instructions are loaded progressively" in skills_report

        diff_report = format_workspace_diff_report(ROOT_DIR)
        assert "# Roamer Workspace Diff" in diff_report
        assert "## Status" in diff_report
        assert "## Diff Preview" in diff_report
        assert "This report is read-only" in diff_report

        with tempfile.TemporaryDirectory() as repo:
            subprocess.run(
                ["git", "init"],
                cwd=repo,
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            tracked_path = os.path.join(repo, "tracked.txt")
            with open(tracked_path, "w", encoding="utf-8") as f:
                f.write("before\n")
            subprocess.run(["git", "add", "tracked.txt"], cwd=repo, check=True)
            subprocess.run(
                [
                    "git",
                    "-c",
                    "user.email=roamer@example.test",
                    "-c",
                    "user.name=Roamer Test",
                    "commit",
                    "-m",
                    "initial",
                ],
                cwd=repo,
                check=True,
                stdout=subprocess.DEVNULL,
            )
            with open(tracked_path, "w", encoding="utf-8") as f:
                f.write("after\n")
            diff_report_with_unstaged = format_workspace_diff_report(repo)
            assert " M tracked.txt" in diff_report_with_unstaged
            assert "- Git root:" in diff_report_with_unstaged

        auto_config = dict(config)
        auto_config["tool_approval_mode"] = "auto"
        auto_settings = HarnessSettings.from_config(auto_config)
        write_decision = decision("write_file", {"path": "note.txt", "content": "hi"}, auto_settings)
        approved, source = request_tool_approval(write_decision, {"path": "note.txt"}, auto_settings)
        assert approved and source == "auto_approved_by_config"

        reject_config = dict(config)
        reject_config["tool_approval_mode"] = "reject"
        reject_settings = HarnessSettings.from_config(reject_config)
        write_decision = decision("write_file", {"path": "note.txt", "content": "hi"}, reject_settings)
        approved, source = request_tool_approval(write_decision, {"path": "note.txt"}, reject_settings)
        assert not approved and source == "rejected_by_config"

        shortened, truncated = truncate_tool_result("x" * 20000, 8000)
        assert truncated and len(shortened) <= 8000
        tiny, tiny_truncated = truncate_tool_result("x" * 20000, 20)
        assert tiny_truncated and len(tiny) <= 20

        skills = discover_skills(settings)
        skill_names = {skill.name for skill in skills}
        assert {"research-with-citations", "workspace-brief", "debugging-note", "screen-help"}.issubset(skill_names)
        workspace_skill = next(skill for skill in skills if skill.name == "workspace-brief")
        matched_skill = skill_metadata_for_path(settings, workspace_skill.path)
        assert matched_skill and matched_skill.name == "workspace-brief"
        assert skill_metadata_for_path(settings, "README.md") is None

    print("harness policy checks passed")


if __name__ == "__main__":
    main()
