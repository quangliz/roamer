## 2024-07-11 - PyQt5 Accessibility Methods
**Learning:** For desktop applications built with PyQt5, standard HTML accessibility attributes (like `aria-label`) don't apply. Instead, `setAccessibleName()` and `setToolTip()` should be used on widgets like `QComboBox`, `QLineEdit`, and `QPushButton` to improve screen reader support and provide visual context for icon-only buttons.
**Action:** Always check if standard web a11y practices apply; when working in PyQt5, use its built-in accessibility methods.
