# MANDATO 51 — DragonFX Report

## Integrazione DragonFX / Niagara in MetallariVsTruzzi
Il runtime standalone e l'editor condividono il sistema `NiagaraSystem` (`crates/engine_render::niagara`) con `VfxCommandQueue`, billboard mesh rendering e binding data-driven in `projects/MetallariVsTruzzi/Content/Data/vfx_bindings.json`.

## Effetti configurati e collegati alle abilità
- **Colpi base e reazioni**: `NS_Hit_Punch`, `NS_Hit_Kick`, `NS_Hit_Weapon`, `NS_Hit_Shockwave`, `NS_Hit_LandingDust`, `NS_Game_Stun`, `NS_Anime_Dissolve`.
- **Difesa/Schivata**: `NS_Anime_Teleport` (dodge), `NS_Debris_MetalSparks` (parry), `NS_Anime_EnergyShield` (block).
- **Abilità speciali (`abilities.json` + `vfx_bindings.json`)**:
  - Heavy Punch: `NS_Skill_MetalUppercut`
  - Guitar Strike: `NS_Skill_PowerChordSlash` (scia arma magenta `[1.0, 0.16, 0.58, 0.96]`)
  - Growl Shockwave: `NS_Skill_MetalGrowl`
  - Scream of the Damned: `NS_Skill_ScreamOfTheDamned`
- **Ambiente Palermo**: `NS_Env_Fireflies`, `NS_Env_AtmoMotes`, `NS_Env_ExhaustSmoke`, `NS_Env_TireSmoke`.

## Verifica automatica
`cargo test --release -p engine_runtime --bin engine-runtime`:
- `runtime_vfx_tests::attached_vfx_follows_the_sampled_socket_and_falls_back_to_the_entity` — **PASS**
- `runtime_vfx_tests::begin_play_vfx_commands_reach_the_native_runtime_in_order` — **PASS**

## Limiti residui
Gli effetti anime complessi con mesh dedicate (es. teschio 3D gigante e pentagrammi/note musicali articolati della 6ª reference per `Scream of the Damned`) sono attualmente coperti da emitter particellari/shockwave Niagara e richiedono un ulteriore pass di mesh/ribbon VFX dedicati.
