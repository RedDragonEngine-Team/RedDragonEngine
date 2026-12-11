# Mandato 35 — Normal Mapping, Tangent Space & Geometry Transform Report (WS10)

- **Classificazione**: `GPU_VERIFIED`
- **File principali**:
  - `crates/engine_render/src/material_normal.wgsl`
  - `crates/engine_render/src/shaders.rs`
  - `crates/engine_render/src/vulkan/rtx_production.rs`
  - `crates/engine_assets/src/lib.rs`

## 1. Verifica e Correzioni Lungo l'Intera Pipeline Geometrica

1. **Importazione glTF & MikkTSpace (`engine_assets/src/lib.rs`)**:
   - Le tangenti esplicite `(tx, ty, tz, tw)` con segno di handedness $w \in \{-1, +1\}$ vengono preservate; quando assenti vengono generate tramite `mikktspace` o fallback ortonormale continuo.
   - Per nodi con scala negativa ($\det(M_{3\times 3}) < 0$) l'importer e il TLAS gestiscono correttamente l'orientamento senza invertire l'illuminazione.
2. **Correzione Spazio Tangente nel Rasterizer (`shaders.rs`)**:
   - Rimosso il frame tangente discontinuo `up = select((0,1,0), (1,0,0), abs(n.y) > 0.999)` per il lobo anisotropo GGX, sostituendolo con la tangente continua derivata dai gradienti UV screen-space (`dpdx`/`dpdy` + `duvdx`/`duvdy`), coerente con `perturb_material_normal` e priva di cuciture sui poli delle sfere/superfici curve.
   - Aggiunto `@builtin(front_facing)` nel fragment shader per orientare correttamente le normali delle superfici `double_sided`, del fogliame `TwoSidedFoliage` e delle facce interne dei solidi dielettrici trasparenti.
3. **Correzione Spazio Tangente e Scala Non-Uniforme/Negativa in Hardware RTX (`rtx_production.rs`)**:
   - Con il passaggio ai **BLAS condivisi in spazio locale mesh** (`MeshTriGpu`), i bordi del triangolo `dp1_local = p1 - p0` e `dp2_local = p2 - p0` non sono più pre-trasformati in world space.
   - In `PROD_RT_WGSL`, `sample_hit_material` trasforma `dp1_local` e `dp2_local` in world space tramite `hit.object_to_world` (`o2w_lin * dp1_local`, `o2w_lin * dp2_local`) sia per il calcolo del footprint mip LOD (`texture_lod_world`) sia per `perturb_material_normal`, mentre le normali ai vertici vengono trasformate tramite la matrice normale inversa-trasposta $M^{-T}$ precalcolata per istanza (`RtxInstanceGpu::normal_col0..2`), con fallback automatico a `cross(dp1_world, dp2_world)` su triangoli privi di normali valide (zero `NaN`).
   - `perturb_material_normal` in `material_normal.wgsl` calcola `handedness = dot(cross(normal, tangent), dpdv)` e applica `sign(handedness)` al canale `Y` della normal map, garantendo parità esatta anche su UV specchiate e istanze con scala negativa (`scale = (-1, 1, 1)` verificato nel test GPU a 10.000 istanze).
