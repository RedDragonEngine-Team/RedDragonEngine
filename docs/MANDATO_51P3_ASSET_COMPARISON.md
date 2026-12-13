# MANDATO 51-P3 — ANALISI COMPARATIVA DEGLI ASSET PROTAGONISTA (`WS00`, `WS01`, `WS02`)

## 1. Inventario & Integrità SHA-256 (`WS00`)

Tutti gli asset originali sono stati preservati intatti e verificati tramite hash crittografico `SHA-256`:

| Asset | Percorso | Dimensione | SHA-256 | Stato |
|---|---|---|---|---|
| **Nuovo Protagonista Meshy 7.5 (Originale)** | `C:\Users\Marco\Downloads\protagonista.glb` | 84,52 MB | `53c17f28d705b6b0ac21b95025eeee8bc804ef3d0da39d9a91cbee427c6de15b` | Intatto |
| **Nuovo Protagonista Meshy 7.5 (Copia Progetto)** | `projects/MetallariVsTruzzi/Content/Characters/Salvo_M75/Salvo_Meshy75.glb` | 84,52 MB | `53c17f28d705b6b0ac21b95025eeee8bc804ef3d0da39d9a91cbee427c6de15b` | Bit-exact |
| **Precedente Salvo Meshy (Originale)** | `C:\Users\Marco\Downloads\Meshy_AI_ironclad_rebel_rigged_20261212_animate (1).glb` | 36,74 MB | `b7ffe541564a235dfbbe139e0f84db9bf35ddfe68af6565b9bcd2162e69beb6d` | Preservato |
| **Precedente Salvo (Copia Progetto)** | `projects/MetallariVsTruzzi/Content/Characters/Salvo/Salvo_Ironclad.glb` | 36,74 MB | `b7ffe541564a235dfbbe139e0f84db9bf35ddfe68af6565b9bcd2162e69beb6d` | Preservato |
| **Remy Fallback** | `assets/characters/remy/Remy.glb` | — | Preservato come fallback engine | Preservato |
| **Libreria Condivisa Mixamo** | `assets/animations/mixamo/*.fbx` | 39 file FBX v7700 (60 FPS) | Catalogo `library_catalog.json` | Preservata |

Non sono presenti esportazioni separate `.fbx`, `MeshyRig` o `UE5` in `C:\Users\Marco\Downloads` per `protagonista`: l'unico asset sorgente è `protagonista.glb` (esportazione glTF 2.0 binaria con rig Mixamo 24-bone e 2 animazioni native).

---

## 2. Analisi Tecnica Comparativa (`WS01`, `WS02`)

Misurazioni estratte da `D:\rde-m51p3-evidence\audit\ws00_ws01_asset_audit.json` e verificate visivamente in condizioni identiche in **Blender 5.3** (`D:\rde-m51p3-evidence\reference_blender\`) e **RedDragonEngine Vulkan 1080p** (`D:\rde-m51p3-evidence\comparison\`):

| Parametro / Criterio | Precedente Salvo (`Salvo_Ironclad.glb`) | Nuovo Salvo Meshy 7.5 (`Salvo_Meshy75.glb`) | Vincitore / Motivazione |
|---|---|---|---|
| **Triangoli / Vertici** | 10.000 tri / 10.895 vert (4.892 saldati) | **10.000 tri / 10.854 vert (4.830 saldati)** | Pari (0 degeneri, 15.000 edge manifold, 0 non-manifold) |
| **Mesh / Primitive / Materiali** | 1 mesh / 1 primitiva / 1 materiale PBR | 1 mesh / 1 primitiva / 1 materiale PBR (`doubleSided: true`) | Pari (singola draw call personaggio) |
| **Risoluzione BaseColor** | 4096×4096 RGB PNG | **8192×8192 RGB PNG (Ultra 8K!)** | **Nuovo Meshy 7.5** (+4× densità texel nativa) |
| **Risoluzione Normal Map** | 4096×4096 RGB PNG | 4096×4096 RGB PNG | Pari (micro-dettaglio più pulito sul nuovo) |
| **Risoluzione Metallic/Roughness** | 2048×2048 RGB PNG | **4096×4096 RGB PNG** | **Nuovo Meshy 7.5** (+4× precisione su borchie/zip/catena) |
| **Attributi Vertice** | `POSITION, NORMAL, TANGENT (w=+1), TEXCOORD_0, JOINTS_0, WEIGHTS_0` | `POSITION, NORMAL, TANGENT (w=+1), TEXCOORD_0, JOINTS_0, WEIGHTS_0` | Pari |
| **Rest Pose / Dimensioni Locali** | **A-Pose** (`0,7505 × 1,80 × 0,4114 m`, mani basse a `Y=0,966 m`) | **T-Pose nativa** (`1,9906 × 1,80 × 0,4302 m`, braccia orizzontali `Y=1,44 m`) | **Nuovo Meshy 7.5** (allineamento nativo 1:1 con Mixamo T-Pose) |
| **Scheletro & Ossa** | 24 joint (`mixamorig:*` + `headfront`), `Armature scale=0.01`, 0 dita, 0 morph | 24 joint (`mixamorig:*` + `headfront`), `Armature scale=0.01`, 0 dita, 0 morph | Pari gerarchia (drop-in compatibile con tutti i socket e 94 clip) |
| **Animazioni Native Embedded** | `Running` (0,633s), `Walking` (1,033s) | `Running` (0,633s), `Walking` (1,033s) | Pari |
| **Qualità Volto & Occhi** | Pelle tendente al bianco ceramica, occhi meno definiti | **Pelle calda naturale, iridi/ciglia/sopracciglia nitidissime** | **Nuovo Meshy 7.5** (netta superiorità senza ritocchi texture) |
| **Capelli, Giacca & Accessori** | Plettro bianco piatto, borchie morbide | **Catenina intrecciata metallica, plettro d'argento, borchie cromate, pieghe pelle 8K** | **Nuovo Meshy 7.5** |
| **Mani** | Dita fuse con artefatto a punta in corsa (visibile in Blender) | **Mani meglio proporzionate senza stiramento a punta in corsa** | **Nuovo Meshy 7.5** |

---

## 3. Verdetto Oggettivo (`WS02`)

Il nuovo protagonista **Meshy 7.5 (`Salvo_Meshy75.glb`)** è **oggettivamente superiore** al precedente `Salvo_Ironclad.glb` su tutti i fronti critici (definizione del volto e degli occhi 8K, tono naturale della pelle senza dover alterare le texture, dettagli metallici della catenina/plettro/borchie in MR 4K, assenza di artefatti sulle mani in corsa e **T-Pose nativa** per retargeting pulito) a **parità esatta di costo geometrico (`10.000` triangoli, `1` draw call)**. È quindi promosso a protagonista canonico di **MetallariVsTruzzi**, conservando `Salvo_Ironclad.glb` e `Remy.glb` come varianti selezionabili non distruttive (`WS11`).
