---
name: debugging-note
description: Use when the user reports an error, failing command, broken workflow, unexpected output, or asks why something is happening.
---

# Debugging Note

Use this workflow to diagnose before fixing.

1. Identify the immediate symptom from the user's report or command output.
2. Gather local evidence with the least invasive tools first.
3. Separate:
   - immediate failure
   - likely root cause
   - broader system issue, such as dependency mismatch, config, architecture,
     data flow, workflow, or missing tests
4. Use external research for unfamiliar errors, third-party behavior, platform
   limitations, security implications, or version-sensitive APIs.
5. Propose or make a focused fix only after the diagnosis is clear.
6. Validate with the smallest check that proves the symptom is addressed, then
   run broader checks when risk warrants it.

In the final response, include symptom, root cause, local change, prevention or
follow-up, and validation.
