# MANDATO 48 — ReSTIR GI Report (WS24)

**Stato: `CPU_REFERENCE_ONLY` / sperimentale, NON integrato nel frame.** Decisione presa in base al mandato:
"se ReSTIR GI non raggiunge una reale integrazione utilizzabile, mantenerlo sperimentale".

Esistente: `GiIndirectReservoir` (`clustered_lighting.rs`): reservoir CPU con `update`, `validate_visibility`, `evaluate_indirect_diffuse` — verificato solo come struttura dati; nessun dispatch GPU, nessun consumer.
Non fatto in M48 (e perché): la priorità era ReSTIR DI stabile; il percorso GI stabile (DragonGI + Radiance Cache, misurato in `MANDATO_48_GI_REPORT.md`) non è stato compromesso.
Lavoro residuo preciso per un ReSTIR GI utilizzabile:
1. Candidati di percorso indiretto: un raggio coseno per pixel con registrazione di `(hit_pos, hit_normal, radiance)`, radianza letta dalla Radiance Cache condivisa (già consumata dal renderer).
2. Reservoir GI per pixel (32 B), riuso temporale con gli stessi controlli entità/range/normale del DI.
3. Riuso spaziale con Jacobiano del cambio di dominio e verifica di visibilità tra il ricevitore e il punto di hit (1 shadow ray).
4. Confronto contro il Path Tracer (M48-D) per bias/varianza e gate di fallback su DragonGI.
Il Radiance Cache fornisce già la validazione geometrica (piano della cella, distanza) richiesta al punto 1.
