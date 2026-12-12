# MANDATO 45 — Geometry Streaming & PCIe Gen 3 Residency (WS07 & WS21)

- Persistent incremental scene cache (`scene_cache.rs`) achieves O(1) steady-state CPU extraction (`~0.01 ms`), zero per-frame mesh re-uploads, and partial dirty-slot SSBO uploads for dynamic transforms.
- `async_upload.rs` streaming scheduler prioritizes near assets and cancels obsolete requests within VRAM budget tiers (verified by unit tests).
