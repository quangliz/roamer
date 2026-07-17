## 2025-02-18 - Cached asset path resolution to avoid synchronous IO during high-frequency X11 render loop

**Learning:** The `pet_asset_path` function was being called up to 60 FPS during the mascot's X11 rendering cycle. It performed synchronous `is_file()` checks across multiple fallback directories. In Rust's X11 rendering, synchronous filesystem calls inside the drawing loop create significant bottlenecks, dropping frames.

**Action:** Always wrap path resolutions or static file reads in high-frequency loops using `thread_local!` (or `OnceLock` for global statics) to avoid repeatedly blocking the X11 render loop with synchronous IO calls.
