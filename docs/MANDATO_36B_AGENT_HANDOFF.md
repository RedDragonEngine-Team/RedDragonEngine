# Mandato 36-B — Agent handoff

**Stato:** baseline workstation acquisita, Milestone 0 parziale e correttezza dei personaggi avviata. Base locale e remota al momento dell'audit: `2e6e03d76516b5935debcb001058e67f72b4bd40`. Branch `mandato-36b`. Commit: `305548a` (DragonVault), `87a3e47` (validazione glTF), `7f84142` (DDC); kernel compute e rapporti nei commit immediatamente successivi. Per il commit corrente usare `git rev-parse HEAD`.

## Cambiamenti, prove e decisioni

- `crates/engine_assets/src/dragonvault.rs`: discovery CWD → eseguibile → checkout; assenza del contenuto ancora gestita come catalogo opzionale. Test deterministici separati da test su contenuti distribuiti e da benchmark. Failure riprodotti fuori repo a `2e6e03d`, 13 test DragonVault fuori repo dopo il fix, 70 test crate inclusi integration test.
- `tools/mandato36b/asset_inventory.py`: manifest SHA-256 e metadati GLB per root in sola lettura con alias. Il manifest è complementare allo scanner CLI, non alla risoluzione asset del runtime. Entrambi sono stati eseguiti sulle quattro root: 15 GLB, nessuna clip e nessun morph dichiarati. Rig locali: Striker e Kimera.
- [Audit, baseline e comandi](MANDATO_36B_INITIAL_AUDIT.md), [matrice M36](MANDATO_36B_M36_CONTINUITY_REPORT.md), [tracker](MANDATO_36B_EXECUTION_TRACKER.md), [directory evidenze](benchmarks/mandato36b/README.md). I report raw e le immagini restano locali; non includere asset proprietari nei commit.
- Smoke GPU: 24 frame TAA su scena sintetica e 24 frame TAA per Remy/Fast Run con deformazione CPU. Matrix Raster/RTX su sostituti dichiarati (quattro GLB locali), path tracer CPU da 64 a 1024 SPP.
- `crates/engine_assets/src/{lib,interchange,import_manager}.rs`, `crates/engine_cli/src/main.rs`: [test e audit personaggi](MANDATO_36B_CHARACTER_VALIDATION.md). I metadata glTF richiedono binding esplicito quando mantengono i pesi; i soli bundle legacy monorig possono inferirlo. Il CLI permette di confrontare le matrici originali; sui due GLB riggati locali la diagnosi riguarda la posa di riposo.
- `crates/engine_core/src/storage.rs`: root `RDE_DDC_DIR` e pubblicazione atomica condivise da asset e renderer. Mantenuti formato, chiavi hash, fallback `Saved/DDC` e percorsi passati dal progetto. L'atomicità di pubblicazione evita file parziali in caso di errore di scrittura; durabilità in caso di perdita di alimentazione non verificata.
- `crates/engine_render/src/{gpu_skinning,shader_vulkan_tests}.rs`: [readback del kernel compute](MANDATO_36B_GPU_SKINNING_REPORT.md) e confronto con LBS CPU. Il viewport e le demo applicative continuano a usare i vertici deformati dalla CPU.
- Test: `cargo test --locked --workspace` **740 passati, 0 falliti, 26 ignorati**; `cargo test --locked -p engine_render --lib -- --ignored --test-threads=1` **26 passati** eseguiti a parte su RTX 5060 Ti. Log locali: `workspace-final.log`, `render-gpu-parity.log`, `compute-skinning-final.log`. `cargo fmt --all -- --check` e `git diff --check` passano.

## Ripresa

1. Collegare il kernel testato a una mesh opaca Raster opt-in, con uno stream per la posa renderizzata precedente. Verificare motion vector di deformazione e riutilizzo degli slot. Nel workflow editor verificare il routing delle mesh e clip con un bundle multirig ripetibile: le fixture Remy/Zombie del repo sono distinte dal corpus locale.
2. Recuperare compatibilità di materiale e UV: spec/gloss required su `scifi_girl_v.01.glb`, `TEXCOORD_2` per la mappa normale su `brutalist_building.glb`. Prima del supporto dichiarato, confrontare con un viewer di riferimento e registrare un risultato ripetibile.
3. Misurare streaming/eviction e startup editor. Rendere disponibile una Khronos validation layer utilizzabile per core/sync validation; poi estendere parità e soak ai workload reali.

Non alterare gli asset originali e non usare i file non tracciati preesistenti come fixture. Nessun push.
