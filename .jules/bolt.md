## 2026-07-18 - Avoid synchronous filesystem calls in X11 Render Loop
**Learning:** The Rust roamer process runs the X11 render loop at up to 60 FPS. Calling synchronous filesystem operations like `.is_file()` on every frame creates a significant performance bottleneck due to excessive syscalls.
**Action:** Always cache path resolutions or file reads using `thread_local!` or `OnceLock` for anything executed inside drawing functions.
