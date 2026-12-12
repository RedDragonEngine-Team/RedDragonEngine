# MANDATO 46 — WS07: Ray-Guided Fresnel-Focused Colored Refractive Caustics

## 1. Implementazione (`crates/engine_render/src/vulkan/rtx_production.rs`)
In `trace_shadow_transmittance` (Hardware Ray Query `VK_KHR_ray_query`):
- Quando un raggio d'ombra interseca una geometria trasmissiva (`transmission > 0.05`):
  1. Ricostruisce la normale geometrica del triangolo colpito in spazio mondo.
  2. Calcola l'angolo di incidenza `cos_inc = abs(dot(n_world, ray_dir))`.
  3. Applica **Fresnel rim darkening** sui bordi radenti e **optical-axis focusing boost**:
     `caustic_focus = 1.0 + pow(cos_inc, 5.0) * (ior - 1.0) * 2.4 * smooth_g`
     dove `smooth_g = clamp(1.0 - roughness * 2.2, 0.0, 1.0)` attenua automaticamente la focalizzazione su vetri satinati/frosted.
  4. Modula il flusso trasmesso con la tinta di assorbimento Beer-Lambert del materiale, proiettando caustiche colorate concentrate sulle superfici riceventi.

## 2. Evidenza Visiva Verificata
Ispezione diretta di `D:\rde-m46-evidence\benchmarks\m46_rtx_optical\m46_prod_20_optical_glass_caustics_lab.png`:
- Sotto la sfera smeraldo: nucleo caustico verde intenso circondato da bordo d'ombra Fresnel.
- Sotto il cristallo crown: macchia luminosa focalizzata ad alta energia sul pavimento in pietra.
- Sotto il cristallo ambra: caustica dorata calda.
- Sotto il vetro cobalto: caustica blu satura.
- Sotto la sfera frosted: ombra diffusa morbida senza hotspot artificiali.
- **Costi e validazione:** `14.868 ms` (`67.3 FPS`) a 1080p su RTX 3060, VVL `[0, 0, 0]`.
