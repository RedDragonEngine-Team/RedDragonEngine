# MANDATO 48 — GI Clipmap Report (WS08, WS09, WS10)

- 3 livelli centrati sulla camera: Near 1,5 m, Mid 4,5 m, Far 14 m; griglia 8×4×8 per livello, indirizzamento toroidale.
- Scorrimento incrementale: test `ws08_toroidal_clipmap_scrolling_preserves_87_percent_of_probes` (87% delle sonde preservate allo scorrimento).
- Multi-volume: fino a 8 volumi OBB autorizzati (Apartment, Building, Street, District, Underground, VehicleInterior, CinematicZone) con priorità e blending smoothstep; autorità interna 100% all'interno dell'OBB.
- Scena 23 (`23_large_world_gi_clipmap_streaming`): Vols=6, ~315–415 sonde attive, 148–282 relocate; RTX Hybrid ~10,7–11,7 ms, VRAM GI ~698 MB totali di scena.
- Scheduler (WS10): deadband ±12% sul tempo GPU, Sched=96 sonde/frame costanti nei run.
- Non validato: percorsi urbani lunghi e soak con movimento continuo (M48-F). Stato: LIVE_INTEGRATED per clipmap/multi-volume, LIVE_PARTIAL per lo scheduler.
