## 2024-07-13 - Avoid Synchronous FS Calls in Render Loop
**Learning:** In the Rust `roamer` process, the X11 render loop executes at high frequencies (up to 60 FPS). Synchronous filesystem calls like `path.is_file()` within these drawing functions or path resolution logic (like `pet_asset_path`) create significant performance bottlenecks.
**Action:** Always cache path resolutions or file reads using `thread_local!` or `OnceLock` for assets accessed during the rendering loop.
