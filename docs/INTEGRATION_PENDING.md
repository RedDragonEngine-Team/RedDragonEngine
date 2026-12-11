# MANDATO 39 — Integration Pending & Marco Collaboration Boundaries

Branch: `feature/mandato-39-visual-fidelity`
Base: `74d32f0`

## Strictly Untouched Systems (Marco's Gameplay & Creation Suite Perimeter)
- `crates/engine_ui/**` — Untouched
- `crates/engine_audio/**` — Untouched
- `crates/engine_scripting/**` — Untouched
- `crates/engine_gameplay/**` — Untouched
- `crates/engine_ai/**` — Untouched
- `projects/MetallariVsTruzzi/**` — Untouched
- Original source assets in `D:\materiale-per-engine` and `assets/` — Read-only, untouched

## Pending Future Integrations to Coordinate
1. **DragonCinematics Camera Optics Handoff**: `DragonCameraState` (in `engine_gameplay`, Marco's domain) can optionally bind its FOV/exposure/DoF fields to `M39PhysicalCameraLens` (in `engine_render`) via an additive trait/adapter without modifying `engine_gameplay`.
2. **DragonSettings Graphics Profile Binding**: `DragonSettingsManager::graphics_preset_adapter` (in `engine_gameplay`) maps cleanly to `M39QualityProfileTier` (8 profiles: Low, Medium, High, Ultra, RTX Hybrid, RTX Ultra, Cinematic, PathTracingReference) via string/enum lookup.
3. **Optional Vendor Upscaler SDKs (DLSS / FSR / XeSS)**: `UpscalerCapabilityMatrix` in `engine_render::visual_fidelity_m39` explicitly reports SDK availability (`false` today) and routes safely to `DragonTsr` / `Native` until vendor SDK DLLs/headers are formally licensed and linked.
4. **RTX 5060 Ti 16 GB Verification**: All M39 GPU tests, screenshots, and benchmarks in this run were executed on **NVIDIA RTX 3060 12 GB**; re-running `dragon_visual_fidelity_showcase --bench` on Michele's Ryzen 9 9900X + RTX 5060 Ti 16 GB will populate the 5060 Ti target column without code changes.
