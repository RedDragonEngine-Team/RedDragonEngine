# MANDATO 43 — WS04: Ultimate Shadow Rendering & Active PCSS Certification

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Evidenze:** `D:\rde-m43-evidence\full_m43\screenshots\m43_prod_13_active_shadows_pcss.png`, `D:\rde-m43-evidence\debug_shadow\screenshots\m43_prod_13_active_shadows_pcss.png`

---

## 1. Risoluzione del Difetto Metodologico M42 (`shadow_pass = false`)

Nel Mandato 42 la scena `matched` del soggiorno riportava `shadow_pass = false` al frame di misura perché `ShadowAtlasCache` riutilizza correttamente le tile statiche dopo il primo frame e `WindowFill` era configurata come `LightKind::Rect` senza shadow map dedicata. Come stabilito dal Mandato 43 (§7), **nessuna scena con `shadow_pass = false` è stata utilizzata per certificare `DragonShadows`**.

## 2. Miglioramenti Tecnici M43 (`shaders.rs`)

1. **Rotazione Stocastica IGN del Blocker Search PCSS**:
   - L'anello a 8 campioni del blocker search PCSS è ora ruotato per pixel mediante Interleaved Gradient Noise `(ca, sa)` calcolato sulle coordinate schermo (`@builtin(position)`), eliminando le bande concentriche di quantizzazione della penombra (banding) sulle sorgenti estese (`source_radius > 0`).
2. **Contact Hardening & Conservazione delle Geometrie Sottili**:
   - Testato su `13_active_shadows_pcss` con **9 sbarre verticali sub-decimetriche** (`4.5 cm` di spessore, `ThinRailingBar_0..8`), trave orizzontale sospesa a `1.88 m` (penombra ampia), **5 sfere di contatto** poggiate direttamente sul pavimento (`r = 0.12..0.40 m`, ombra dura al punto di tangenza), personaggio completo `fsb_operator.glb` (`114.266` triangoli) e pendolo metallico dinamico (`DynamicShadowPendulum`).
3. **Obbligo `shadow_pass = true` Verificato via Asserzione Runtime**:
   - `DynamicShadowPendulum` ruota a ogni frame di warmup e di misura, invalidando le tile interessate nell'atlante ombre e forzando la rasterizzazione reale delle shadow map (`sun_cast_shadows = true` + `ActiveShadowSpot` con `cast_shadows = true`, `source_radius = 0.18 m`).
   - L'harness esegue `anyhow::ensure!(renderer.last_frame_signature.features.shadow_pass)` su ogni run della scena `12` (`13_active_shadows_pcss`), fallendo immediatamente qualora il pass ombre non fosse realmente attivo.

---

## 3. Costo GPU Misurato delle Ombre Attive (`1920×1080`, `--release`, 5 Ripetizioni)

Query hardware `vk::QueryType::TIMESTAMP` (`1 ns` tick) sulla RTX 3060 per `13_active_shadows_pcss` (`114.266` triangoli, `58` entità):

| Pass GPU Misurato | Tempo GPU (`ms`) | Note |
|---|---:|---|
| **`shadow_atlas_ms` (Rendering attivo tile shadow map)** | **`0.0740 ms`** | `shadow_pass = true` su tutti i 45 frame × 5 ripetizioni |
| `opaque_pbr_lighting_ms` (incluso 8-tap IGN PCSS + PCF + Contact Shadows) | `2.0111 ms` | Zero shadow acne, zero Peter-panning sulle sfere di contatto |
| `live_compute_hiz_ssr_and_taa_resolve_ms` | `1.2537 ms` | Stabilizzazione temporale delle penombre stocastiche |
| **Totale Frame GPU (`p50`)** | **`3.4842 ms`** (`287.0 FPS` GPU) | Vista diagnostica `ShadowVisibility` (`2.682 ms`) in `debug_shadow/` |
