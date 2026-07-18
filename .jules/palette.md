## 2024-05-24 - Add WM_CLASS Hints to Native X11 Windows
**Learning:** Native X11 windows constructed manually with xlib lack accessibility and window manager identification unless `WM_CLASS` hints are explicitly assigned using `XSetClassHint`. This prevents them from being treated as unknown X11 clients.
**Action:** Always assign `WM_CLASS` hints via `XSetClassHint` for any manually constructed native windows in X11 using xlib (allocate with `XAllocClassHint`, populate strings via `CString::as_ptr()`, apply with `XSetClassHint`, and free with `XFree`).
