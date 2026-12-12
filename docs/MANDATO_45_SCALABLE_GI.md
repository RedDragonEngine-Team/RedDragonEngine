# MANDATO 45 — DragonGI Next Generation (256 Probes / 64 Occluders, WS04)

- Expanded World-Space Dynamic GI capacity beyond the 32-probe / 16-occluder UBO limit by streaming overflow probes (`32..256`) and up to **64 AABB occluders** into `ClusteredLightingPass` (`probes_ssbo` & `occs_ssbo`) evaluated once per visible screen pixel on the live GBuffer.
- Preserves 3-bounce convergent Neumann inter-probe radiosity (strict physical energy conservation, `albedo <= 0.82`, zero white-point hack) and sub-7 ms performance on `18_multistory_scalable_gi` and `10_cornell_offscreen_gi`.
