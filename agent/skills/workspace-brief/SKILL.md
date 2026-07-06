---
name: workspace-brief
description: Use when the user asks what is going on in the current project, wants a status summary, handoff note, changed-files overview, or lightweight orientation before work.
---

# Workspace Brief

Use this workflow to orient the user without making changes.

1. Gather high-signal local context first:
   - current working directory
   - git status
   - recent changed files
   - README or project docs when relevant
2. Summarize what changed, what appears unfinished, and what validation has or
   has not run.
3. Keep the summary practical: current state, likely next step, and risks.
4. Avoid deep code reading unless the user asks for diagnosis or planning.
5. Do not modify files in this workflow.

If the user asks for a handoff, include commands someone should run next.
