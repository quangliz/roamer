## 2025-02-09 - Avoid synchronous filesystem calls in high-frequency loops
**Learning:** Found that `is_file()` was being called on every frame within `pet_asset_path` during the high-frequency X11 render loop (up to 60 FPS). Synchronous filesystem calls like this create severe performance bottlenecks in render loops.
**Action:** When working with high-frequency loops (like rendering or drawing loops), always cache path resolutions or file reads using `thread_local!` or `OnceLock` to prevent repeated slow synchronous operations.
