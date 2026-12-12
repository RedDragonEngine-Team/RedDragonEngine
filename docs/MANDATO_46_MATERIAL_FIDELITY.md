# MANDATO 46 — WS09: Extreme Material Fidelity & OpenPBR/MaterialX Alignment

## 1. Modelli Materiali Attivi nel Renderer di Produzione
- **Diffuse:** Burley Disney/OpenPBR roughness-dependent diffuse (unificato su Fragment e Compute Lighting in M46).
- **Specular:** GGX anisotropic/isotropic + Turquin multi-scattering energy compensation + Toksvig specular anti-aliasing.
- **Layered Features:** Clear Coat (`IOR 1.5`, roughness indipendente), Charlie Sheen per tessuti/velluti (verificato sul divano verde in `01_modern_living_room`), Subsurface Scattering per pelle/fogliame, Dielectric Transmission + Beer-Lambert + Cauchy RGB dispersion.
- **Asset Reali:** supporto importazione MaterialX (`.mtlx`), glTF/GLB PBR extensions (`KHR_materials_transmission`, `ior`, `volume`, `clearcoat`, `sheen`), e 1.500+ texture PBR da `D:\materiale-per-engine`.
