# Advanced Destruction, Deformation & Physical Simulation (Mandato Operativo 08)

## 1. Audit Iniziale & Architettura Prima / Dopo
- **Prima**:
  - `plan_impact_voronoi_fracture` generava box axis-aligned uniformi anziché veri poliedri Voronoi convessi.
  - `PhysicsWorld::add_body` non validava input non-finiti (`NaN`/`Inf`) o dimensioni degenerate `<= 0`.
  - `SurfaceImpactResolver` copriva solo 5 superfici (mancavano `Concrete`, `Asphalt`, `Brick`, `Ice`, `Water`, `Sand`, `Snow`).
  - Mancavano un solver dedicato per catene di capelli anime (`HairStrandChain`), un solver heightfield locale per fluidi (`ShallowWaterGrid`), una griglia termica/fuoco spaziale limitata (`ThermalPropagationGrid`), un tracker incrementale per l'invalidazione locale della NavMesh (`NavObstacleDirtyTracker`) e il `SimulationLodTier`.
- **Dopo**:
  - **Fase B (Stabilità Numerica, Substepping & Materiali)**:
    - Guardie `is_finite()` + clamp `>= 0.005` in `PhysicsWorld::add_body` (`lib.rs`) e `step_substepped(dt, substeps, velocity_iters)` per rapporti di massa elevati.
    - `SurfaceImpactResolver` esteso a 12 superfici fisiche (`collision_system.rs`).
  - **Fase C (Frattura Voronoi 3D Reale & GeometryCollection)**:
    - `voronoi_fracture_box` (`voronoi_fracture.rs`): clipping poliedrico 3D Sutherland-Hodgman su half-space per generare `PolyhedralShard` chiusi con volume conservato, centro di massa, normale, UV e `GeometryCollection` gerarchica con legami (`ClusterBond`) e distacco progressivo.
  - **Fase E (Capelli Anime, Tessuti, Corde & Soft Body)**:
    - `HairStrandChain` & `HairSimProfile` (`hair_cloth.rs`: `Short`, `Long`, `Ponytail`, `AnimeStylized`, `Fur`) con collisione sferica su testa/spalle e conservazione della silhouette.
  - **Fase F (Fluidi Shallow-Water, Fuoco Termico & Campi di Forza)**:
    - `ShallowWaterGrid` (onde, spruzzi, scia e campionamento altezza per galleggiamento), `ThermalPropagationGrid` (propagazione vento + spegnimento pioggia), `ShockwaveForceField` (`RadialBlast`, `Vortex`, `DirectionalWind`, `GravityZone`).
  - **Fase G (Simulation LOD & NavMesh Incrementale)**:
    - `SimulationLodTier` (`Full`, `Simplified`, `ReducedRate`, `Aggregate`, `VisualOnly`, `Dormant`) e `NavObstacleDirtyTracker` (`sim_lod.rs`).

## 2. Validazione & Benchmark
- `engine-cli bench-physics`
- `engine-cli validate-physics --out docs/benchmarks/physics_validation_report.json` (14 scene verificate + discovery dinamica dei progetti su disco).
