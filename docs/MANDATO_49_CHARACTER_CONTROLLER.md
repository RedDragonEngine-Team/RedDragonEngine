# MANDATO 49 — Character Controller Report (WS31, WS32)

- **Implementazione canonica**: engine_physics::dragon_physics::{DragonCharacterConfig, DragonCharacterState}.
- **Parametri default**: adius=0.35m, standing_height=1.75m, crouch_height=1.05m, walk=3.2 m/s, un=5.8 m/s, sprint=8.5 m/s, jump=6.5 m/s, gravity=-20.0 m/s², coyote_time=0.12s, jump_buffer=0.14s, max_slope=45°, step_offset=0.35m.
- **Verifica**: test unitario character_controller_coyote_time_jump_buffer_and_knockback superato.
