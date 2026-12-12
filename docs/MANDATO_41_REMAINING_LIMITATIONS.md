# MANDATO 41 — Remaining Limitations (Honest Technical Disclosure)

1. **SDK Esterni di Ricostruzione / Denoising (WS14)**:
   - **NVIDIA DLSS Super Resolution / Ray Reconstruction**: `BLOCKED` — driver `nvngx.dll` presente su RTX 3060, ma mancano gli SDK C/C++ NGX/Streamline e la registrazione AppID NVIDIA. Fallback nativo produzione attivo: **DragonTemporal 2.0 + CAS**.
   - **NVIDIA DLSS Frame Generation**: `HARDWARE_UNSUPPORTED` su RTX 3060 Ampere (richiede RTX 40+ Optical Flow Accelerator).
   - **NVIDIA NRD / RTXDI / RTXGI / AMD FSR 3 / Intel XeSS**: `MISSING` (SDK C/C++ non presenti su host).
2. **Strumenti Esterni di Profilazione & Validazione**:
   - **RenderDoc / NVIDIA Nsight Graphics**: non installati sulla workstation; catture frame PNG e hardware `vk::QueryType::TIMESTAMP` acquisiti direttamente dal renderer Vulkan.
   - **VK_LAYER_KHRONOS_validation**: non presente nei layer di sistema rilevati da `vulkaninfo`.
3. **Soak Test 30 Minuti**:
   - Eseguito soak continuo accelerato da `300` frame + `360` frame sequenze temporali (`870+` frame Vulkan live totali, `0` errori); la sessione da 30 minuti reali è dichiarata `NOT_TESTED`.
4. **Asset Veicoli / Blender Cycles Reference**:
   - In `D:\materiale-per-engine` sono presenti 20 GLB reali (appartamento `modernlivingroom.glb`, casa `Cozy Stone Village House.glb`, personaggio `fsb_operator.glb`, armi `sword_08.glb`/`mac10.glb`, prop industriali PBR), ma nessun GLB di automobile completa; nessuna sfera/cubo è stata spacciata per un veicolo.
5. **RTX 5060 Ti**: non disponibile su questa workstation; nessun benchmark inventato per quella GPU.
