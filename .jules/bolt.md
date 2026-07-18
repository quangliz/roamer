## 2026-07-18 - Avoid synchronous file checks in X11 render loop
**Learning:** The Rust `roamer` process executes its X11 render loop at high frequencies (up to 60 FPS). Using synchronous filesystem calls like `.is_file()` during each frame (for example, to resolve image paths in `pet_asset_path`) creates a significant bottleneck.
**Action:** Always cache path resolutions or file existence checks (e.g., using `thread_local!` or `OnceLock`) instead of repeatedly querying the filesystem inside drawing functions.
