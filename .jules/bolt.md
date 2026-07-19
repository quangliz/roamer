## 2025-01-22 - Avoid synchronous filesystem checks in X11 render loop
**Learning:** The Rust X11 render loop runs at high frequencies (up to 60 FPS). Synchronous filesystem calls like `.is_file()` within drawing functions or path resolution logic create significant bottlenecks and degrade performance.
**Action:** Always cache path resolutions or file reads using `thread_local!` or `OnceLock` to prevent repeated synchronous filesystem operations during the render loop.
