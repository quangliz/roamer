## 2025-02-18 - Avoid Synchronous FS calls in Render Loop
**Learning:** In the Rust `roamer` process, the X11 render loop executes at high frequencies (up to 60 FPS). Synchronous filesystem calls like `.is_file()` within drawing functions create significant performance bottlenecks.
**Action:** Always cache path resolutions or file reads using `thread_local!` or `OnceLock` instead of checking the filesystem on every frame.
