## 2024-05-18 - WM_CLASS Hint
**Learning:** Native X11 windows created via `xlib` must have `WM_CLASS` assigned via `XSetClassHint`. Without it, window managers and accessibility tools may not recognize the application, making UX worse (e.g. missing icons in taskbars).
**Action:** When creating raw X11 windows in Rust using `XCreateWindow`, always initialize and apply an `XClassHint` to properly set the resource name and class.
