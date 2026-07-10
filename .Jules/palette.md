## 2026-07-10 - Accessibility for PyQt5 icon-only buttons
**Learning:** PyQt5 icon-only or symbol-only UI elements (like a ">" send button or "X" cancel button) lack inherent accessibility meaning for screen readers. Furthermore, their implicit keyboard shortcuts (like Enter for submit or Esc for close) aren't visible to users.
**Action:** Consistently apply `.setAccessibleName()` and `.setToolTip()` to PyQt5 `QPushButton` and other input elements that rely on symbols or lack explicit text labels. Include keyboard shortcuts in the tooltip where applicable to aid discoverability.
