# Mandato 36-B — Verifica numerica del kernel di skinning

**Stato `EXPERIMENTAL` per WS39/43.** Il kernel compute LBS è stato eseguito su Vulkan RTX 5060 Ti con readback numerico; non è ancora collegato ai draw di editor/runtime.

Il test `compute_skinning_matches_cpu_positions_and_normals_on_vulkan` confronta il WGSL con `engine_animation::apply_cpu_skinning_vertices` usando 65 vertici (due workgroup), quattro influenze, palette da 64 matrici, scala non uniforme, rotazione e traslazione. Verifica joint 63, influenza non valida ignorata come nel riferimento CPU, normale nulla, UV/colore invariati e ripetizione della stessa posa. La preparazione esclude palette oltre 64 matrici anziché troncarle. La tolleranza di `2e-6` per componente copre l'arrotondamento FP32 delle somme di quattro matrici e della normalizzazione su questo campione, a scala unitaria; non è una tolleranza di accettazione per qualsiasi scala o rig.

**Errore massimo per componente misurato:** posizione `0 m`, normali `1,192e-7`. I 26 test renderer opt-in, inclusi i probe RTX già esistenti e il dispatch di skinning, sono passati.

```powershell
cargo test --locked -p engine_render --lib -- --ignored --test-threads=1 --nocapture
```

Evidenze locali: `render-gpu-parity.log` e `compute-skinning-final.log` sotto `%LOCALAPPDATA%\Temp\opencode\mandato36b`. Non era disponibile la Khronos validation layer.

## Integrazione da completare

L'UBO Vulkan esistente ha una palette per **slot frame**, condivisa fra i draw, e lo shader vertex Raster non la legge. Il kernel usa vertici storage da 64 byte e joint `u32`; il flusso scena usa vertici da 48 byte e joint `u16`. Il codice runtime ed editor e la demo live M36 continuano a usare LBS sulla CPU e upload. L'unico chiamante applicativo dell'UBO passa `enabled = false`. I 68/66 ossi storici di Remy/Zombie includono helper: calcolare l'intera gerarchia, poi compattare gli indici effettivamente pesati per mesh o usare fallback CPU.

Il prossimo passo è una prova Raster opt-in con una mesh opaca: buffer di output per slot, dipendenza compute→vertex read prima di ombre/colore, storage ABI esplicito e posa precedente **renderizzata**, rispettando gli errori di acquire e il riuso degli slot. Acquisire motion con camera ed entità ferme per una posa che cambia e una posa tenuta. I contatori del resolve M36 misurano i draw, non l'errore numerico della velocità.

Il pass di test non copre skinning vertex, morph, tangenti, otto influenze, BLAS dinamica o parità temporale nel frame renderer.
