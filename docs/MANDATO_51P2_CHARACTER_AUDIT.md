# MANDATO 51-P2 — AUDIT COMPLETO DEL PERSONAGGIO (`WS00`–`WS05`)

## 1. Verifica Baseline e Provenienza Non Distruttiva (`WS00`)

- **File originale Meshy (sola lettura)**: `C:\Users\Marco\Downloads\Meshy_AI_ironclad_rebel_rigged_20261212_animate (1).glb`
- **Copia canonica nel progetto**: `projects/MetallariVsTruzzi/Content/Characters/Salvo/Salvo_Ironclad.glb`
- **SHA-256 bit-a-bit verificato**: `b7ffe541564a235dfbbe139e0f84db9bf35ddfe68af6565b9bcd2162e69beb6d` (`sha256_match = true`, zero modifiche distruttive all'originale).
- **Chiarimento metriche personaggio vs scena completa (`WS00`)**:
  - **Solo protagonista Salvo**: `10.000` triangoli, `10.895` vertici (`4.892` posizioni 3D saldate + `6.003` split lungo le cuciture UV), `24` joint glTF (`25` nodi scheletrici a runtime includendo il nodo radice `Armature` con scala `0.01`), `1` draw call mesh (`StylizedAnime`), altezza `1,800 m`, larghezza `0,751 m`, profondità `0,411 m`.
  - **Intera scena Piazza Noce (Palermo) a 1920×1080 su NVIDIA GeForce RTX 3060**: `61–65` draw call totali, `2.730.959 – 2.736.991` triangoli sottomessi, frame time GPU `12,30 – 13,94 ms` (`72–81 FPS`), VRAM residente complessiva `~880 MiB` (di cui `192,0 MiB` qualora le mappe 4K/2K del personaggio siano mantenute RGBA8 mipmappate non compresse, riducibili a `48,0 MiB` con compressione GPU BC7/BC5).
- **Catture baseline controllate**: `D:\rde-m51p2-evidence\baseline\{01_baseline_front.png, 02_baseline_face.png, 03_baseline_rear.png}`.

---

## 2. Audit Geometrico e Topologico (`WS01`)

| Metrica | Valore Misurato | Esito |
|---|---|---|
| Vertici renderizzati / Posizioni 3D uniche | `10.895` / `4.892` | OK |
| Triangoli totali / Triangoli degeneri | `10.000` / `0` | 100% pulito |
| Area triangoli min / max | `8,89e-7 m²` / `7,27e-3 m²` | Nessun collasso |
| Spigoli manifold (2 tri) / bordo (1 tri) / non-manifold (>2 tri) | `15.000` / `0` / `0` | Mesh 100% watertight manifold |
| Isole connesse | `1` (`4.892` vertici saldati) | Singolo guscio continuo |
| Normali unitarie (`min..max`) | `0,9999999 .. 1,0000001` | Normalizzate |
| Segno tangenti (`tangent.w`) | `+1,0` su `10.895 / 10.895` vertici | Orientamento coerente |
| Distribuzione triangoli per fascia d'altezza | Piedi/caviglie (`0..0,25 m`): `1.880` · Gambe (`0,25..0,92 m`): `1.640` · Bacino/busto/braccia (`0,92..1,48 m`): `3.168` · Testa/collo/capelli (`1,48..1,80 m`): `3.312` | Ottima densità su testa/capelli (`33,1%`) |

- **Limiti geometrici rilevati da Meshy**:
  1. Le mani sono modellate a pugno chiuso/semi-chiuso in un'unica superficie continua senza separazione topologica tra le singole falangi.
  2. Occhi, sopracciglia e labbra appartengono alla stessa superficie watertight del volto (privi di bulbi oculari separati o morph target FACS pre-esistenti), rendendo essenziale una pipeline combinata di segmentazione texture 3D + osso facciale `headfront` + shader multi-dominio.

---

## 3. Audit Texture Originali (`WS02`)

Contact sheet originale archiviata in `D:\rde-m51p2-evidence\textures\contact_sheet_baseline.png`:

1. **BaseColor (`4096×4096`, media RGB `[58.1, 47.2, 49.9]`)**:
   - **Frammentazione UV del volto**: la faccia anteriore è suddivisa da Meshy in oltre 6 isole UV disgiunte (`front_face_uv_pixel_box_4096 = [0, 114, 3966, 4096]`), con fondo nero (`RGB [0,0,0]`) nei gutter UV che causava *bleeding* scuro lungo le cuciture ai livelli mipmap superiori.
   - **Difetti AI sul volto**: pelle sovraesposta/ceramica sulla fronte e sull'arcata sopraccigliare, macchia grigia triangolare generativa sulla guancia/mandibola e labbra pallide prive di leggibilità anime.
   - **Riflessi plastici incorporati sui vestiti**: forti riflessi grigio-bianchi *baked* nella BaseColor della giacca in pelle nera e della T-shirt.
2. **Normal Map (`4096×4096`, media RGB `[126.4, 126.7, 244.9]`)**:
   - Micro-rumore ad alta frequenza sulla pelle del viso che accentuava l'effetto ceramica/plastica sotto luce radente.
3. **Metallic/Roughness ORM (`2048×2048`)**:
   - **Canale R (Ambient Occlusion)**: `[min=254, mean=255.0, max=255]` — **AO completamente assente** nell'export Meshy.
   - **Canale G (Roughness)**: `[min=83, mean=140.6 (0.55), max=255]` — roughness semi-lucida uniforme (~`0,55`) condivisa indistintamente tra pelle umana, cotone, cuoio e capelli (causa primaria dell'effetto plastica).
   - **Canale B (Metallic)**: `[min=0, mean=5.0, max=246]` — presente su borchie/cerniere ma incompleto su ciondolo e fibbia.

---

## 4. Audit Scheletrico e Pesi di Skinning (`WS03`)

- **24 joint glTF** (`mixamorig:Hips` .. `mixamorig:RightToeBase`, più `mixamorig:HeadTop_End` e l'osso facciale `headfront` con `36` vertici pesati sul volto anteriore). A runtime l'importer glTF espone **25 ossa** includendo il nodo padre `Armature` (`scale = 0.01`), preservando la catena gerarchica esatta.
- **Somma pesi per vertice**: `[0,9999998 .. 1,0000001]`; istogramma influenze attive: `1 osso: 222`, `2 ossa: 3.589`, `3 ossa: 1.921`, `4 ossa: 5.163` (`0` vertici orfani).
- **Difetto strutturale di skinning Meshy individuato (`WS03` / `WS22`)**:
  - `mixamorig:Spine2` influenzava appena **72 vertici** (`>0.05`), mentre `mixamorig:RightShoulder` catturava **2.981 vertici** (contro `1.807` di `LeftShoulder`) e `mixamorig:RightArm` **1.748 vertici** (contro `700` di `LeftArm`), sconfinando oltre il piano sagittale sul petto e sul bavero della giacca. Questo difetto è stato risolto in modo generico in `engine_animation::skinning::repair_humanoid_torso_shoulder_weights`.

---

## 5. Risoluzione Discrepanza Animazioni (14 vs 12 Clip) e Libreria Condivisa (`WS04`–`WS05`)

- **Spiegazione esatta delle 14 clip registrate nel baseline M51-P**:
  1. **2 clip native incorporate nel GLB Meshy**: `Walk` (da `Walking`), `Run` (da `Running`).
  2. **2 clip companion glTF retargetizzate da `assets/characters/remy/`**: `PistolIdle`, `Shooting` (la terza clip companion `Idle` veniva caricata e poi sovrascritta alla chiave `"Idle"` da `player_clips.json`).
  3. **10 clip FBX elencate in `Content/Data/player_clips.json`**: `Idle`, `Jump`, `Dodge`, `GuitarPlaying`, `Death`, `anim.combat.light_1`, `anim.combat.heavy_punch`, `anim.combat.guitar_sweep`, `anim.combat.growl_roar`, `anim.combat.ultimate_scream`.
  - Totale chiavi uniche nella `BTreeMap` a runtime: **`2 + 2 + 10 = 14 clip`**.
- **Espansione M51-P2**:
  - Integrate **39 animazioni Mixamo Binary FBX v7700 (60 fps)** nella **libreria condivisa dell'engine** (`assets/animations/mixamo/library_catalog.json`), riutilizzabili da tutti i progetti tramite il prefisso `EngineMixamo/<clip>.fbx`.
  - Integrate **41 clip direzionali, corpo a corpo e weapon lifecycle** in `Content/Animations/Salvo/`, portando il set attivo verificato di Salvo in `player_clips.json` a **78 stati animati distinti**.
