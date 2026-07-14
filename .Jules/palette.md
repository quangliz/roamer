## 2024-05-24 - Add WM_CLASS Hints for Accessibility
**Learning:** X11 window managers and accessibility tools require `WM_CLASS` hints to properly identify and group application windows. Without these hints, applications are treated as unknown X11 clients, impacting accessibility and UX (like missing icons and grouping).
**Action:** When manually constructing native windows in X11 using `xlib`, always assign `WM_CLASS` hints via `XSetClassHint`.
