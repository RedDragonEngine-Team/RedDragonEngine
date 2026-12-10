# Mandato 22.03: DragonAtmosphere

**Stato: `PARTIAL_IMPLEMENTATION`.** Baseline `e6777be`; riferimento della tranche: **commit con questo report**. Questa tranche sostituisce la stima al punto medio nella nebbia d'altezza e aggiunge una prima prova A/B Raster. Non chiude il mandato e non dimostra qualità AAA o equivalenza Raster/RTX.

## Audit del runtime

- **Cielo Raster.** [`SKY_WGSL`](../crates/engine_render/src/shaders.rs) disegna un triangolo a schermo intero. Il fragment shader ricostruisce la direzione di vista e combina gradienti orizzonte/zenit, disco solare e variazioni procedurali giorno, tramonto e notte. Non è un cielo fisico basato su LUT atmosferiche.
- **Nebbia Raster.** [`render_frame.rs`](../crates/engine_render/src/vulkan/render_frame.rs) scrive `settings.fog_density` in `scene.gi_nx.w`. Il ramo in `fs_main` si attiva con `gi_quality >= 1.5`, densità `> 0.0002` e vista `Lit` (`0`) o `VolumetricLighting` (`17`). La baseline stimava l'estinzione alla quota del punto medio tra camera e frammento, anche quando limitava la distanza a 140 m. Erano già presenti Beer-Lambert, contributo cielo e contributo solare con Henyey-Greenstein a due lobi e visibilità d'ombra.
- **RTX production.** Quando il percorso production riesce e l'estensione coincide, `render_frame.rs` copia il suo BGRA sulla swapchain prima dell'overlay UI. Nella baseline il resolve sostituiva anche la nebbia Raster senza un equivalente. Ora il resolve può applicare la nebbia ai soli hit primari in modalità Lit.
- **Meteo e regia.** [`environment.rs`](../crates/engine_world/src/environment.rs) e [`time_climate.rs`](../crates/engine_world/src/time_climate.rs) forniscono stato e campionamento locale. Il [director atmosferico dell'editor](../crates/engine_render/src/nextgen_pipeline.rs) guida sole e cielo, ma la [successiva applicazione delle impostazioni globali](../crates/engine_editor/src/app/panels/engine_settings_window.rs) può sovrascrivere densità e qualità. Non è dimostrato un flusso unificato tra clima del mondo, editor, Raster e RTX.

## Intervento

[`evaluate_volumetric_segment`](../crates/engine_render/src/volumetric.rs) e l'helper WGSL condivisibile [`fog_height_optical_length`](../crates/engine_render/src/atmosphere_fog.wgsl), oggi incluso dallo shader Raster, integrano `exp(-k * max(y, 0))` sul segmento camera-hit limitato in distanza. Se interviene il cap, la quota finale è quella raggiunta sul raggio alla distanza effettiva, non quella del frammento originale. Sotto `y = 0` la densità relativa vale `1`; sopra il piano decade esponenzialmente. Un attraversamento somma i due tratti pesati per le rispettive lunghezze. Il limite orizzontale è stabile: Rust usa `exp_m1` con il caso nullo esplicito, WGSL usa una serie per piccoli argomenti.

In Raster restano invariati il cap di **140 m**, il falloff `0.045`, il floor di trasmittanza **`0.35`**, le soglie e i flag di profilo, l'in-scatter cielo/sole e il tone mapping di `Lit` e della vista debug. Il percorso Rust conserva il proprio cap configurabile senza floor. Il resolve RTX riusa integrale, cap, falloff e floor dopo la rimodulazione dell'albedo e prima di esposizione/bloom, senza nuove risorse né raggi. Non usa la visibilità d'ombra Raster. I miss non ricevono fog diretto; con bloom attivo la luce delle superfici vicine può comunque raggiungerli. **Height fog in RTX** nelle impostazioni si salva nel progetto ed è disattivata per i progetti esistenti che non dichiarano il campo. Le copie GPU e il readback delle catture hanno dipendenze Vulkan esplicite.

## Evidenze e limiti

Lo [showcase](../examples/dragon_graphics_ultimate/src/main.rs) con `--mandato22-03-fog` è passato su **RTX 3060, Raster, High, 1440×860, esposizione 1.0, densità off `0` e on `0.022`**. La camera è fissa; la sonda è il riquadro centrale `5×5` sulla torre rossa a **53 m**, non sul cielo. I valori seguenti sono medie RGB su scala 0–255 ricavate dalle catture.

| Vista | Fog off | Fog on |
|---|---|---|
| `Lit` | `(173.72, 45.6, 40.0)` | `(138.36, 96.0, 120.28)` |
| `VolumetricLighting` | `(0.0, 0.0, 0.0)` | `(116.52, 134.0, 160.0)` |

La ripetizione debug on è identica pixel per pixel **nel riquadro misurato**, non necessariamente nell'intero frame. È uno smoke test A/B iniziale: mostra che il ramo nebbia cambia la geometria in `Lit` e produce in-scatter nella vista debug. Non è un confronto tra commit, non discrimina da solo la vecchia approssimazione al punto medio e non verifica numericamente l'integrale WGSL.

Evidenze originali: [metriche](benchmarks/mandato22_03/fog_metrics.json), [Lit OFF](benchmarks/mandato22_03/fog_lit_off.png), [Lit ON](benchmarks/mandato22_03/fog_lit_on.png), [Debug OFF](benchmarks/mandato22_03/fog_debug_off.png), [Debug ON](benchmarks/mandato22_03/fog_debug_on.png), [Debug ON ripetuto](benchmarks/mandato22_03/fog_debug_on_repeat.png).

- **Test CPU:** in `volumetric.rs` sono presenti casi di confronto con quadratura, raggio orizzontale, attraversamento del suolo e clipping della distanza.
- **Workspace Release:** build completa passata e build finale dello showcase passata. `cargo test --workspace --release --locked --quiet` e `cargo check --workspace --release --locked --no-default-features` passati anche con il test harness finale.
- **Compute Vulkan:** `cargo test -p engine_render --release --locked --lib -- --ignored --nocapture` ha superato sia `height_fog_on_vulkan` sia `shared_d_ggx_on_vulkan` su RTX 3060. Lunghezze ottiche GPU/CPU in metri: pendenza `52.578545 / 52.578545`, passaggio dal sottosuolo `28.344570 / 28.344570`, quasi orizzontale `43.685787 / 43.685783`, sotto il piano `20 / 20`. Il primo caso diverge dalla vecchia stima di oltre `3 m`; questa prova testa direttamente il WGSL, non i tempi GPU.
- **Copertura:** `VK_LAYER_KHRONOS_validation` non disponibile. AMD, Intel e gameplay non verificati. Lo smoke test non misura costi GPU né stabilità temporale in movimento.

### RTX production

`dragon_graphics_ultimate --mandato22-03-rtx-fog` ha superato la fixture sulla stessa geometria, camera ed extent di **1440×860**, con un campione, senza bloom, denoising temporale, GI o riflessi. Nella sonda geometrica 5×5, OFF con densità `0.022` e ON con densità zero sono pixel-identici; ON a `0.022` cambia il canale medio più distante di **83.52** su scala 0–255. La sonda cielo è pixel-identica nei tre casi. Il test chiama direttamente il renderer production (raggi primari), non dimostra una vera pipeline ibrida, né parità del colore tra Raster e RTX o che un frame con bloom attivo conservi ogni pixel cielo.

[Metriche RTX](benchmarks/mandato22_03/rtx/rtx_fog_metrics.json) · [OFF](benchmarks/mandato22_03/rtx/rtx_fog_off.png) · [ZERO](benchmarks/mandato22_03/rtx/rtx_fog_zero.png) · [ON](benchmarks/mandato22_03/rtx/rtx_fog_on.png).

### Anteprima editor

**Preview biome fog** applica la densità del bioma solo durante il frame del viewport editor. Non viene salvata, si sospende durante PIE e si azzera al cambio progetto. Il preset del bioma non sostituisce la densità salvata mentre l'anteprima è attiva; gli altri effetti preesistenti del preset non cambiano. Il test dell'editor verifica densità, impostazioni serializzate, gate RTX e sospensione/ripresa PIE. Non è stata ancora eseguita una prova interattiva del pannello con salvataggio e riapertura.

## Matrice delle sezioni 1-9

| Sez. | Area | Stato ed evidenza |
|---|---|---|
| 1 | Obiettivo e perimetro | `PARTIAL_IMPLEMENTATION`: correzione mirata alla nebbia d'altezza, non un sistema atmosferico completo. |
| 2 | Atmosfera fisica | Mancano LUT fisiche di trasmittanza, scattering multiplo e sky-view, e una prospettiva aerea coerente tra cielo e geometria. |
| 3 | Cielo | Cielo procedurale esistente; da verificare coerenza tra cielo visibile, IBL, GI e riflessi. |
| 4 | Nuvole avanzate | Nuvole volumetriche, illuminazione e ombre delle nubi non implementate in questa tranche né dimostrate nel runtime esaminato. |
| 5 | Ciclo giorno/notte | Il director aggiorna sole e cielo, ma non è dimostrata la coerenza di transizioni, preset e stato astronomico in entrambi i backend. |
| 6 | Meteo dinamico | Preset, fronti e campionamento esistenti; non dimostrata la propagazione coerente di tempo, precipitazioni, vento e visibilità verso entrambi i backend. |
| 7 | Nebbia e volumetria | Integrale d'altezza CPU/WGSL, smoke Raster e resolve RTX opt-in. Restano volumi locali, ombre volumetriche e accumulo temporale. |
| 8 | Atmosphere Editor | Esistono profili, vista debug e director. Restano da provare authoring, persistenza, transizioni e collegamento allo stato atmosferico. |
| 9 | Validazione | A/B Raster isolato e compute numerico superati. Aperti confronto controllato Raster/RTX, altri A/B, tempi GPU, AMD/Intel e gameplay nei due progetti. |

## Ripresa operativa

1. Distinguere anche gli altri parametri live dallo stato clima e dalle impostazioni del progetto. Convalidare dal pannello il flusso anteprima, PIE, salvataggio e riapertura senza perdita dei valori.
2. Estendere le fixture con pendenze e distanze attorno al cap, passaggio dal resolve live con UI, bloom e temporale, e validazione in gioco. Tenere RTX opt-in finché non è verificato il preset legacy.
3. Stabilire la baseline fisica del cielo e confrontarne la risposta separatamente da GI e riflessi prima di introdurre LUT o nuvole volumetriche.
