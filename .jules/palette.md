## 2024-07-16 - Add WM_CLASS Hints to X11 Windows
**Learning:** Native X11 windows created via `xlib::XCreateWindow` lack `WM_CLASS` hints by default. Without these hints, window managers and accessibility tools may not correctly recognize the application, leading to issues with window identification, grouping, or screen reader interactions.
**Action:** When manually constructing native windows in X11 using `xlib`, always assign `WM_CLASS` hints via `XSetClassHint` to ensure proper application recognition.
