## 2024-07-12 - Synchronous FS Calls in Render Loop
**Learning:** Checking file existence using `.is_file()` inside the X11 render loop creates a significant performance bottleneck due to synchronous filesystem calls being executed up to 60 times per second per asset lookup.
**Action:** Always cache file existence or path resolutions (e.g., using `thread_local!` or `OnceLock`) when they are queried during high-frequency drawing or tick functions.
