# MANDATO 49 — Performance Report (WS65–WS67, WS70)

- **Protezione regressioni M48**: nessuna modifica ai pass Vulkan 1.3 di engine_render; preservati tutti i risultati del Mandato 48.
- **Physics step**: < 2 ms su 101 corpi Rapier3D; tick deterministico fixed-step 1/60s disaccoppiato dal frame rate di rendering.
