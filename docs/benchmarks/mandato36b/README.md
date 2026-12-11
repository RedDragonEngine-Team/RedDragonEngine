# Evidenze locali Mandato 36-B

- `Baseline/m36b-5060ti-2e6e03d/anti_aliasing_capture_report.json`: Native/FXAA/TAA, crop e sequenza dinamica.
- `Baseline/m36b-5060ti-2e6e03d-remy/skin_aa_report.json`: 24 acquisizioni con Remy e Fast Run.
- `Baseline/m36b-5060ti-2e6e03d-fallback/benchmark_matrix.{json,csv}`: scene M35 di fallback. Comando: `target/release/dragon_graphics_ultimate.exe --mandato35 postopt --tag m36b-5060ti-2e6e03d-fallback --user-assets-dir <root-locale>`.

Le catture e i risultati grezzi sono locali, esclusi da Git. Le directory dei tre run sono state spostate qui dalla cartella originale del rispettivo harness: per i path registrati nei JSON usare la directory del run con lo stesso nome e il percorso relativo al run.

Manifest SHA-256, report `scan-*`, log di compilazione e test, benchmark CPU e hash del binario baseline sono in `%LOCALAPPDATA%\Temp\opencode\mandato36b`. Vedere l'[audit iniziale](../../MANDATO_36B_INITIAL_AUDIT.md) per comandi, misure sintetiche e limiti.

Nella stessa directory temporanea, il run su quattro GLB locali è in `docs/benchmarks/mandato35/m36b-5060ti-2e6e03d-local`; il path tracer è in `docs/benchmarks/mandato35/PathTracer`. `local-scene-fixtures.json` registra gli alias richiesti dal runner legacy. Il binario di riferimento è `baseline-2e6e03d.exe`.

Il [riepilogo CSV](baseline-render-1080p.csv) contiene le sei misure 1080p delle scene sostitutive. `source_triangles` conta i modelli importati unici; il runner aggiunge calibratori e geometria di scena, quindi il numero di triangoli sottomessi nel log grezzo è diverso.
