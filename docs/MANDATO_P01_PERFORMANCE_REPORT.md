# MANDATO P01 — Quantitative Performance Report (WS40–WS41)

Hardware: Intel Core i7-8700K (6C/12T) · 31.96 GB RAM · NVIDIA RTX 3060 12 GB · Windows
Build Profile: `--release` (`CARGO_TARGET_DIR=D:\rde-p01-target`)
Mode: Headless CPU micro/system benchmarks (3 repeats per scenario, 0 errors)
Raw Data: [benchmarks.csv](file:///C:/Users/Marco/RedDragonEngine-Gameplay/docs/benchmarks/p01/benchmarks.csv) · [benchmarks.json](file:///C:/Users/Marco/RedDragonEngine-Gameplay/docs/benchmarks/p01/benchmarks.json)

Reproducible Command:
```powershell
$env:CARGO_TARGET_DIR = "D:\rde-p01-target"
cargo run --release -p engine_editor --example dragon_creation_studio -- --bench --repeats 3 --out docs/benchmarks/p01
```

## Measured Results Summary

| Suite | Scenario | Scale | p50 (µs) | p95 (µs) | p99 (µs) | Resource Count | Errors |
|---|---|---:|---:|---:|---:|---:|---:|
| UI | `cold_layout` | 100 | 11.00 | 21.20 | 21.20 | 100 | 0 |
| UI | `cached_incremental_layout` | 100 | 9.40 | 9.90 | 9.90 | 100 | 0 |
| UI | `cold_layout` | 1,000 | 120.00 | 198.20 | 198.20 | 1,000 | 0 |
| UI | `cached_incremental_layout` | 1,000 | 115.00 | 123.50 | 123.50 | 1,000 | 0 |
| UI | `cold_layout` | 10,000 | 1,564.00 | 2,142.40 | 2,142.40 | 10,000 | 0 |
| UI | `cached_incremental_layout` | 10,000 | 1,288.40 | 1,289.80 | 1,289.80 | 10,000 | 0 |
| UI | `virtualized_list_10k_scroll` | 10,000 | 1.70 | 2.10 | 2.10 | 145 visible | 0 |
| Blueprint | `spatial_viewport_cull` | 100 | 1.10 | 17.90 | 17.90 | 8 visible | 0 |
| Blueprint | `spatial_viewport_cull` | 1,000 | 5.10 | 75.00 | 75.00 | 80 visible | 0 |
| Blueprint | `spatial_viewport_cull` | 10,000 | 7.70 | 612.60 | 612.60 | 96 visible | 0 |
| Blueprint | `12_examples_live_dispatch` | 12 | 77.30 | 139.00 | 139.00 | 36 nodes | 0 |
| Audio | `voice_virtualization_tick` | 32 | 1.20 | 6.50 | 6.50 | 32 active | 0 |
| Audio | `voice_virtualization_tick` | 64 | 2.20 | 3.10 | 3.10 | 64 active | 0 |
| Audio | `voice_virtualization_tick` | 128 | 5.50 | 7.50 | 7.50 | 64 active / 64 virt | 0 |
| Audio | `voice_virtualization_tick` | 256 | 12.20 | 33.90 | 33.90 | 64 active / 192 virt | 0 |
| Audio | `voice_virtualization_tick` | 512 | 48.60 | 60.90 | 60.90 | 64 active / 448 virt | 0 |
| Audio | `26_procedural_presets_dsp_0.1s` | 26 | 3,815.80 | 4,520.80 | 4,520.80 | 114,660 frames | 0 |
| Gameplay | `inventory_2000_atomic_transfers` | 2,000 | 2,448.40 | 2,904.30 | 2,904.30 | 2,000 stacks | 0 |
| Gameplay | `cooldowns_1000_tick_and_pool` | 1,000 | 276.90 | 303.70 | 303.70 | 1,000 active | 0 |
| AI | `logical_npc_lod_tick` | 50 | 5.80 | 10.00 | 10.00 | 50 eval | 0 |
| AI | `logical_npc_lod_tick` | 100 | 8.20 | 9.00 | 9.00 | 75 eval | 0 |
| AI | `logical_npc_lod_tick` | 250 | 14.10 | 14.50 | 14.50 | 75 eval | 0 |
| AI | `logical_npc_lod_tick` | 500 | 9.20 | 20.60 | 20.60 | 75 eval | 0 |
| AI | `logical_npc_lod_tick` | 1,000 | 10.80 | 13.80 | 13.80 | 75 eval | 0 |
| Narrative | `quest_1000_events_dedup` | 1,000 | 215.20 | 215.50 | 215.50 | 1,000 unique | 0 |
| Save | `atomic_save_and_verified_load` | 10 | 1,714.70 | 5,702.10 | 5,702.10 | 10 entities | 0 |
| Save | `atomic_save_and_verified_load` | 500 | 7,473.60 | 7,759.50 | 7,759.50 | 500 entities | 0 |
| Save | `atomic_save_and_verified_load` | 2,000 | 7,476.20 | 7,766.30 | 7,766.30 | 2,000 entities | 0 |
| Cinematics | `10_templates_full_eval` | 10 | 21.80 | 26.90 | 26.90 | 40 cues | 0 |

## Key Engineering Observations
- **Spatial Culling (10,000-node graph)**: `7.70 µs` p50, culling >99% of off-screen nodes.
- **UI Virtualization (10,000 rows)**: `1.70 µs` p50 across 100 scroll positions + 10k grid slice.
- **Audio Voice Virtualization (512 logical sources)**: `48.60 µs` p50 while strictly holding the 64 active RT voice budget.
- **AI Crowd LOD (1,000 logical NPCs)**: `10.80 µs` p50 per 60Hz tick by evaluating only the 75 near/combat NPCs at full rate while throttling distant tiers.
- **Atomic Disk Save + Verified Reload (2,000 entities)**: `7.48 ms` p50 end-to-end including `.tmp` write, `.bak` rotation, rename, and integrity verification.
- Note: These are CPU/headless system timings and do not claim GPU/Vulkan rendering frame rates (owned by Michele's branch).
