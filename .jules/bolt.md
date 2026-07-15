## 2024-05-23 - Synchronous IO in Render Loop
**Learning:** In the Rust `roamer` process, the X11 render loop executes at high frequencies (up to 60 FPS). Synchronous filesystem calls like `.is_file()` within drawing functions create significant bottlenecks and degrade rendering performance.
**Action:** Always cache path resolutions or file reads using `thread_local!` or `OnceLock` instead of resolving them on every frame.
