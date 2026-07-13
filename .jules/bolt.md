## 2024-06-25 - Synchronous Path Resolution in High-Frequency Render Loop
**Learning:** The Rust X11 render loop executes at up to 60 FPS, calling functions like `pet_asset_path` very frequently. Doing synchronous filesystem operations (e.g., `.is_file()`) on every frame creates a huge performance bottleneck.
**Action:** When working in high-frequency rendering functions, I should always look for opportunities to memoize results (like `PathBuf` lookups) using `thread_local!` caches to avoid blocking the main thread with unnecessary I/O.
