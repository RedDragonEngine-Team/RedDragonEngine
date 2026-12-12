# MANDATO 46 — WS15: Color Science, HDR Pipeline & Tone Mapping

## 1. Correttezza Lineare HDR
- Pipeline scene-linear FP16/FP32 end-to-end verificata con chart emissiva (valori lineari `0.18, 1, 4, 16, 64, 256` preservati fino al resolve finale).
- Tone mapping ACES / AgX / Khronos PBR Neutral applicato esattamente una volta in uscita; zero doppio gamma o clamping prematuro.
- Supporto codifica HDR10 PQ e adaptive exposure con istogramma stabile (`DragonTemporal` exposure tracking).
