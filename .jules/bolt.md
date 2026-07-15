## 2024-07-11 - Cache Asset Path Resolution
**Learning:** X11 render loops can be inadvertently bottlenecked by disk I/O when resolving assets each frame. The `pet_asset_path` function was dynamically checking `path.is_file()` every frame, causing unnecessary filesystem calls and slowing down the render loop.
**Action:** Always check the render loop for filesystem calls (`fs::read_to_string`, `.is_file()`, etc.) and ensure the path resolution or content reading is properly cached using `thread_local!` or `OnceLock` instead of recreating them on every frame.
