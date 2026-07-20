## 2024-07-20 - Add WM_CLASS hints for accessibility
**Learning:** X11 applications must have explicit `WM_CLASS` properties assigned using `XSetClassHint` for window managers and accessibility features to correctly identify them, otherwise they are treated as unknown X11 clients.
**Action:** When manually constructing native windows in X11 using `xlib` in Rust, always ensure `WM_CLASS` hints are allocated via `xlib::XAllocClassHint()`, populated correctly (using `CString::as_ptr() as *mut std::ffi::c_char`), set via `xlib::XSetClassHint()`, and then explicitly freed.
