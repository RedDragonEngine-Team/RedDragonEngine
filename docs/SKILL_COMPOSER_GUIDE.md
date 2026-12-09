# Skill Composer & DragonVault Integration Guide

## 1. Gameplay / Presentation Decoupling
`SkillAsset` (`content/official/skills/*.skill.json`) separates authoritative gameplay rules from replaceable visual presentation:
- **Gameplay Authority**: `resource_cost`, `cooldown_s`, `base_damage`, and per-phase `duration_s`, `cancellable`, `hitbox_radius_m`, `damage_multiplier` are strictly authoritative. Particle lifetime NEVER governs hitboxes or cooldowns.
- **Visual Presentation**: Each phase references a DragonVault VFX asset by stable `ContentId` (e.g. `rde.official.vfx.astral_vortex` during `Charge`, `rde.official.vfx.celestial_wave` during `Release`).

## 2. Official Generic Skill Library (8 Skills)
All 8 official generic skills are stored as standalone files under `content/official/skills/`:
1. `rde.official.skill.charged_energy_attack`
2. `rde.official.skill.crescent_projectile`
3. `rde.official.skill.energy_transformation`
4. `rde.official.skill.radial_burst`
5. `rde.official.skill.energy_barrier`
6. `rde.official.skill.multi_beam_attack`
7. `rde.official.skill.directional_dash`
8. `rde.official.skill.lightning_chain`

## 3. Selective Packaging
When packaging a game that uses `rde.official.skill.charged_energy_attack`, `resolve_selective_package_closure` automatically pulls only the skill, its referenced VFX assets, their materials, and their modules — excluding all unreferenced DragonVault catalog items.
