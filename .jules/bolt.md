## 2024-05-24 - Avoid synchronous filesystem calls in render loop
**Learning:** In the Rust `roamer` process, the X11 render loop executes at high frequencies (e.g., up to 60 FPS). Synchronous filesystem calls like `.is_file()` (used for resolving asset paths in `pet_asset_path`) within drawing functions create significant bottlenecks and reduce FPS.
**Action:** Always cache path resolutions or file reads using `thread_local!` or `OnceLock` instead of querying the filesystem on every frame.
