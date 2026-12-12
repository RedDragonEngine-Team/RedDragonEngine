# MANDATO 45 — Virtual Texturing & High-Resolution Materials (WS08)

- Active production texture pipeline supports mipmapped PBR sets (`albedo`, `normal`, `metallic_roughness`, `emissive`), non-uniform descriptor indexing with ray-cone world-space LOD in RTX, and compact GBuffer bandwidth (`24 B/px`).
- Software virtual texture page table (`virtual_texture.rs`) is unit-tested (`CPU_MATH_ONLY` / `PARTIAL`); full sparse hardware virtual texture feedback streaming is tracked in `MANDATO_45_REMAINING_LIMITATIONS.md`.
