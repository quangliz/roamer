from __future__ import annotations

import os
import subprocess
from typing import Any

try:
    from context_state import (
        evaluate_context_health,
        format_work_brief,
        load_work_brief_proposal,
    )
    from harness import TOOL_POLICY, HarnessSettings, discover_skills, normalize_run_mode
except ModuleNotFoundError:
    from .context_state import (
        evaluate_context_health,
        format_work_brief,
        load_work_brief_proposal,
    )
    from .harness import TOOL_POLICY, HarnessSettings, discover_skills, normalize_run_mode


def _enabled(value: Any) -> str:
    return "on" if bool(value) else "off"


def _config_bool(config: dict, key: str, default: bool = False) -> bool:
    value = config.get(key, default)
    if isinstance(value, bool):
        return value
    if isinstance(value, str):
        return value.strip().lower() in {"1", "true", "yes", "on"}
    return bool(value)


def _path_status(path: str) -> str:
    expanded = os.path.expanduser(path or "")
    if not expanded:
        return "not configured"
    return f"{expanded} ({'exists' if os.path.exists(expanded) else 'missing'})"


def _proposal_status(config: dict) -> list[str]:
    markdown_path = config.get("work_brief_proposal_path", "~/.roamer/work_brief_proposal.md")
    json_path = config.get("work_brief_proposal_json_path", "~/.roamer/work_brief_proposal.json")
    lines = [
        f"- Markdown: {_path_status(markdown_path)}",
        f"- JSON sidecar: {_path_status(json_path)}",
    ]
    expanded_json = os.path.expanduser(json_path or "")
    if not expanded_json or not os.path.exists(expanded_json):
        return lines

    try:
        payload = load_work_brief_proposal(expanded_json)
        expected = str(payload.get("current_brief") or "").strip()
        actual = format_work_brief().strip()
        if expected:
            lines.append(f"- State match: {'current' if expected == actual else 'stale'}")
        lines.append(f"- Created: {payload.get('created_at') or 'unknown'}")
    except Exception as e:
        lines.append(f"- JSON health: unreadable ({e})")
    return lines


def _mcp_status(config: dict) -> tuple[int, int]:
    servers = config.get("mcp_servers", {})
    if not isinstance(servers, dict):
        return 0, 0
    enabled = 0
    for server in servers.values():
        if isinstance(server, dict) and server.get("enabled", True) is not False:
            enabled += 1
    return len(servers), enabled


def _approval_for_risk(risk: str, settings: HarnessSettings) -> str:
    if risk == "read":
        return "no"
    if risk == "network_read":
        return "yes" if settings.network_read_approval_required else "no"
    return "yes"


def _format_policy_rows(policy: dict[str, tuple[str, str]], settings: HarnessSettings) -> list[str]:
    if not policy:
        return ["- none"]
    rows = []
    for name in sorted(policy):
        risk, description = policy[name]
        approval = _approval_for_risk(risk, settings)
        rows.append(f"- `{name}`: {risk}; approval={approval}; {description}")
    return rows


def _run_git(args: list[str], cwd: str) -> tuple[int, str, str]:
    try:
        result = subprocess.run(
            ["git", *args],
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=5,
        )
    except Exception as e:
        return 1, "", str(e)
    return result.returncode, result.stdout.rstrip("\n"), result.stderr.strip()


def _text_block(text: str, empty: str = "none") -> list[str]:
    body = text.rstrip("\n")
    if not body.strip():
        body = empty
    return ["```text", body, "```"]


def _truncate_text(text: str, max_chars: int) -> tuple[str, bool]:
    if max_chars <= 0 or len(text) <= max_chars:
        return text, False
    suffix = "\n[workspace diff truncated]"
    return text[: max(0, max_chars - len(suffix))].rstrip() + suffix, True


def format_workspace_diff_report(cwd: str | None = None, max_diff_chars: int = 12_000) -> str:
    cwd = cwd or os.getcwd()
    root_status, root, root_error = _run_git(["rev-parse", "--show-toplevel"], cwd)
    if root_status != 0 or not root:
        return "\n".join(
            [
                "# Roamer Workspace Diff",
                "",
                f"- CWD: {cwd}",
                "- Git repository: not found",
                f"- Error: {root_error or 'git rev-parse failed'}",
                "",
                "This report is read-only and does not call the model.",
            ]
        )

    _, branch, _ = _run_git(["branch", "--show-current"], root)
    _, status, _ = _run_git(["status", "--short", "--untracked-files=all"], root)
    _, unstaged_stat, _ = _run_git(["diff", "--stat"], root)
    _, staged_stat, _ = _run_git(["diff", "--cached", "--stat"], root)
    _, unstaged_diff, _ = _run_git(["diff", "--find-renames"], root)
    _, staged_diff, _ = _run_git(["diff", "--cached", "--find-renames"], root)
    _, untracked, _ = _run_git(["ls-files", "--others", "--exclude-standard"], root)
    diff_text = "\n\n".join(part for part in [staged_diff, unstaged_diff] if part.strip())
    diff_preview, truncated = _truncate_text(diff_text, max_diff_chars)

    lines = [
        "# Roamer Workspace Diff",
        "",
        "## Repository",
        f"- CWD: {cwd}",
        f"- Git root: {root}",
        f"- Branch: {branch or 'unknown'}",
        "",
        "## Status",
        *_text_block(status, "clean"),
        "",
        "## Diff Stat",
        "Staged:",
        *_text_block(staged_stat),
        "",
        "Unstaged:",
        *_text_block(unstaged_stat),
        "",
        "## Diff Preview",
        *_text_block(diff_preview, "no tracked diff"),
    ]
    if truncated:
        lines.extend(["", "- Diff preview was truncated; run `git diff` for the full patch."])
    lines.extend(["", "## Untracked Files"])
    if untracked:
        for path in untracked.splitlines()[:80]:
            lines.append(f"- {path}")
        if len(untracked.splitlines()) > 80:
            lines.append(f"- ... +{len(untracked.splitlines()) - 80} more")
    else:
        lines.append("- none")
    lines.extend(
        [
            "",
            "## Notes",
            "- This report is read-only and does not call the model.",
            "- Untracked file contents are listed by path only to keep the report bounded.",
        ]
    )
    return "\n".join(lines)


def _component_line(name: str, status: str, evidence: str) -> str:
    return f"- `{name}`: {status}; {evidence}"


def format_harness_components_report(config: dict, cwd: str | None = None) -> str:
    settings = HarnessSettings.from_config(config)
    cwd = cwd or os.getcwd()
    skills = discover_skills(settings)
    mcp_total, mcp_enabled = _mcp_status(config)
    context_health = evaluate_context_health()
    risk_counts: dict[str, int] = {}
    for risk, _description in TOOL_POLICY.values():
        risk_counts[risk] = risk_counts.get(risk, 0) + 1
    for risk, _description in settings.external_tool_policies.values():
        risk_counts[risk] = risk_counts.get(risk, 0) + 1
    risk_summary = ", ".join(f"{risk}={risk_counts[risk]}" for risk in sorted(risk_counts)) or "none"

    work_brief = format_work_brief()
    work_state = "present" if work_brief != "No work brief found." else "ready"
    mcp_state = "configured" if mcp_total else "ready"
    trace_state = "on" if settings.trace_enabled else "off"

    lines = [
        "# Roamer Harness Components",
        "",
        "This inventory maps Roamer's current implementation to common harness-agent components: loop, control plane, context, tools, policy, approvals, integrations, observability, evals, and work state.",
        "",
        "## Runtime Loop",
        _component_line(
            "model_tool_loop",
            "present",
            (
                "LangGraph loop with modes "
                f"chat|assist|act; default={normalize_run_mode(config.get('default_run_mode'))}"
            ),
        ),
        _component_line(
            "budgets",
            "present",
            (
                f"recursion={config.get('graph_recursion_limit')}, "
                f"tool_rounds={config.get('max_tool_rounds')}, "
                f"tool_calls_per_round={config.get('max_tool_calls_per_round')}, "
                f"tool_result_cap={config.get('max_tool_result_chars')} chars"
            ),
        ),
        _component_line(
            "desktop_feedback",
            "present",
            "native socket STATE/TEXT protocol drives thinking/looping/done/idle and speech bubble updates",
        ),
        "",
        "## Control Plane",
        _component_line(
            "status_surfaces",
            "present",
            "--harness-components, --harness-status, --tool-policy, --skills, --mcp-tools, --workspace-diff, --recent-traces, --context-health, --work-brief, --session-recap",
        ),
        _component_line(
            "prompt_commands",
            "present",
            "/components, /harness, /status, /policy, /skills, /mcp, /diff, /traces, /health, /work, /recap, /compact, /goal, /task, /done, /commands",
        ),
        "",
        "## Tools, Policy, And Approvals",
        _component_line("local_tools", "present", f"{len(TOOL_POLICY)} classified local tools; risks: {risk_summary}"),
        _component_line("approval_gate", settings.tool_approval_mode, f"timeout={settings.tool_approval_timeout_seconds}s; bubble_updates={_enabled(settings.approval_bubble_updates)}"),
        _component_line("network_reads", "policy-controlled", f"approval_required={_enabled(settings.network_read_approval_required)}"),
        "",
        "## Context And Memory",
        _component_line("harness_context", _enabled(settings.context_enabled), f"workspace_summary={_enabled(settings.workspace_summary_enabled)}; cwd={cwd}"),
        _component_line("context_health", str(context_health.get("status", "unknown")).upper(), f"issues={len(context_health.get('issues', []))}; injected={_enabled(_config_bool(config, 'context_health_in_prompt', True))}"),
        _component_line("short_term_history", "present", f"history_max={config.get('history_max_messages')}; summary_max={config.get('history_summary_max_entries')}; manual_compact=--compact-history"),
        _component_line("long_term_memory", _enabled(_config_bool(config, "memory_enabled", True)), f"store_policy={config.get('memory_store_policy', 'unknown')}"),
        "",
        "## Skills And Integrations",
        _component_line("skills", _enabled(settings.skills_enabled), f"discovered={len(skills)}; metadata_budget={settings.skill_metadata_max_bytes} bytes"),
        _component_line("mcp", mcp_state, f"servers={mcp_total}; enabled={mcp_enabled}; catalog={_enabled(_config_bool(config, 'mcp_catalog_enabled', True))}"),
        "",
        "## Work State",
        _component_line("work_brief", work_state, "focus/tasks/blockers/decisions/links live in working_notes.json"),
        _component_line("reviewed_updates", "present", "propose/apply work-brief proposal with stale-state protection"),
        _component_line("workspace_review", "present", "--workspace-diff and /diff report git status, diff stats, tracked diff preview, and untracked paths"),
        "",
        "## Observability And Improvement",
        _component_line("tracing", trace_state, f"trace_dir={settings.trace_dir}"),
        _component_line("feedback", "present", f"path={os.path.expanduser(config.get('trace_feedback_path', '~/.roamer/trace_feedback.jsonl'))}"),
        _component_line("eval_fixtures", "present", f"path={os.path.expanduser(config.get('eval_fixtures_path', '~/.roamer/eval_fixtures.jsonl'))}"),
        _component_line("handoff", "present", f"path={os.path.expanduser(config.get('harness_handoff_path', '~/.roamer/harness_handoff.md'))}"),
        "",
        "## Notes",
        "- This report is read-only and does not call the model.",
        "- `ready` means the component exists but may have no user data or external configuration yet.",
    ]
    return "\n".join(lines)


def format_tool_policy_report(config: dict) -> str:
    settings = HarnessSettings.from_config(config)
    risk_counts: dict[str, int] = {}
    for risk, _description in TOOL_POLICY.values():
        risk_counts[risk] = risk_counts.get(risk, 0) + 1
    for risk, _description in settings.external_tool_policies.values():
        risk_counts[risk] = risk_counts.get(risk, 0) + 1
    counts = ", ".join(f"{risk}={risk_counts[risk]}" for risk in sorted(risk_counts)) or "none"

    lines = [
        "# Roamer Tool Policy",
        "",
        "## Runtime",
        f"- Approval mode: {settings.tool_approval_mode}",
        f"- Approval timeout: {settings.tool_approval_timeout_seconds}s",
        f"- Network reads require approval: {_enabled(settings.network_read_approval_required)}",
        f"- Known local tools: {len(TOOL_POLICY)}",
        f"- External tool policies: {len(settings.external_tool_policies)}",
        f"- Risk counts: {counts}",
        "",
        "## Risk Classes",
        "- `read`: local read-only inspection.",
        "- `network_read`: web or external reads; approval depends on config.",
        "- `sensitive_read`: local sensitive context such as clipboard, screen, or memory.",
        "- `side_effect`: writes, launches apps, notifications, memory/work-state mutation.",
        "- `variable`: dynamic execution where arguments determine risk.",
        "- `unknown`: fail-closed posture for unclassified tools.",
        "",
        "## Local Tools",
        *_format_policy_rows(TOOL_POLICY, settings),
    ]
    if settings.external_tool_policies:
        lines.extend(
            [
                "",
                "## External Tools",
                *_format_policy_rows(settings.external_tool_policies, settings),
            ]
        )
    lines.extend(
        [
            "",
            "## Notes",
            "- This report is read-only and does not call the model.",
            "- Approval mode decides whether approval candidates ask, auto-allow, or fail closed.",
            "- Unlisted external tools are treated as variable/unknown by the MCP call gate.",
        ]
    )
    return "\n".join(lines)


def format_skills_report(config: dict) -> str:
    settings = HarnessSettings.from_config(config)
    skills = discover_skills(settings)
    lines = [
        "# Roamer Skills",
        "",
        "## Runtime",
        f"- Skills enabled: {_enabled(settings.skills_enabled)}",
        f"- Discovered skills: {len(skills)}",
        f"- Metadata budget: {settings.skill_metadata_max_bytes} bytes",
        "",
        "## Skill Directories",
    ]
    if settings.skill_dirs:
        lines.extend(f"- {_path_status(path)}" for path in settings.skill_dirs)
    else:
        lines.append("- none")

    lines.extend(["", "## Available Skills"])
    if skills:
        for skill in skills:
            lines.append(f"- `{skill.name}`: {skill.description}")
            lines.append(f"  Path: {skill.path}")
    else:
        lines.append("- none")

    lines.extend(
        [
            "",
            "## Notes",
            "- This report is read-only and does not call the model.",
            "- It lists skill metadata only; full SKILL.md instructions are loaded progressively when relevant.",
        ]
    )
    return "\n".join(lines)


def format_harness_status(config: dict, cwd: str | None = None) -> str:
    settings = HarnessSettings.from_config(config)
    cwd = cwd or os.getcwd()
    skills = discover_skills(settings)
    skill_names = ", ".join(skill.name for skill in skills[:6])
    if len(skills) > 6:
        skill_names += f", +{len(skills) - 6} more"
    mcp_total, mcp_enabled = _mcp_status(config)
    context_health = evaluate_context_health()
    issue_codes = ", ".join(issue.get("code", "unknown") for issue in context_health.get("issues", []))

    lines = [
        "# Roamer Harness Status",
        "",
        "## Runtime",
        f"- CWD: {cwd}",
        f"- Model: {config.get('model', 'unknown')}",
        f"- Default run mode: {normalize_run_mode(config.get('default_run_mode'))}",
        (
            "- Tool budgets: "
            f"rounds={config.get('max_tool_rounds')}, "
            f"calls_per_round={config.get('max_tool_calls_per_round')}, "
            f"recursion={config.get('graph_recursion_limit')}"
        ),
        f"- Tool result cap: {config.get('max_tool_result_chars')} chars",
        "",
        "## Permissions",
        f"- Approval mode: {settings.tool_approval_mode}",
        f"- Approval timeout: {settings.tool_approval_timeout_seconds}s",
        f"- Approval bubble updates: {_enabled(settings.approval_bubble_updates)}",
        f"- Network reads require approval: {_enabled(settings.network_read_approval_required)}",
        "",
        "## Context",
        f"- Harness context: {_enabled(settings.context_enabled)}",
        f"- Workspace summary: {_enabled(settings.workspace_summary_enabled)}",
        f"- Context health in prompt: {_enabled(_config_bool(config, 'context_health_in_prompt', True))}",
        f"- History max messages: {config.get('history_max_messages')}",
        f"- History summary max entries: {config.get('history_summary_max_entries')}",
        f"- Context health: {context_health.get('status', 'unknown').upper()}",
        f"- Context issues: {issue_codes or 'none'}",
        "",
        "## Work Brief",
        format_work_brief(),
        "",
        "## Proposal Review",
        *_proposal_status(config),
        "",
        "## Memory, Skills, And Integrations",
        f"- Long-term memory: {_enabled(_config_bool(config, 'memory_enabled', True))}",
        f"- Memory store policy: {config.get('memory_store_policy', 'unknown')}",
        f"- Skills: {_enabled(settings.skills_enabled)}; discovered={len(skills)}"
        + (f" ({skill_names})" if skill_names else ""),
        f"- MCP catalog: {_enabled(_config_bool(config, 'mcp_catalog_enabled', True))}",
        f"- MCP servers: configured={mcp_total}, enabled={mcp_enabled}",
        "",
        "## Observability",
        f"- Tracing: {_enabled(settings.trace_enabled)}",
        f"- Trace dir: {_path_status(config.get('trace_dir', '~/.roamer/traces'))}",
        f"- Feedback: {_path_status(config.get('trace_feedback_path', '~/.roamer/trace_feedback.jsonl'))}",
        f"- Eval fixtures: {_path_status(config.get('eval_fixtures_path', '~/.roamer/eval_fixtures.jsonl'))}",
        f"- Handoff: {_path_status(config.get('harness_handoff_path', '~/.roamer/harness_handoff.md'))}",
    ]
    return "\n".join(lines)
