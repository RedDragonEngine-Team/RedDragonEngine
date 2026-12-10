# Resolve Raster su Intel Iris Xe

Lo showcase Palermo ha prodotto 18 catture per risoluzione, a 640×360 e 1280×720. La sequenza alterna posa fissa, movimento di camera e istanza, taglio di camera e nuova posa fissa. Il test verifica il riuso della storia e il reset al taglio. Il corridoio survival horror esercita separatamente due mesh skinned, particelle e HUD. La validation layer Khronos con sincronizzazione attiva ha completato entrambe le sessioni con zero errori registrati.

Il pass dei vettori di movimento ha emesso 9 draw sull'istanza e 190 sulle mesh skinned in ciascuna esecuzione. Le prime 16 righe dell'HUD coincidono pixel per pixel nelle tre modalità. Il test usa una build debug e non misura gli FPS. [Cattura 360p](temporal.json) · [Cattura 720p](temporal-720p.json) · [Animazione](motion/motion.json)

L'errore assoluto medio RGB rispetto al riferimento Native a risoluzione doppia, ridotto con media 2×2, al frame 7 è 1,76 per Native, 3,21 per FXAA e 3,77 per TAA su scala 0–255. Anche nei tre fotogrammi successivi misurati Native conserva l'errore inferiore. Le immagini mostrano un ammorbidimento delle facciate, delle ringhiere e delle linee sottili. Native rimane il valore predefinito. Il resolve temporale usa il movimento delle superfici opache e rigetta per colore e profondità la storia incompatibile di trasparenze e particelle. [Confronto numerico](temporal-quality.json) · [Native](native-07.png) · [FXAA](fxaa-07.png) · [TAA](taa-07.png) · [Mesh animata](motion/frame-036.png)

## Riproduzione

Dalla radice del repository, con la validation layer installata si possono ripetere le acquisizioni.

```powershell
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
cargo run -p dragon_graphics_ultimate -- --mandato23 target/mandato25/temporal-640 640 360 0 temporal
cargo run -p dragon_graphics_ultimate -- --mandato23 target/mandato25/temporal-1280 1280 720 0 temporal
powershell -NoProfile -ExecutionPolicy Bypass -File tools/mandato25-temporal-quality.ps1 target/mandato25/temporal-640 target/mandato25/temporal-1280 target/mandato25/temporal-quality.json
```
