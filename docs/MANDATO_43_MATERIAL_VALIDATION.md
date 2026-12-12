# MANDATO 43 — WS11, WS12, WS13, WS14 & WS15: Material Layering, Surface Fidelity, Characters & Environments

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Evidenze:** `D:\rde-m43-evidence\full_m43`, `D:\rde-m43-evidence\hdr_raster`, `D:\rde-m43-evidence\portraits`, `D:\rde-m43-evidence\comparisons`

---

## 1. Validazione Compensazione GGX Multi-Scattering Oltre il White Furnace (WS11)

Oltre alla conservazione energetica `1.000` nel forno bianco uniforme (`09_white_furnace`) sia in Raster sia nel Path Tracer (`64..512 SPP`), abbiamo costruito e certificato la scena dedicata **`15_colored_grazing_materials`** (`D:\rde-m43-evidence\full_m43\screenshots\m43_prod_15_colored_grazing_materials.png` + `.exr` / `.post.exr`) con:
- **Conduttori colorati**: Oro (`[1.00, 0.77, 0.34]`, `metallic = 1.0`) e Rame (`[0.96, 0.64, 0.54]`, `metallic = 1.0`) su 4 livelli di rugosità (`0.06, 0.28, 0.58, 0.92`).
- **Vernice stratificata ClearCoat**: Blu Cobalto (`[0.14, 0.34, 0.86]`, `clearcoat = 0.85`, `clearcoat_roughness = 0.06`) con doppio lobo speculare energeticamente conservativo.
- **Piastre ad angolo radente (~76°)** sotto controluce `GrazingBackRim` + IBL 4K `docklands_02_4k.exr`: verifica dell'innalzamento acromatico di Fresnel a incidenza radente senza sovra-saturazione né perdita di energia sulle rugosità elevate (`0.58` e `0.92`).

---

## 2. Qualità Texture, Subpixel Anti-Aliasing & Dettaglio Superficiale (WS12)

- **Filtraggio Anisotropico & Compressione GPU BC**: verificati attivi nel device Vulkan (`sampler_anisotropy = true`, `BC1_RGBA_UNORM`, `BC1_RGBA_SRGB`, `BC5_UNORM` per normal map, `RGBA8` lineare per roughness/metallic così da preservare intatti entrambi i canali senza cross-talk di compressione).
- **Toksvig Specular AA & Normal Variance**: attivo in `shaders.rs` per convertire la varianza subpixel delle normal map in incremento fisico di rugosità, evitando lo *specular shimmering* su metalli spazzolati (`M_Decor_Metal_104`, `anisotropy = 0.45`) e asfalto bagnato (`06_night_wet_neon_urban`).
- **Crop Nativi `480×320` a `1920×1080` (`D:\rde-m43-evidence\comparisons\`)**:
  - `crop_m42_vs_m43_fabric.png` (tappeto e tessuto divano con lobo Sheen): contrasto `std` migliorato da `49.94` a **`53.54` (`+7.2%`)**, gradiente di micro-trama da `1.821` a **`2.027` (`+11.3%`)**.
  - `crop_m42_vs_m43_curtain.png` (pieghe sottili della tenda in controluce): contrasto `std` migliorato da `40.26` a **`63.93` (`+58.8%`)** grazie alla rimozione della velatura della finestra retrostante e alla GTSO nelle pieghe.
  - `crop_m42_vs_m43_wood.png` (tavolino `ClearCoat` `M_Table_Coffee_Wood`): gradiente di venatura migliorato da `3.682` a **`3.737`** con highlight speculare coerente.

---

## 3. Personaggi Photorealistic & Stylized Anime (WS14)

Catture sia a figura intera (`full_m43`) sia in **primo piano ravvicinato del volto (`RDE_CLOSE=1`)** su `fsb_operator.glb` (`114.266` triangoli, 42 entità) in `D:\rde-m43-evidence\portraits\screenshots\`:
1. **Studio Fotorealistico (`03_fsb_operator_studio`)**:
   - Pelle (`face -> Subsurface`, `roughness = 0.58`), bulbo oculare (`eyes -> ClearCoat`, `roughness = 0.12`, riflesso corneale nitido), tessuto tattico e guanti (`uniform`, `gloves -> Cloth Sheen`).
   - Costo GPU in primo piano `1080p`: **`3.470 ms` (`288.2 FPS` GPU)**.
2. **Percorso Stylized / Anime Cinematografico (`07_anime_cinematic_stylized`)**:
   - Coesistenza nello stesso renderer unificato (`MaterialShadingModel::StylizedAnime`) con controllo bande cel-ramp, rim light calibrata e tone mapping `AgX` senza alterare i materiali PBR adiacenti.
   - Costo GPU figura intera `1080p`: **`2.987 ms` (`334.8 FPS` GPU)**.

---

## 4. Ambienti, Atmosfera, Coerenza Ottica & Inventario Reale Asset WS18 (`D:\materiale-per-engine`)

### Inventario Aggiornato WS18 (`8.023` File Reali Verificati, Sola Lettura)
Rispetto agli `8.008` file censiti in M42, la scansione ricorsiva aggiornata di `D:\materiale-per-engine` rileva **`8.023` file** (nessun file sorgente modificato o alterato):
- **Mesh & Scene 3D**: `6.219 .fbx`, `28 .blend`, `19 .glb`, `19 .usdc`
- **Texture, MaterialX & HDRI 4K**: `1.394 .jpg`, `179 .png`, `30 .exr` (inclusi `docklands_02_4k.exr`, `modern_evening_street_4k.exr`, `relax_inn_seaview_suite_4k.exr` e mappe `nor_gl_4k.exr` / `rough_4k.exr`), `19 .mtlx` (MaterialX), `19 .tres`, `12 .tga`, `2 .jpeg`
- **Archivi**: `75 .zip`

### Scene Reali Certificate
- **Interno Architettonico Reale (`01_modern_living_room`, `2.439.918` triangoli, `1.637` entità)**: camera interna `CineCameraActor0` calibrata, HDRI 4K `docklands_02_4k.exr` accoppiata alla trasmissione della finestra, GI dinamica + GTSO + SSR ray-cone + AgX. Testato nativamente a `1280×720`, `1920×1080`, `2560×1440` e **`3840×2160` (4K)**.
- **Esterno Architettonico ad Alta Densità Geometrica (`02_cozy_stone_house`, `14.270.408` triangoli, `483` entità)**: **`13.341 ms` GPU `p50` (`75.0 FPS` GPU)** a `1920×1080` nativo su RTX 3060 con oltre 14,2 milioni di triangoli!
- **Urbano Notturno Bagnato (`06_night_wet_neon_urban`, `3.004.756` triangoli)**: **`5.029 ms` GPU `p50` (`198.8 FPS` GPU)** con riflessi neon HDR non clampati sull'asfalto bagnato.
