# Confronto indipendente

Blender 4.3 con Cycles, 1920 × 1080, 128 campioni, massimo sei rimbalzi, denoising e campionamento adattivo disabilitati. Script tools/mandato42/cycles_reference.py. Lanciare con bpy in un processo dedicato e una copia dello script nella cartella delle prove. Lo script inizializza una scena vuota. Output cycles_emission.exr e cycles_furnace.exr. Il path tracer interno ha prodotto immagini 320 × 180, 128 campioni, sei rimbalzi, seed 42 e 314. Le risoluzioni diverse consentono un confronto sui centri delle patch.

Le mediane RGB di finestre 7 × 7 sono in furnace.json. Le colonne sono centrate a frazioni 0,5 + (i − 2,5) × 0,15455 della larghezza. Le tre righe sono a 0,225, 0,5 e 0,775 dell'altezza. Nella chart emissiva vale la sola riga centrale.

| Prova | Valori |
|---|---|
| Emissione Cycles e PT interno | 0,18 · 1 · 4 · 16 · 64 · 256 |
| Emissione raster FP16 | 0,1799 · 1 · 4 · 16 · 64 · 256 |
| Forno bianco raster, tre righe di metallicità | Tutte le 18 mediane pari a 1 |
| Metallo più ruvido, Cycles | 0,9991 |
| Metallo più ruvido, PT seed 42 e 314 | 0,9407 e 0,9327 |

Il residuo del PT è circa il 6–7% sul campione estremo. L'accordo raster nel forno bianco controlla la conservazione in un campo uniforme. Servono ancora prove su illuminazione direzionale, materiali colorati, angolo radente e scene reali con camera e illuminazione abbinate. Mancano stima di convergenza con campioni crescenti e confronto per pixel con un riferimento indipendente convergente.
