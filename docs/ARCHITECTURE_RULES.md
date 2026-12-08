# Engine Architecture Rules

## Fundamental principles

- Engine Core must remain game-agnostic.
- Engine systems must not depend on game projects.
- Runtime must not depend on editor-only functionality.
- Generic plugins must remain reusable.
- Game-specific content belongs to game projects.
- Prefer data assets, Blueprint and scripts for game-specific gameplay.
- Use project plugins for native game-specific extensions when necessary.
- Extend generic engine functionality only when a reusable capability is missing.
- Never hardcode game-specific weapons, abilities, characters, factions, quests, maps or UI into the engine.
- Never make the Play In Editor implementation depend on a specific game.
- Do not duplicate existing systems.
- Do not introduce unnecessary dependencies.
- Do not introduce unnecessary abstraction layers.
- Preserve useful functionality.
- Prefer simple, efficient and maintainable implementations.
- Measure performance before and after significant changes.
- Keep source assets, derived data, runtime assets and caches separated.
- Validate architecture boundaries through automated tests.
- Keep private game projects and their content outside the public engine repository.
- Never publish private project assets or data without explicit authorization.

## Required implementation order

When implementing a new game feature:

1. Inspect existing engine capabilities.
2. Use existing data assets and configuration.
3. Use Blueprint when appropriate.
4. Use scripting when appropriate.
5. Use project-specific plugins for native custom functionality.
6. Extend reusable generic plugins when necessary.
7. Modify Engine Core only for genuinely fundamental engine capabilities.

## Before completing a task

- Verify dependency direction.
- Verify project isolation.
- Verify functionality.
- Run appropriate tests.
- Check performance implications.
- Check Git status.
- Check private content exclusion.
- Document relevant architectural decisions.

Performance, quality, modularity, simplicity and low resource consumption are fundamental requirements.
