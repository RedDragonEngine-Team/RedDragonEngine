# MANDATO 51-P2 — ANIME CHARACTER RENDERING & VALIDAZIONE 11 PRESET (`WS12`–`WS20`)

## 1. Consolidamento nel Renderer Vulkan Canonico (`crates/engine_render/src/shaders.rs`)

Tutte le migliorie di rendering anime del personaggio sono state integrate direttamente nel modello canonico `MaterialShadingModel::StylizedAnime` (`shading_model == 4u`) del pipeline forward/clustered Vulkan 1.3 di RedDragonEngine, **senza introdurre alcun renderer parallelo** e mantenendo **zero draw call aggiuntive** (`62` draw call totali per l'intera scena di Piazza Noce).

---

## 2. Modelli Multi-Dominio Specializzati (`WS12`–`WS16`)

Lo shader `shading_model == 4u` distingue dinamicamente per-pixel i domini fisici/artistici a partire dai parametri PBR standard (`base_albedo`, `roughness`, `metallic`, `mat_ao`, `n`, `n_geom`):

1. **Anime Skin & Face Shading (`WS12`, `WS13`)**:
   - **Normali facciali stabilizzate**: blend controllato (`45%`) verso la curvatura sferica geometrica del capo (`n_face_smooth`) sul dominio pelle, eliminando le micro-isole d'ombra triangolari su guance e naso ma preservando le ombre portate sotto il mento e la frangia.
   - **Subsurface Wrap & Rose-Terracotta Shadow Tint**: transizione cel morbida (`edge_soft = 0.14`) con wrap diffusivo (`+0.22`), banda terminatore sottosuperficiale calda (`vec3(0.24, 0.06, 0.05)`) e tinta d'ombra rosa-ambra (`vec3(0.62, 0.40, 0.37)`) in sostituzione della precedente tinta grigio-fredda che ingrigiva la carnagione.
   - **Soppressione totale riflessi plastici sulla pelle** (`roughness ≈ 0.77`).
2. **Anime Eye Cornea Response (`WS14`)**:
   - Sul dominio corneale a bassa roughness (`roughness < 0.22`), doppio step speculare nitido (`smoothstep(0.965, 0.988, ndh)` + alone secondario `0.88..0.93`) combinato con il catchlight ad alto contrasto.
3. **Anime Anisotropic Hair Shader (`WS15`)**:
   - Doppio lobo tangenziale **Kajiya-Kay** con shift asimmetrici (`-0.16` primario, `+0.10` secondario), esponenti `64` / `32`, confinato cromaticamente alle ciocche non acromatiche e al cono positivo `ndh > 0.52`, normalizzato nella stessa scala radiometrica `1/π` della componente diffusa così da produrre riflessi castano-dorati setosi senza mai bruciare in bianco o contaminare la giacca nera.
4. **Stylized Leather, Matte Fabric & Stylized Metal (`WS16`)**:
   - **Pelle nera della giacca (`roughness ≈ 0.57`)**: lobo satinato controllato (`smoothstep(0.84, 0.94, ndh) * 0.085`) che rende leggibili pieghe e baveri senza effetto bagnato/plastico.
   - **Cotone e Denim (`roughness > 0.78`)**: zero specularità dielettrica centrale, solo leggerissimo sheen radente (`(1 - ndv)^4.5 * 0.03`).
   - **Metallo stilizzato (`metallic > 0.5`)**: doppia banda cel ad alto contrasto su cerniere, borchie, fibbia e pendente.

---

## 3. Outline Selettivo Temporal-Stable, Luci Locali Cel e Leggibilità Notturna (`WS17`–`WS19`)

- **Eliminazione della doppia applicazione `ink_edge`**: in precedenza il bordo d'inchiostro veniva moltiplicato due volte usando la normale perturbata `n`, generando frange nere seghettate sulle punte sottili dei capelli e sulle narici. Ora l'outline è valutato **una sola volta** in composizione finale sulla normale geometrica `ndv_geom` (`edge_lo = clamp(0.065 + dist * 0.0028, 0.065, 0.165)`), garantendo stabilità temporale sotto TAA, adattamento alla distanza ed eliminazione totale degli artefatti interni su volto e capelli.
- **Luci locali Neon/Concerto cel-quantizzate (`WS18`, `WS19`)**: nel loop a 32 luci dinamiche (Point/Spot/Rect/Tube), le superfici `StylizedAnime` applicano ora quantizzazione cel morbida e gating speculare, integrandosi nativamente con DDGI, Shadow Atlas PCSS, Contact Shadows, Bloom, Volumetric Fog e AgX/Color Grading.
- **Nocturnal Character Fill Floor (`WS18`)**: recupero controllato sulle sole zone a bassissima luminanza (`scene_luma < 0.045`) modulato da `scalar_ao`, mantenendo Salvo e le pieghe della giacca nera perfettamente leggibili di notte senza renderlo artificialmente auto-illuminato.

---

## 4. Validazione Reale negli 11 Preset Artistici su RTX 3060 (`WS20`)

Tutte le 11 catture Vulkan a 1920×1080 sono archiviate in `D:\rde-m51p2-evidence\shots\` e `D:\rde-m51p2-evidence\shots\presets_ws20\`:

| # | Preset Artistico (`DirectionalLightingPreset`) | File Evidenza | Draw Call | GPU Frame Time (RTX 3060) | FPS Equivalenti |
|---|---|---|---|---|---|
| 1 | `Anime Daylight` | `27_anime_daylight.png` | `62` | `13,67 ms` | `73,2 FPS` |
| 2 | `Anime Golden Hour` | `preset_02_anime_golden_hour.png` | `62` | `12,88 ms` | `77,6 FPS` |
| 3 | `Anime Overcast` | `preset_03_anime_overcast.png` | `62` | `14,24 ms` | `70,2 FPS` |
| 4 | `Anime Night` | `28_anime_night.png` | `62` | `13,55 ms` | `73,8 FPS` |
| 5 | `Anime Urban Neon` | `preset_05_anime_urban_neon.png` | `62` | `13,39 ms` | `74,7 FPS` |
| 6 | `Anime Rain` | `preset_06_anime_rain.png` | `62` | `13,11 ms` | `76,3 FPS` |
| 7 | `Anime Concert` | `29_anime_concert.png` | `62` | `13,94 ms` | `71,7 FPS` |
| 8 | `Anime Combat` | `preset_08_anime_combat.png` | `62` | `13,88 ms` | `72,0 FPS` |
| 9 | `Anime Dialogue` | `preset_09_anime_dialogue.png` | `62` | `13,99 ms` | `71,5 FPS` |
| 10 | `Anime Cinematic` | `preset_10_anime_cinematic.png` | `62` | `12,53 ms` | `79,8 FPS` |
| 11 | `Anime Indoor` | `preset_11_anime_indoor.png` | `62` | `12,84 ms` | `77,9 FPS` |
