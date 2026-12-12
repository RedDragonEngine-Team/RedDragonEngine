# MANDATO 46 — WS18: Path Tracing Reference & RTX Hybrid Alignment

## 1. Coerenza tra Percorsi
- **CPU BVH/Rayon Path Tracer** mantenuto come reference ground-truth offline per validazione energetica (conservazione dell'energia, color bleeding, ombre morbide).
- **GPU RTX Hybrid (`VK_KHR_ray_query`)** evoluto in M46 con:
  - Rifrazione Snell multi-lunghezza d'onda (Cauchy RGB dispersion).
  - Ombre trasmissive colorate con focalizzazione caustica Fresnel.
  - Riduzione del divario visivo tra realtime RTX Hybrid e reference Path Tracing su materiali dielettrici e cristalli.
