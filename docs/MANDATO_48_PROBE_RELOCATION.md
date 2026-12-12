# MANDATO 48 — Probe Relocation & Classification (WS06, WS07)

Implementazione: `cs_probe_update` in `PROBE_RT_WGSL` (32 raggi per sonda).

- Relocation: se >18% dei raggi sono backface e il più vicino è entro 1,5×spacing, la sonda è spinta lungo la direzione del backface (max 0,30×spacing); se una superficie front-face è entro 0,24×spacing, la sonda si allontana. Offset limitato a 0,45×spacing.
- Classificazione: Pending, Active, Relocated, InsideGeometry (>52% backface), Inactive (nessun hit e irradianza ~0), Invalidated. Le sonde InsideGeometry/Inactive hanno peso zero nel campionamento.
- Riattivazione: l'invalidazione dirty-AABB riporta le sonde a Invalidated con isteresi ridotta.
- Evidenza: Reloc 40–280 sonde/frame, SavedRays fino a ~11k raggi/frame, nessun contributo da sonde non valide (test `ws05_*`, `ws06_ws07_*`).
- Debug view: `ProbeRelocation`, `ProbeClassification` (render live, VVL pulito).
- Limite: la visualizzazione editor "posizione originale vs corretta" non è ancora nel Dragon Graphics Studio (M48-F, WS46/47).
