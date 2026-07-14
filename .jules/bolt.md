## 2026-07-14 - Synchronous Filesystem Checks in Render Loop
**Learning:** Calling synchronous filesystem operations like `Path::is_file()` inside a high-frequency render loop (such as the X11 drawing loop for Roamer) creates significant performance bottlenecks, as the loop might execute up to 60 times a second.
**Action:** Always cache the results of path resolutions, file existence checks, or file reads using `thread_local!` or `OnceLock` instead of re-evaluating them on every frame.
