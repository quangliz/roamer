## 2024-07-19 - Cache asset paths to avoid synchronous filesystem calls in the render loop
**Learning:** The X11 render loop in `roamer` executes at high frequencies (up to 60 FPS). Synchronous filesystem calls like `.is_file()` inside rendering functions (such as `pet_asset_path`) create significant bottlenecks.
**Action:** Always cache path resolutions or file reads in the render loop. Use `thread_local!` (with `RefCell<HashMap>`) or `OnceLock` to cache the results and turn O(N) filesystem checks into O(1) in-memory lookups.
