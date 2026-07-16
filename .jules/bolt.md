## 2024-05-24 - Caching Synchronous Filesystem Checks in Render Loop
**Learning:** In high-frequency X11 render loops (like up to 60 FPS in Roamer), synchronous filesystem calls such as `.is_file()` or path resolution create significant bottlenecks. Avoid doing I/O inside the render path.
**Action:** Always cache path resolutions, file reads, or static data using `thread_local!` or `OnceLock` when accessed within drawing functions.
