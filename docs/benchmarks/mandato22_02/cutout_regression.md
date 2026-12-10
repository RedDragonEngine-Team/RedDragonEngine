# Cutout and glTF color regression

Existing showcase fixture, NVIDIA GeForce RTX 3060, Vulkan, no Sponza. The graphics showcase was launched in a temporary working directory to avoid rewriting the checked-in Mandato 21 artifacts. Reproduce with the Release binary and `--mandato21-alpha-cutout` from a separate working directory.

| Measurement | Result |
|---|---:|
| Raster RGB separation (opaque / hole), 1440 × 860 | 210.52 (minimum 24) |
| Raster instanced RGB separation, 1440 × 860 | 210.81 (minimum 24) |
| RTX production RGB separation, 1280 × 720 | 188.05 (minimum 24) |
| Raster masked shadow hole luma gain (8-bit scale) | 126.30 |
| RTX rejected alpha candidates | 153051 |
| RTX sampler overflow | 0 |
| glTF Base Color RGB | (155, 18, 12), reference (154.548, 18.046, 11.589), tolerance 2/channel |

This is a regression fixture with backend-specific extents, not a comparable Raster/RTX visual benchmark. It does not verify transparency blending, the corrected GGX highlight or non-uniform-scale normals.
