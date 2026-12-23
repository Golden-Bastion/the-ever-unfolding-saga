# The Ever-Unfolding Saga — Architecture

## Purpose

This document defines the structural boundaries of the game. It describes where responsibilities live, how systems depend on one another, and the rules that keep the codebase modular. Product-level goals are defined in [the canonical design principles](design-principles.md); this document translates them into technical boundaries and does not claim that every planned system is already implemented.

## Architectural goals

The architecture is built around four principles:

- World simulation is independent from presentation.
- Gameplay content is data-driven rather than embedded in engine logic.
- Persistent world state is separate from character-specific state where possible.
- Systems communicate through explicit responsibilities instead of reaching into one another's internals.

The project should prefer clear responsibility boundaries over splitting modules merely to reduce line counts.

## High-level layers

```text
Application / Game Flow (Bevy)
        │
        ├── Lifecycle / Navigation / Screen orchestration
        ├── Presentation adapters
        └── Semantic input
        │
        ▼
Gameplay Systems
        │
        ├── Gameplay Actions
        ├── Gameplay Interactions
        ├── Character Progression
        ├── Legacy / Death
        ├── Combat
        ├── Console Commands
        └── World / Bootstrap
        │
        ▼
Core State & Models
        │
        ├── World state
        ├── Character state
        ├── Entities
        └── Historical state
        │
        ├───────────────┐
        ▼               ▼
Content / Events    Persistence
```

Content loading supplies definitions to the runtime but should not own live world state. Presentation reads state and produces output but should not implement game rules. Persistence serializes and restores state but should not decide gameplay outcomes.

## Startup recovery and safe mode

The target startup architecture includes a small supervisor and a diagnostic fallback path that do not depend on Bevy's renderer or normal application initialization. Recoverable startup failures should lead to a readable, copyable diagnostic report; manual safe-mode entry and automatic recovery after failed launches are both required. Hard native crashes or operating-system process termination cannot be guaranteed to recover in-process, so durable startup markers and next-launch recovery are part of the design. The detailed contract is maintained in [Startup Recovery and Safe Mode](design/startup-recovery-and-safe-mode.md). This is a target requirement, not a claim that the current startup path already provides it.

## Current module direction

The current codebase has been progressively decomposed from large modules into responsibility-based modules. The intended structure is approximately:

```text
src/
├── main.rs                  # Bevy application entry point
├── bevy_app.rs              # Bevy app/bootstrap configuration
├── audio_settings.rs        # persistent music, effects, and ambience preferences
├── bevy_audio_manager.rs    # state-driven Verdandi contexts and unified audio-bus controls
├── bevy_presentation.rs     # shared Bevy UI primitives and semantic input routing
├── bevy_lifecycle.rs        # start/load/creation/quit/death lifecycle orchestration
├── bevy_navigation_bridge.rs # lifecycle completion and spatial exploration hand-off
├── bevy_gameplay.rs         # persistent spatial pause/World Map overlay and menu interaction
├── bevy_world_geography_map.rs # transient geography-backed map and route presentation
├── bevy_world_map_viewport.rs # transient World Map pan, zoom, and gesture controls
├── bevy_interactions.rs     # NPC dialogue and remains-recovery screens
├── bevy_records.rs          # Character hub, record details, meditation, and journal flows
├── bevy_combat.rs           # combat presentation and interaction
├── bevy_spatial.rs          # Bevy spatial exploration, input, scene lifecycle, and transient ferry scenes
│   ├── physics.rs           # Rapier character controller, bounded collision windows, and local-origin rebasing
│   └── render_3d.rs         # Three-quarter PBR camera, streamed 3D terrain, and optional GLB character presentation
├── bevy_console.rs          # developer-console presentation and input
├── bevy_dev_tools.rs        # Character Lab, World Lab, and on-device Benchmark Lab
├── benchmark.rs             # repeatable benchmark profiles and measurement summaries
├── game.rs                  # gameplay module facade
├── game/
│   ├── actions.rs           # core gameplay actions and renderer-neutral action logic
│   ├── character.rs         # character progression and character-sheet data
│   ├── combat.rs            # combat encounter processing and result view construction
│   ├── console.rs           # developer-console session/state boundary
│   ├── console_commands.rs  # developer-console command implementation
│   ├── console_ui.rs        # renderer-neutral console interaction state and view construction
│   ├── history_screen.rs    # renderer-neutral history view construction
│   ├── interactions.rs      # NPC dialogue, quest interaction, faction memory/reputation
│   ├── legacy.rs            # death, corpses, previous-life recovery
│   ├── navigation.rs        # renderer-neutral world navigation views/rules
│   ├── quests.rs            # quest state and progression rules
│   ├── records.rs           # renderer-neutral record views and mutations
│   ├── state_effects.rs     # shared state-effect helpers
│   ├── time.rs              # time calculations and display values
│   ├── world.rs              # world bootstrap and loaded-state validation
├── presentation.rs          # frontend-independent presentation/view models
├── content.rs               # content module facade
├── content/
│   ├── definitions.rs       # schemas and validation definitions
│   ├── diagnostics.rs      # content diagnostics
│   ├── loader.rs            # base/mod loading and merging
│   └── seeding.rs           # content-to-world translation
├── events.rs                # event runtime
├── model.rs                 # shared game-state and entity models
├── geography.rs             # renderer-neutral macro-geography and persistent placement foundations
│   ├── terrain.rs           # deterministic surface elevation fields on the global macro lattice
│   ├── locations.rs         # persistent location anchors, footprints, and legacy embedding
│   ├── routes.rs            # bounded terrain-aware route planning and crossing profiles
│   ├── frontier.rs          # stable on-demand frontier identities and adjacent-region materialization
│   ├── underground.rs       # deterministic chamber nodes and reciprocal cave-network passages
│   ├── vertical.rs          # bounded deterministic surface entrances and inter-stratum shafts
│   ├── caves.rs             # persistent individual cave chambers and authoritative cave routes
│   ├── mountains.rs         # deterministic mountain-ridge strength and terrain uplift
│   ├── watershed.rs         # hierarchical coarse drainage links and local D8 sampling
│   ├── rivers.rs            # bounded contributing-area and precipitation-potential estimates for river channels
│   ├── river_geometry.rs    # deterministic curved local channel bands and exact route/bank intersections
│   ├── local_surface.rs     # bounded projection of macro terrain and river bands into local tiles
│   ├── depressions.rs       # bounded closed-basin spill-level and footprint analysis
│   ├── waterbodies.rs       # deterministic inland-lake coverage and stable identities
│   ├── hydrology.rs         # unified surface-water classification and immediate river destinations
│   ├── coast.rs             # shoreline adjacency and direction masks derived from elevation
│   └── climate.rs           # deterministic surface climate and biome classification
├── spatial.rs               # renderer-neutral local-map model and deterministic generation
├── spatial_connectors.rs    # global-millimetre connector paths, projection, and bounded segment sampling
├── spatial_chunks.rs        # global/local coordinate frames and 16 m cubic chunk addressing
├── spatial_streaming.rs     # transient one-metre surface heightfields, bounded plans, and active/prefetch geometry residency
├── spatial_animation.rs     # shared directional idle/walk animation contract and playback state
├── spatial_character.rs     # renderer-neutral RGBA layer composition and geometric placeholders
├── persistence.rs           # save/load and migrations
├── input.rs                 # frontend-neutral semantic interaction events
└── rng.rs                   # deterministic/random generation helpers
```

The geography module owns signed global/region coordinate conversion, deterministic coordinate-derived seeds, renderer-independent surface and underground terrain fields, persisted location anchors/footprints, one-time legacy-world embedding, bounded terrain-aware overland route planning, and on-demand cardinal frontier materialization. Underground topology is integrated with persistent world and local-map state: deterministic surface entrances, reciprocal chamber passages, and explicit adjacent-stratum shafts materialize or reuse persistent cave-chamber locations and bidirectional authoritative routes. Cave connections use the separate underground network rather than the surface A* planner. Their local-map entrances are reachable interior transitions; pending transitions materialize only when used, and established maps are upgraded in place without discarding saved terrain, discoveries, props, encounters, or existing passages. Route records persist canonical macro paths, broad profiles, and explicit crossing requirements. New overland passages use planned route headings and inherit route profiles without moving established passages. The direct-corridor sampler remains diagnostic; the A* planner is overland-only, blocks ocean terrain, and treats elevation and mountain ridges as soft costs. Surface elevation, shoreline adjacency, regional temperature and moisture, biome classification, hierarchical watershed drainage, contributing-area and precipitation-potential estimates for river channels, bounded closed-basin depression analysis, deterministic inland-lake coverage, and unified surface-water connectivity are sampled from the shared global lattice. `river_geometry` derives deterministic, shared-endpoint curved channel segments from the authoritative coarse drainage graph; local-map projection rasterizes their bounded width bands, while route planning records fixed-point bank intersections without making the renderer authoritative for water or route topology. Truncated river estimates below the channel threshold remain explicitly inconclusive. Terrain and climate use deterministic fixed-point noise; coarse watershed links descend strictly by representative elevation, while local D8 directions remain within their coarse cell. The precipitation-potential sum is a relative index rather than physical discharge, and channel classification remains area-based. Hydrology remains renderer-independent and derives on demand. The hydrology facade composes ocean, lake, and river samples and exposes immediate river destinations over the existing strictly downhill watershed graph; it does not simulate discharge or water transport. Generated waterbody geometry is not saved; only explicit, stable-ID-keyed waterbody modifications are persisted in world state.

The spatial character pipeline is split at the same boundary: campaign content and character-appearance selection provide stable IDs and semantic layer data; `spatial_character.rs` composes aligned RGBA atlases without Bevy or gameplay state; `bevy_spatial.rs` resolves mod-aware assets, caches Bevy image handles, and presents the result. Missing art uses generated geometric placeholders. Character conditions remain authoritative in the character model, while the compositor only selects the corresponding declared overlays.

The exact module list may evolve, but new modules should represent meaningful responsibilities rather than arbitrary slices of large files.

## Target spatial architecture

The approved target design is an authoritative, continuous 3D spatial world with fully 3D world presentation under the established three-quarter camera. The first production Bevy integration now renders outdoor heightfields through PBR meshes and supports an optional rigged GLB player scene; the wider character, structure, interior, vegetation, and effects migration remains unfinished. TEUS Lab continues to support isolated technical prototypes and validation work.

The current `spatial.rs` local-map model, `spatial_chunks.rs` coordinate contract, `spatial_streaming.rs` surface geometry and bounded residency cache, `bevy_spatial.rs` presentation lifecycle, `bevy_spatial/render_3d.rs` PBR world renderer, and `bevy_spatial/physics.rs` Rapier adapter describe the current transitional production implementation. Rapier 0.37 is the production player-collision backend for the current outdoor terrain window and local-map interiors; its types remain confined to the Bevy adapter. The renderer-neutral world model, global millimetre coordinates, local-map data, and persistence do not depend on Rapier. The integration does not claim that all 3D world traversal and simulation requirements are complete. The target architecture separates:

- **World and geography state:** stable world/region/location identities, global coordinates, shared geographical fields, routes, persistent modifications, and domain entities.
- **Spatial geometry:** streamed chunks and environment-specific geometry representations, with common gameplay-facing collision, traversal, navigation, and spatial-query contracts.
- **Simulation:** entity-owned authoritative state and specialized systems/processes that update it, independently of chunk loading and rendering.
- **Presentation:** Bevy cameras, 3D meshes/materials, model placement, skeletal animation, lighting, and effects. Temporary sprite fallbacks remain only for world elements whose 3D replacements are not yet integrated. Presentation consumes authoritative spatial state and cannot decide gameplay movement or collision.
- **Persistence:** world changes and stable identities survive chunk unloading and are sufficient to reconstruct runtime spatial representations.

The canonical scale is 1 world unit per metre. Authoritative global positions use signed integer millimetres (1,000 mm per world unit), with X/Z horizontal and Y vertical. A runtime spatial origin converts those positions to exact local millimetre offsets before any floating-point presentation conversion. The current f32 conversion helper accepts offsets up to eight kilometres per axis; nearer origins preserve millimetre-scale resolution. The initial spatial chunk is a 16-metre cube addressed through signed chunk coordinates and Euclidean division. Chunks are technical loading units, not natural regions or named locations. Loading, simulation activity, and rendering visibility are separate relevance decisions.

The detailed target contract is maintained in [3D Spatial World and Presentation Architecture](design/3d-spatial-world-and-presentation.md). Do not create parallel gameplay state or a second authoritative world model during prototyping or migration.

## Game flow

`main.rs` starts the Bevy application. Bevy lifecycle systems own start/load/creation/quit/death presentation and navigation. The gameplay-menu adapter owns the spatial pause/navigation overlay, renderer-neutral World Map interaction and graph fallback; `bevy_world_geography_map.rs` renders its geography-backed surface presentation, while `bevy_world_map_viewport.rs` owns transient pan/zoom controls. Dedicated Bevy adapters own records, interaction, combat, and console screens.

Gameplay systems operate on the authoritative model and expose renderer-neutral view data where a frontend needs it. Character progression owns experience gain, level advancement, and character-sheet data. Gameplay interactions own NPC dialogue, quest offering/turn-in, faction memory/reputation updates, NPC availability, and remains recovery. Legacy gameplay owns character death, corpse creation, corpse recovery, and previous-life item recovery. Combat is isolated from general action handling. World/bootstrap logic owns world initialization and validation. Persistence serializes and restores state. The developer console owns command/session state while Bevy owns its rendering and input presentation.

This keeps frontend orchestration separate from simulation rules without maintaining a parallel terminal game loop.

## State ownership

The model represents the authoritative simulation state. Systems should mutate state through explicit functions belonging to the appropriate owner.

World-level state includes persistent locations, factions, world history, event cooldowns, corpses, placed items, explicit waterbody modifications, and other changes that survive character death.

Character-level state includes attributes, experience, conditions, inventory, active quests, and other properties belonging to the current life.

When a character dies and a world is inherited, character-specific state is discarded or intentionally reconstructed while persistent world state remains.

## Entity identity

Every persistent entity uses a stable unique ID. References should use IDs rather than display names.

Names, descriptions, and other presentation fields are not identity. This allows content to be renamed without breaking relationships and makes save compatibility and mod merging more predictable.

## Content architecture

Gameplay definitions are loaded from structured content rather than hardcoded throughout runtime code.

The content layer is responsible for:

- Definitions and schemas.
- Content validation.
- Base content loading.
- Mod discovery and loading.
- Merging by stable identifiers and keys.
- Translation of definitions into initial world state.

The runtime consumes loaded content and should not need to know whether a definition came from the base pack or a mod.

See [`systems/content.md`](systems/content.md) for content-specific details.

## Event architecture

Events are data-driven and executed by a reusable runtime. Definitions can specify triggers, weights, chance gates, conditions, effects, and cooldowns. Event execution can produce persistent world changes and structured history records.

The event system should remain independent of individual hardcoded travel or quest branches.

See [`systems/events.md`](systems/events.md) for details.

## Persistence architecture

Persistence serializes the authoritative world/character state and restores it into a valid runtime state. Save compatibility and migrations belong to the persistence boundary.

Campaign content itself is runtime data and should not be redundantly embedded in save files when it can be safely reloaded from the current content definitions. Runtime-generated procedural events are persisted separately from authored content so procedural progression survives save/load.

## Presentation architecture

Presentation consumes authoritative state and produces frontend-independent view data before frontend-specific rendering occurs. The root `presentation.rs` module contains shared view models expressed only through domain-neutral owned data such as strings, scalars, and collections; it does not depend on Bevy, ratatui, crossterm, or gameplay actions.

Bevy modules translate those view models into UI nodes and semantic input. `bevy_presentation.rs` owns reusable visual primitives, navigation state, and conversion from Bevy keyboard/button interaction into `InputEvent` values. Gameplay, records, interactions, combat, and console adapters consume these semantic events rather than engine-specific keyboard values in their gameplay rules. Audio presentation follows the same separation: `bevy_audio_manager.rs` resolves authoritative lifecycle, combat, and world context into Verdandi music controls and host-owned Bevy audio cues; `audio_settings.rs` persists player volume preferences without placing audio state in campaign saves.

The developer console keeps its command editing, history, completion, scrolling, and view construction in `game/console_ui.rs` and `game/console.rs`; Bevy renders that `ConsoleView` without coupling the command state to a renderer.

The developer-tools frontend owns isolated Character Lab, World Lab, and Benchmark Lab screens. Benchmark profile planning and statistical aggregation live in renderer-neutral `benchmark.rs`; the Bevy adapter executes bounded workloads through the shared character compositor, local-map and world-graph generators, the production spatial renderer, and the mod-aware PNG loading path. Linux and Android runs also sample process resident-set size. GPU execution timing, per-process GPU memory, and allocator traffic remain explicitly unavailable until the renderer and allocator expose reliable instrumentation; Benchmark Lab must not substitute estimates for those measurements.

The terminal frontend has been removed. Ratatui/crossterm are no longer application dependencies, and there is no parallel terminal screen or renderer layer in the shipped application.

Character-sheet presentation is owned by the character module because it is directly tied to character progression state rather than a general action dispatcher.

Legacy mechanics remain independent from lifecycle presentation: `legacy.rs` owns death/corpse state changes and recovery data construction, while Bevy lifecycle systems coordinate the death flow.

Interaction mechanics remain independent from frontend presentation: `interactions.rs` owns dialogue, quest interactions, faction/NPC memory, and availability, while `bevy_interactions.rs` owns selection and rendering.

See [`systems/ui.md`](systems/ui.md) for details.

## Product-direction constraints

- The simulation remains authoritative; visual presentation and input adapters do not decide gameplay outcomes.
- Spatial gameplay is the intended primary mode for exploration and future real-time action combat, while text-based dialogue, records, and contextual feedback remain important.
- The character’s plausible knowledge and ability to influence events constrain both simulation-facing information and command interfaces.
- Keep world-persistent state distinct from character-specific state to support death, inheritance, and long-running campaigns.
- Target desktop and mobile with platform-specific controls/presentation where practical, but do not represent an unvalidated platform as officially supported.
- Single-player gameplay and local persistence should not depend on network services.

These are design constraints, not a statement that every planned feature has already shipped.

## Dependency rules

A system should depend on abstractions or shared models appropriate to its responsibility, not on unrelated implementation details.

In particular:

- Presentation should not implement simulation rules.
- Persistence should not decide gameplay outcomes.
- Content loading should not directly own runtime character state.
- World/bootstrap code should not depend on gameplay action implementations merely to perform world initialization.
- Actions should not duplicate combat, interaction, progression, legacy, presentation, or persistence logic that already has a dedicated owner.
- Gameplay interactions may use action-owned turn/progression helpers where those helpers are still shared gameplay infrastructure, but interaction-specific rules belong in `interactions.rs`.
- Legacy mechanics should remain independent from lifecycle presentation and own only death, corpse, and previous-life recovery responsibilities.
- Character progression should remain independent from world/bootstrap and persistence implementation details.
- Shared models should remain focused on state and domain representation rather than becoming a catch-all service module.
- Bevy frontend systems should consume renderer-neutral views and semantic input rather than embed gameplay rules or persistence decisions.

## Compatibility and refactoring

Refactoring should preserve gameplay behavior, save compatibility, and screen flow unless the change explicitly intends to alter them.

When a module becomes large, first identify cohesive responsibilities and move them behind clear interfaces. Do not split code solely because a file has many lines.

Architecture changes should include focused tests around affected behavior and should avoid introducing parallel state systems.

## Documentation boundaries

The documentation hierarchy and authority rules are maintained in the [documentation index](README.md). This document owns code structure, module responsibilities, state ownership, and dependency rules only.

Detailed intended gameplay behavior belongs in [design specifications](design/README.md). Current runtime behavior belongs in [system references](systems/README.md). The [roadmap](../ROADMAP.md) owns unfinished work and sequencing; changelogs own completed work. Do not use architecture documentation as a duplicate product vision or implementation tracker.
