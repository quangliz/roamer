## 2024-07-14 - X11 Render Loop Synchronous I/O Bottleneck
**Learning:** The high-frequency X11 render loop (running up to 60 FPS) was performing synchronous filesystem calls (`.is_file()`) inside `pet_asset_path`, which created a significant performance bottleneck.
**Action:** Always cache path resolutions or file reads in high-frequency rendering functions using `thread_local!` or `OnceLock` to prevent synchronous I/O from blocking the main thread.
