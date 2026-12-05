# System documentation

These documents describe current implementation behavior, data ownership, runtime contracts, and operational details. They are not future design proposals or progress trackers. For intended future behavior, use the [design specification index](../design/README.md); for unfinished work and sequencing, use the root [roadmap](../../ROADMAP.md).

## Runtime systems

- [Spatial exploration](spatial-exploration.md) — current local spatial model, movement, interactions, encounters, camera, HUD, character presentation, and migration details.
- [World map](world-map.md) — current world-map presentation, discovery visibility, route display, and travel handoff.
- [Encounters](encounters.md) — persistent local encounter records, materialization, behavior, lifecycle, and persistence.
- [Equipment](equipment.md) — authoritative equipment records, inventory ownership, worn appearance, and corpse snapshots.
- [Events](events.md) — data-driven event definitions, conditions, effects, cooldowns, and runtime execution.
- [Content](content.md) — base content, modules, mods, schema validation, authored spatial content, and asset contracts.
- [Persistence](persistence.md) — save storage, schema versions, load behavior, compatibility, and world/character boundaries.
- [Audio](audio.md) — Bevy audio adapter, Verdandi ownership, music context, effects, ambience, shutdown, and preferences.
- [UI](ui.md) — current screen flow, navigation, contextual overlays, menus, and presentation ownership.
- [UI presentation](ui-presentation.md) — renderer-facing UI composition and presentation implementation details.

## World and development infrastructure

- [Macro-geography](macro-geography.md) — current deterministic terrain, climate, hydrology, rivers, lakes, mountains, caves, route geometry, and persistent geography modifications.
- [Spatial coordinates and chunks](spatial-chunks.md) — current global/local coordinate frames, chunk addressing, one-metre surface heightfield reconstruction, bounded chunk selection, exact rebasing, and the limits of floating-point conversion.
- [Benchmark Lab](benchmark-lab.md) — in-game repeatable performance workloads, profiling observations, and measurement boundaries.

## Migration and transition records

- [Spatial-first migration](spatial-first-migration.md) — audit of former dashboard functions and their current destinations in the spatial-first experience.

Keep implementation facts here only while they remain true. When behavior changes, update the relevant system reference in the same milestone. Do not copy a complete system implementation inventory into design specifications; link here when current behavior matters.
