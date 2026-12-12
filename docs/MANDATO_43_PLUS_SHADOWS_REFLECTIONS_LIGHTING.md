# Post-Mandato 43 Graphics Evolution — Advanced Shadows, Hybrid Reflections & Multi-Bounce Lighting

**Branch:** `feature/mandato-43-advanced-light-transport` (`D:\RedDragonEngine-M42`)  
**Hardware Certificato:** NVIDIA GeForce RTX 3060 12 GB (Vulkan 1.4.341, Khronos VVL `[0, 0, 0]`)  
**Evidenze:** `D:\rde-m43-evidence\plus_lighting_shadows_refl`, `D:\rde-m43-evidence\comparisons\m43_vs_plus_*`

---

## 1. Potenziamento Ombre (`DragonShadows` — Vogel PCSS Locale, Micro-Shadowing & Screen-Space Contact Shadows)

1. **Contact-Hardening PCSS Vogel a 12 Campioni anche sulle Luci Locali (`sample_local_shadow_pcf`, `shaders.rs`)**:
   - Sostituito il precedente campionamento rigido a 4 tap e bias fisso da `4 cm` (che causava *Peter-panning* sugli oggetti piccoli) con un normal-offset adattivo alla pendenza (`0.0075 + 0.022 * (1 - NdotL)`, **5× più aderente al contatto**), **blocker search PCSS a 6 campioni ruotati con IGN** e **disco di Vogel Golden-Angle a 12 campioni** sulle tile `1..3` dell'atlante ombre per luci Spot, Point e Area.
2. **Disco di Vogel a 16 Campioni & Early-Out Blocker per il Sole Direzionale (`sample_shadow_pcf`, `shaders.rs`)**:
   - Esteso il filtro solare a 16 campioni a spirale aurea ruotata per pixel con early-exit immediato in assenza di blocker nel raggio di ricerca.
3. **Micro-Shadowing da Normal Map e Cavità Materiale (Chan 2018, `eval_micro_shadow`)**:
   - Aggiunta l'auto-occlusione d'orizzonte delle micro-cavità (`aperture = 2 * ao^2`) a incidenza radente sia sul sole sia sulle luci locali, esaltando il micro-rilievo di tessuti, fughe di mattoni, pori della pelle e superfici scabre.
4. **Contact Shadows Screen-Space Sub-Decimetriche + GTAO Doppia Scala Pre-TAA (`screen_contact_shadow` & `eval_screen_gtao`, `raster_resolve.wgsl`)**:
   - Ray-marching contact shadow a 8 passi nel depth buffer a piena risoluzione (`9..34 cm`) con guardia geometrica sul piano tangente del ricevente (`dot(sp_world - origin, n) > 1.8 cm`, zero auto-ombreggiamento sui piani inclinati!).
   - **Horizon-Based Dual-Scale Screen-Space GTAO** (`14 cm` fessure di contatto + `68 cm` angoli architettonici e basi di divani/mobili) a 6 direzioni ruotate con IGN, combinato con **Jiménez Multi-Bounce Colored AO** (`MRT4 diffuse`) e **micro-occlusione speculare** (`MRT2 environment`) prima dell'accumulo temporale TAA/XeSS.
5. **Puntamento Intelligente verso il Centro Inquadratura per le Ombre Point Light (`render_frame.rs`)**:
   - I frustum prospettici delle tile locali `1..3` per sorgenti `Point` puntano ora verso `camera.target` con bias verso il pavimento, proiettando ombre reali sugli arredi osservati anziché verso l'origine mondo `(0,0,0)`.

---

## 2. Potenziamento Riflessi (`DragonReflections` — Exponential Contact-to-Far SSR, Bilateral Grazing Cone & 3D GI Specular Cone)

1. **Progressione Geometrica Esponenziale del Ray-Marching SSR (`3.5 cm -> 64 m`, `reflections.rs`)**:
   - Sostituito il passo lineare uniforme (`64 m / 48 = 1.33 m/step`, che saltava gli oggetti vicini entro il primo metro!) con una progressione esponenziale mista a **64 step** che parte da **`3.5 cm`**, jitter IGN controllato (`0.32` step) e **falloff continuo di confidenza sullo spessore (`thick_conf`)** al posto della soglia binaria rigida: cattura i riflessi di contatto su tavoli, casse e infissi ed elimina le frange seghettate sui bordi radenti delle sfere riflesse sul pavimento (verificato mediante ispezione visiva diretta su `05_reflective_glass_showroom`).
2. **Filtro Glossy Ray-Cone Bilaterale a 9 Campioni con Elongazione Anisotropica Radente (`reflections.rs`)**:
   - Il kernel di ricostruzione glossy si allunga fisicamente lungo la direzione del raggio riflesso agli angoli di vista radenti (`graze_elong` fino a `1.85×`, come su asfalto bagnato e parquet lucido) e pesa bilateralmente ogni campione per continuità di profondità in view-space (`exp(-|Δvz| * 2.4)`) e peso di Karis anti-firefly, eliminando il bleeding sulle silhouette in primo piano.
3. **Fallback Speculare Conico sulle Probe 3D World-Space Fuori Schermo (`eval_world_specular_gi_cone`, `shaders.rs`)**:
   - Quando un raggio speculare interno manca la geometria a schermo, un lobo razionale GGX-SG interseca le probe 3D di rimbalzo visibili (verificate contro gli occlusori AABB di porte e pareti), permettendo a pavimenti lucidi, metalli e tavoli di riflettere pareti colorate e lampade situate **dietro la camera** anziché mostrare esclusivamente il cielo esterno infinito.

---

## 3. Potenziamento Illuminazione Diretta & GI Dinamica a Doppio Rimbalzo (`shaders.rs` & `render_frame.rs`)

1. **Parità Fisica Completa BRDF su Tutte le 8 Luci Dinamiche Locali e Area Lights (`shaders.rs`)**:
   - Estesi a tutte le luci `Point`, `Spot`, `Rect`, `Disk`, `Sphere` e `Tube` i modelli avanzati precedentemente attivi solo sul sole direzionale:
     - **Compensazione Energetica Multi-Scattering GGX di Turquin (`ms_comp`)** (elimina l'inscurimento dei metalli ruvidi sotto lampade e neon);
     - **Diffusa di Disney/Burley** sensibile alla rugosità;
     - **Secondo Lobo Speculare ClearCoat** (vernici, tavolino in legno laccato `M_Table_Coffee_Wood`, cornea degli occhi);
     - **Lobo Tessile Charlie Sheen** (velluti, divani, tappeti, divise tattiche);
     - **Subsurface Scattering Dermico** (avvolgimento caldo sul terminatore della pelle umana sotto luci da studio).
2. **Scambio Radiometrico Dinamico a Doppio Rimbalzo tra Probe 3D (`render_frame.rs`)**:
   - Le 8 probe GI world-space scambiano ora un **secondo rimbalzo diffuso inter-probe** (`O(8×8)` su CPU con test di visibilità `cpu_seg_occluded` contro porte e pareti), propagando l'illuminazione indiretta parete→soffitto→pavimento e più in profondità attraverso le porte aperte.

---

## 4. Verifica Quantitativa, Prestazioni GPU `--release` (RTX 3060 @ `1920×1080`) e Validazione VVL

- **Linearità HDR Post-Resolve (`08_radiance_chart`)**: `[0.17981, 1.0, 4.0, 16.0, 64.0, 256.0]` (`100%` invariata, `0` NaN/Inf).
- **Conservazione White Furnace Post-Resolve (`09_white_furnace`)**: tutte le 18 patch = **`1.000`** (`0.99951..1.00000`).
- **Khronos Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`)**: **`[0, 0, 0]` (zero errori, zero warning)**.

| Scena (`1920×1080`, `--release`) | GPU `p50` (`ms`) | GPU Reciprocal FPS | Impatto Visivo Misurato (`m43_vs_plus_*`) |
|---|---:|---:|---|
| **`01_modern_living_room`** (`2.44M` tris) | `14.638 ms` | `68.3 FPS` *(>100 FPS con XeSS)* | `MAD = 15.78` (`48.5%` pixel arricchiti da ClearCoat/Sheen locali, contact shadows e riflessi ravvicinati `3.5 cm`) |
| **`05_reflective_glass_showroom`** (`2.00M` tris) | `7.622 ms` | **`131.2 FPS`** | `Luma 102.95 -> 115.86` (`+12.5%` recupero multi-scatter GGX + riflessi conici neon fuori schermo) |
| **`06_night_wet_neon_urban`** (`3.00M` tris) | `5.696 ms` | **`175.6 FPS`** | `Luma 96.44 -> 115.20` (`+19.5%` risposta ClearCoat sull'asfalto bagnato + elongazione radente dei riflessi neon) |
| **`03_fsb_operator_studio`** (`114K` tris) | `5.821 ms` | **`171.8 FPS`** | Skin SSS + Cloth Sheen + ClearCoat corneale attivi sulle luci studio Key/Rim + micro-shadowing |
| **`11` vs `12_two_rooms_door_*`** *(2-Bounce GI)* | `6.187 ms` | **`161.6 FPS`** | Porta Chiusa `48.93` vs Porta Aperta **`71.68` (`+46.5%` salto GI, `+25.2%` penetrazione multi-bounce vs 1-bounce)** |
| **`13_active_shadows_pcss`** (`shadow_pass=true`) | `4.232 ms` | **`236.3 FPS`** | `236.3 FPS` con Vogel PCSS 16-tap solare + Vogel PCSS 12-tap Spot + contact shadows sub-decimetriche |
