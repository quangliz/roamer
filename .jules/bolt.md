## 2024-05-24 - Avoid synchronous `.is_file()` in render loop
**Learning:** In the Rust `roamer` process, the X11 render loop executes at high frequencies (e.g., up to 60 FPS). Using synchronous filesystem calls like `.is_file()` (e.g. in `pet_asset_path`) within drawing functions creates a significant bottleneck because it performs a stat on the filesystem every frame.
**Action:** Cache path resolutions using `thread_local!` (if only used on the render thread) or `OnceLock` to map slugs to paths instead of resolving them on disk every time.
