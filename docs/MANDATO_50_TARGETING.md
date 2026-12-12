# MANDATO 50 — DRAGONTARGETING & COMBAT SYNCHRONIZATION (`WS43–WS49`)

## 1. 13 Modalità di Targeting & 7 Algoritmi di Scoring (`WS43`, `WS44`)
`DragonTargetingSystem` (`crates/engine_gameplay/src/dragon_targeting.rs`) evolve il lock-on in un framework generico utilizzabile su nemici, boss, NPC amichevoli, alleati, oggetti interattivi e veicoli:
- **13 Modalità**: `SoftTarget`, `HardLockOn`, `AimTarget`, `InteractionTarget`, `AbilityTarget`, `GroundTarget`, `AreaTarget`, `MultiTarget`, `FriendlyTarget`, `HostileTarget`, `ObjectTarget`, `ManualTarget`, `AutomaticTarget`.
- **7 Algoritmi Configurabili (`TargetingProfileAsset`)**: `Nearest`, `ClosestToScreenCenter`, `HighestThreat`, `LowestHealth`, `Directional`, `Manual` e `CustomBlueprintScore` con pesi data-driven (`Content/Data/targeting_profiles.json`) e bonus di isteresi anti-oscillazione.

## 2. Lock-On Avanzato, Presentazione DragonUI & GAS (`WS45–WS47`)
- **Lock-On Robusto**: aggancio/sgancio, switch direzionale Sinistra/Destra o stick 2D con cooldown anti-flicker, timeout di grazia sull'occlusione 3D (`DragonPhysicsWorld::raycast_closest`), rilascio automatico fuori portata e riacquisizione automatica su morte/despawn/cambio fazione del bersaglio, oltre a `camera_assist_yaw_deg`, `strafe_facing_dir` e predizione cinematica del punto di mira.
- **Presentazione DragonUI (`TargetHudPresentation`)**: alimenta `TargetPanel`, `EnemyNameplate` (con scaling sulla distanza, fade d'opacità e clustering automatico delle nameplate sovrapposte entro `0.08 NDC`) e `OffscreenArrowIndicator`.
- **12 Forme GAS (`GasTargetingShape`)**: `SelfCast`, `SingleTarget`, `MultiTarget`, `Cone`, `Sphere`, `Capsule`, `Box`, `Line`, `GroundPlacement`, `Projectile`, `ChainTargeting` e `AreaOfEffect`. La UI visualizza `AbilityTargetPreview` e conferma; solo il Gameplay Framework valida costi/cooldown ed esegue il danno.

## 3. Swept Hitbox/Hurtbox & Visual Targeting Debugger (`WS48`, `WS49`)
- **Garanzia Single-Hit-Per-Window (`SweptAttackWindow`)**: esegue lo sweep continuo della capsula tra la posizione precedente e corrente dei socket dell'arma (`prev_tip..socket_tip`), rispettando le finestre di invulnerabilità (dodge i-frames) e garantendo al massimo un impatto per bersaglio per finestra d'attacco (salvo `multi_hit_interval_s` esplicito), sincronizzando combo counter, critici, hitstop, knockback e camera impulse.
- **Targeting Profile Editor & Live Debugger**: integrato in `crates/engine_editor/src/npc_targeting_editor.rs` per modificare pesi, visualizzare range/LOS/hurtbox/threat, testare switch direzionale e preview delle 12 forme GAS senza ricompilare l'engine.
