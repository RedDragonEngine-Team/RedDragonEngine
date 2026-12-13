# MANDATO 51 — Combat & Targeting Report

## Stato del sistema di combattimento
Il combattimento utilizza l'unico sistema canonico condiviso (`UnifiedGameplaySession` + `DragonTargetingSystem` + `SweptAttackWindow` in `crates/engine_gameplay`).

## Correzioni e verifiche M51
- **Allineamento abilità e slot numerici (`8b20655`, `23fbd65`)**: `protagonist.json` riserva i due attacchi base (`LMB` Colpo Rapido `mvt.light_combo_1`, `RMB` Montante Devastante `mvt.heavy_punch`) ed espone le 4 abilità numeriche su `1..4`:
  1. `mvt.guitar_strike` — **Fendente Power-Chord** (ArcSweep 4.2m, 130°, `NS_Skill_PowerChordSlash`, hitstop 0.08s)
  2. `mvt.growl_shockwave` — **Onda Growl Metal** (RadialShockwave 7.5m, `NS_Skill_MetalGrowl`, hitstop 0.10s)
  3. `mvt.scream_of_the_damned` — **Urlo dei Dannati** (RadialShockwave 11.0m, `NS_Skill_ScreamOfTheDamned`, hitstop 0.14s, slow-mo 0.24x, FOV 44°)
  4. `mvt.iron_vein_overdrive` — **Assolo Iron Vein Overdrive** (RadialShockwave 6.4m)
- **Blocco input durante modali e dialoghi (`8b20655`, `199cf5f`)**: impediti attacchi e lock-on quando un menu o un dialogo è aperto o appena chiuso nello stesso frame; pulizia tasti alla perdita di focus e ritenzione dei tocchi brevi tra due redraw (`1a38520`).
- **Targhette e lock-on (`e5c396e`)**: priorità visiva al bersaglio agganciato, separazione verticale delle nameplate fino a 4 righe, parentesi/indicatori e coerenza con `DragonTargetingSystem`.
- **Verifica automatica (`engine_gameplay --lib`)**: 162/162 test superati, inclusi hitbox swept anti-double-hit, combo input buffering, parry/dodge, death lockout, lock-on su entità morte e combattimento multiplo.
