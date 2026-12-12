# MANDATO 48 — Soak Testing Report (WS55)

**Stato:** Parziale (34 minuti eseguiti con Vulkan Validation Layers attive prima del riavvio del server; certificazione completa da 120 minuti ancora da completare in una sessione dedicata ininterrotta).

## Evidenza raccolta (D:\rde-m48-evidence\pi_soak)
- **Durata effettiva registrata**: ~34 minuti (18:59:28 – 19:33:15, soak.jsonl 6,72 MB, memory.csv 2.196 byte).
- **Vulkan Validation Layers (RDE_VK_VALIDATION=1)**: errors.log = **0 byte** (zero errori Vulkan, zero crash, zero device lost).
- **Script pronto per esecuzione completa 120 minuti**: 	ools/m48/soak.ps1 (RDE_SOAK_SECONDS=7200) + 	ools/m48/check_soak.py.

In conformità al gate WS55, il soak intermedio da 34 minuti **non** viene dichiarato come certificazione finale da 120 minuti.
