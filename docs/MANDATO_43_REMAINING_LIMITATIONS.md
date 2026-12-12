# MANDATO 43 — Remaining Limitations & Honest Engineering Boundaries

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Data:** 12 dicembre 2026

In conformità con i principi di rigore scientifico del Mandato 43 (§1, §10, §27), documentiamo senza alcuna omissione i limiti residui e i confini tecnici attuali:

1. **Soak Test Continuo da 30 Minuti Omesso su Istruzione Esplicita dell'Utente**:
   - L'utente ha richiesto esplicitamente di eseguire tutte le attività del mandato **eccetto il soak test da 30 minuti** per procedere immediatamente alla pubblicazione su GitHub.
   - La stabilità runtime, il cambio dinamico tra i profili (`High`, `Ultra`, `RtxHybrid`), il cambio `render_scale`, l'esecuzione live di XeSS-SR e la pulizia dei **Khronos Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`)** sono stati comunque verificati realmente (inclusa la correzione del flag Vulkan `independent_blend` intercettato da VVL), mentre l'harness `RDE_SOAK_SECONDS=1805` resta pronto per la sessione notturna pre-merge.

2. **SDK Proprietari Esterni Assenti sulla Workstation (`DLSS-SR`, `DLSS-RR`, `NRD`, `RTXDI`, `RTXGI`, `FSR 3`)**:
   - Solo **Intel XeSS-SR v3.0.2 (`libxess.dll` ABI `2.0.2`)** disponeva di SDK e runtime ufficiale verificato sulla macchina ed è stato portato a piena integrazione realtime persistente (`124.5 – 152.4 FPS` GPU a 1080p).
   - Per NVIDIA DLSS (SR/RR) mancano l'SDK C/C++ NGX e un `AppID` ufficiale NVIDIA; per NRD, RTXDI, RTXGI e AMD FidelityFX mancano i binari SDK locali. Nessuno di questi SDK è stato simulato o falsamente dichiarato attivo.

3. **Architettura GI World-Space a Budget Fisso (`8` Probe Dinamiche + `4` Occlusori Slab AABB)**:
   - La nuova GI dinamica world-space M43 risolve efficacemente il trasporto indiretto fuori schermo, il color bleeding e il blocco/passaggio attraverso porte chiuse o aperte con un costo GPU molto contenuto su RTX 3060, ma non equivale a una cache radiometrica mondiale illimitata (es. Lumen hardware ray-traced su migliaia di surfel o griglie DDGI multi-clipmap con ray-tracing per probe). In architetture labirintiche con decine di stanze simultanee sarà opportuno estendere il numero di occlusori o alimentare l'aggiornamento di visibilità delle probe tramite `VK_KHR_ray_query`.

4. **Aggiornamento Dinamico dell'Environment Map in `PersistentRtxEngine` (`HybridRtxRealtime`)**:
   - Quando `PersistentRtxEngine` è già inizializzato con una HDRI (es. `docklands_02_4k.exr`) e una scena successiva sostituisce l'HDRI a caldo (come `unit.exr` in `09_white_furnace`), il buffer environment lato RTX mantiene la prima HDRI se non viene forzato il re-upload. Il percorso Raster e il Path Tracer aggiornano invece immediatamente l'ambiente e conservano `1.00000` su tutte le 18 patch del forno bianco; `08_radiance_chart` e `01_modern_living_room` in RTX Hybrid preservano regolarmente l'intera linearità HDR (`0.18..256.0`).

5. **Rifrazione Ray-Traced Multi- Rimbalzo e Caustiche Fisiche**:
   - La nuova pipeline per i vetri dielettrici (`is_glass_like` + MRT write-mask + depth ordering) ha eliminato la velatura grigia del Mandato 42 (`+93%` gradiente finestra) e gestisce lastre multiple sovrapposte (`14_layered_glass_optics`), ma la rifrazione del background nei materiali raster resta un'approssimazione ottica thin-walled senza tracciamento di raggi rifratti multi-interfaccia o photon mapping di caustiche volumetriche in tempo reale.

6. **Verifica Display Fisico HDR10 PQ**:
   - L'intera pipeline interna e i dump `.exr` / `.post.exr` sono certificati lineari fino a `256.0`, ma la cattura swapchain e la validazione visiva avvengono su swapchain SDR `UNORM` con tone mapping `AgX` perché non è collegato uno strumento di calibrazione colorimetrica hardware HDR10.
