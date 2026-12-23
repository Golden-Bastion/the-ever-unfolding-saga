# 3D Spatial World and Presentation Architecture

> Status: approved target design. The production game is transitioning to fully 3D presentation; the current Bevy implementation is an initial rendering integration, not completion of the visual migration. The private [TEUS Lab repository](https://github.com/Golden-Bastion/teus-lab) remains available for isolated 3D prototypes, technical experiments, and validation evidence.

## Purpose

This document owns the authoritative spatial representation: geometry, movement space, physical modification, chunk streaming, reconstruction, and the boundary between world state and presentation. [World Topology and Seamless Traversal](world-topology-and-travel.md) owns connectivity and frontier rules; [World Scale and Travel](world-scale-and-travel.md) owns physical units and journey-scale expectations; [3D Visual Direction](3d-visual-direction.md) owns the final asset and rendering quality target.

Define the spatial foundation for a continuous, persistent, progressively generated world. The world is authoritative 3D gameplay space and the final world presentation is fully 3D. The established three-quarter camera remains the default spatial view.

This direction supersedes the earlier proposal in which gameplay remained two-dimensional and 3D was only a rendering technique. The earlier proposal is retained as historical design context in [the archived 2D-gameplay/3D-rendering proposal](hybrid-2d-gameplay-3d-rendering-history.md).

## 1. Authoritative spatial world

The world model exists independently of loaded geometry, spatial chunks, and rendering.

- Persistent world entities have stable identities and authoritative state whether or not their surroundings are currently loaded.
- Geography, locations, routes, ownership, resources, discoveries, and lasting changes are world data, not properties owned by a rendered scene.
- A spatial chunk is a runtime/loading representation of part of the world. Loading, unloading, or rebuilding it must not create, destroy, or reset the underlying place.
- Presentation reads authoritative spatial and world state. Camera transforms, render depth, model bounds, lighting, and visibility do not decide gameplay outcomes.
- Geometry generation may be deferred until it is needed, but generation must respect already-established world state and shared geographical constraints.

World state, spatial geometry, and presentation are related layers with explicit interfaces; they are not competing sources of truth.

## 2. Continuous world and topology

The target is seamless physical traversal wherever the world is physically connected. This applies to outdoor environments, settlements, buildings, interiors, caves, dungeons, and connected underground networks.

A named location is a persistent world concept and geographical description, not inherently one map, scene, or loading boundary. A large location may span many chunks; a chunk may contain part of a location or parts of more than one logical area. Region and location boundaries do not automatically interrupt movement.

Doors, gates, staircases, ladders, shafts, tunnels, cave passages, bridges, and other structures provide physical connections through the 3D environment. Crossing them should not require a destination-selection menu or a separate travel scene when the geometry is intended to be traversable. Streaming may load the destination space before the player reaches it.

The geographical adjacency graph and travel connectivity remain distinct:

- **Geographical adjacency** describes which natural regions share boundaries and how their geography relates.
- **Travel connectivity** describes established roads, paths, bridges, ferries, passes, transport services, and other route-level relationships.
- **Spatial traversability** is determined by the actual geometry, barriers, actor capabilities, and current world state.
- **Fast travel** remains an optional convenience for known, usable routes. It does not replace or define physical movement.

A travel graph may support route discovery, journey estimation, navigation guidance, faction logistics, and fast travel. It must not be treated as a substitute for the continuous spatial world or as proof that an actor can physically pass through blocked geometry.

### Authored area connectors

An authored connection joins two independently placed spatial areas without changing either area's transform. Resolve each endpoint from its own area's local threshold and persisted global transform. Optional intermediate waypoints are absolute signed-millimetre global positions, ordered from the authored source to destination; when none are supplied, the resolved endpoint pair defines a deterministic direct path. Reverse traversal reverses the waypoint order and is exposed only for bidirectional connections.

A connection is a physical spatial segment, not a render-only bridge or an instant area swap. Generate a continuous walkable floor and lateral collision boundaries along its polyline, including elevation-following ramps. Ordinary grounded traversal is limited by the controller's 35-degree maximum slope; routes that exceed it need authored bends or a different traversal capability such as a ladder or shaft. Keep geometry and collision resident only around the player, using the global millimetre path as source data and a nearby chunk-centred origin for local physics/presentation.

The source area remains the active narrative/spatial area while the character is inside the connector. Change the active area only when the character reaches its destination threshold. Physics, camera, area sprites, terrain chunks, and the connector must retain one continuous global presentation frame through origin rebases. Persist only the stable connection identity/direction and authoritative character global position needed to reconstruct a traversal after re-entry; do not persist transient physics-engine state or introduce a save-envelope migration for this feature.

## 3. Fully 3D presentation and the three-quarter camera

The final spatial presentation is fully 3D. Characters, NPCs, enemies, creatures, equipment, props, vegetation, buildings, interiors, terrain features, and environmental effects are world-space 3D assets. A 2D sprite may remain temporarily as a fallback during migration, but sprite-based world presentation is not an alternative final art direction.

Retain the flexible three-quarter camera as the standard view. The camera may use orthographic projection and a controlled perspective to preserve clear ground-plane movement, spatial awareness, combat readability, and coherent composition. Do not change to first-person or conventional over-the-shoulder third-person as a shortcut to making the game appear 3D.

Use low-to-mid-poly models as the normal production baseline, with deliberate higher detail for visually prominent characters, distinctive creatures, bosses, and important architectural features. Visual quality comes from coherent silhouettes, believable proportions, clean geometry, well-authored materials, lighting, atmosphere, and composition—not a uniform high polygon count. Materials may use base colour, roughness, metallic response, normal detail, and emissive elements where appropriate. The complete artistic contract is maintained in [3D Visual Direction](3d-visual-direction.md).

Imported characters and creatures use rigged 3D animation. Model pivots, scale, orientation, ground contact, and clip names must follow explicit asset contracts. The current first player-model integration uses self-contained GLB 2.0 with +Y up, local +Z forward, a ground-contact pivot, and named Idle and Walk clips. Those clips drive presentation only; authoritative movement and position remain owned by gameplay and physics.

Visual level of detail follows projected screen contribution, camera zoom, pixel footprint, and visibility—not player distance. In the three-quarter orthographic view, approach distance alone does not increase apparent object size. Keep visual LOD, simulation fidelity, and world/chunk streaming as separate decisions. Changing visual detail must not affect collision, reachability, identity, simulation outcomes, or persistence.

Lighting, shadows, ambient occlusion, bloom, volumetrics, fog, particles, foliage density, texture quality, resolution, anti-aliasing, view distance, and model detail should be independently configurable where practical. Quality presets provide sensible combinations, while capability-aware fallbacks keep constrained hardware stable. Performance constraints are addressed through measured budgets and selectable quality rather than reducing the intended visual direction.

2D UI, text, cartography, diagrams, and other deliberately flat interface elements remain appropriate. That does not make 2D sprites the final representation for characters or the physical game world.

## 4. Movement and actor capabilities

Ordinary movement is geometry-constrained. Grounded actors follow traversable surfaces and cannot move through solid obstacles merely because a two-dimensional projection makes the path appear clear.

Movement capabilities determine which spatial connections an actor can use. Capabilities may include grounded locomotion, climbing, jumping, falling, swimming, flying, squeezing, or other abilities justified by gameplay and creature design.

The same world can therefore support different valid paths for different actors. A bird may fly over a wall; a horse may be unable to climb a narrow staircase; an injured person may be unable to traverse a difficult slope.

Navigation must consider:
- Actual 3D geometry and traversable surfaces.
- Actor size, movement capabilities, condition, and relevant equipment.
- Doors, barriers, elevation changes, slopes, ladders, and other connections.
- Hazards and movement costs where supported.
- Perception and knowledge constraints when choosing what route an actor would attempt.

A 3D navigation mesh is one possible representation, not a decision already made. Different geometry types may require different navigation representations behind common traversal queries.

## 5. Hybrid geometry representation

No single geometry representation is required for every environment. Use the representation that fits the structure and gameplay:

- Heightfields for suitable broad outdoor terrain.
- Mesh geometry for cliffs, overhangs, rock formations, complex surfaces, and structures.
- Volumetric or voxel-like representations where excavation, destruction, or enclosed terrain makes them worthwhile.
- Modular geometry for buildings, rooms, architecture, and repeatable construction.
- Specialized geometry or graph-backed structures for cave and underground networks where appropriate.

These representations must expose consistent gameplay-facing capabilities for collision, movement, navigation, spatial queries, interaction, and persistence. A geometry backend must not create a separate ruleset for movement or interaction.

The choice of representation is a technical means to support the world, not a reason to force every environment into the same shape.

## 6. Selective environmental modification

Environmental modification is systemic where the material, structure, tools, and circumstances make it plausible. Not everything is destructible or modifiable.

Keep these capabilities distinct:
- **Damage and destructibility:** whether an entity or structure can be damaged, broken, or destroyed.
- **Modification:** whether its shape or state can be altered, such as digging soil or excavating suitable rock.
- **Replacement:** whether it can be removed and something else built or installed in its place.

Examples may include digging soil, mining suitable rock, felling trees, burning flammable structures, demolishing a vulnerable wall, damaging a bridge, or collapsing a supported cave section. Solid geological formations and appropriately durable structures need not be arbitrarily removable.

Modification rules should follow material and structural properties, tools, force, and gameplay abstractions. They should not be a collection of unrelated one-off scripts where a reusable rule is justified.

Persistent changes must be stored as authoritative world changes or stable modifications to generated geometry. Regenerating or streaming a chunk must never restore a destroyed bridge, erase an excavation, or undo another established change. Persist compact deterministic generation provenance and sparse deviations, not a permanent copy of generated base geometry. Reconstruct the base with the current pinned generator and reapply authoritative mutations. A generator-version mismatch or older save-envelope version is rejected; the project does not retain historical generators or migrate old saves indefinitely.

## 7. Gameplay-driven physical simulation

TEUS is a game, not a scientific simulator. Simulate physical processes when they produce meaningful gameplay, believable consequences, or useful systemic interactions. Choose an abstraction appropriate to the experience rather than pursuing physical accuracy for its own sake.

Examples include fire spreading among suitable materials, smoke affecting visibility, water following terrain and interacting with passages, falling objects, structural collapse, and damage propagation. These are examples of possible capabilities, not a commitment to implement all of them at once.

Keep physical resolution distinct from world-level consequences:
- Physics and geometry resolve physical contact, movement, forces, and supported physical events.
- World simulation owns authoritative consequences such as injuries, deaths, fires as ongoing world conditions, damaged infrastructure, NPC evacuation decisions, faction responses, and history.
- NPC and faction systems decide how actors respond using their own knowledge, goals, capabilities, and resources.

A process may use detailed simulation while relevant and aggregate or scheduled resolution when inactive, provided its promised consequences and causal history are preserved. Do not run continuous high-cost simulation merely because an engine can do so.

### Production physics backend decision

Production player movement and static spatial collision use Rapier 0.37 through `bevy_rapier3d`. The dependency enables only its `dim3` backend feature; physics debug rendering, mesh-import conveniences, picking integration, PBR, lighting, and shadow features are not enabled. Rapier owns transient contact resolution and kinematic movement, not global identity, persistent world state, geography, or save data. The Bevy adapter rebuilds local physics representations from authoritative millimetre positions, deterministic surface geometry, sparse world modifications, and the current authored local-map records.

The current outdoor implementation uses a welded 48 × 48 m terrain mesh for the active collision window, built from the shared one-metre global heightfield samples, plus a separate compound of primitive authored blockers. The native 3D renderer consumes the resolved gameplay position; transitional sprite fallbacks remain independent of gameplay state. Interior and underground geometry continue to use a local flat collision plane until their physical vertical mappings are defined. This is the production backend decision for player movement; which additional world processes deserve physical simulation remains a separate gameplay decision.

## 8. World units and coordinate spaces

The canonical scale is **1 world unit (WU) = 1 metre**.

Distinguish three coordinate responsibilities:

1. **Global coordinates** identify the authoritative position in the world.
2. **Regional coordinates** express that same position relative to a stable geographical region identity.
3. **Local coordinates** express it relative to a nearby simulation, physics, or rendering origin.

These are transformations of one position, not separate authoritative positions. Re-origining a local simulation or render space must not change an entity's global position. Keep local offsets exact in millimetres for coordinate arithmetic; convert them to floating-point world units only after selecting a nearby origin.

The authoritative global position uses signed integer millimetres on all three axes: 1,000 mm = 1 world unit (metre). X and Z are horizontal; Y is vertical. This provides millimetre precision without floating-point drift over long distances. Convert to nearby floating-point coordinates only after selecting a local origin for physics or rendering. Chunk coordinates and local offsets are derived from the same global position using Euclidean division, including for negative coordinates. Signed 64-bit millimetres have finite representational bounds, so conversions and local-origin calculations must use checked arithmetic.

As a transitional bridge from the existing local-map prototype, outdoor `LocalSurfaceMap` uses a fixed 4,000 mm horizontal tile spacing. A map's dimensions determine its metric bounds; its persisted macro anchor marks the centre of those bounds. The local-to-global transform accepts continuous millimetre offsets, so authoritative movement positions are not quantized to tile centres. The location's `footprint_radius_samples` remains placement/clearance metadata and does not scale or resize the map. This compatibility projection does not change the target of a continuous world reconstructed from global geography and persistent domain state.

The world has no predetermined maximum extent. New regions are generated progressively as the player approaches the established frontier. A finite coordinate representation must still have explicit overflow handling; “unbounded” is a world-design goal, not permission to ignore numeric limits.

World-owned NPC and corpse records retain an optional absolute `GlobalSpatialPosition` alongside their stable entity identity and domain state. The active character also retains an optional absolute global position for its current life. All present values use the full signed-millimetre X/Y/Z coordinate contract and are independent of loaded maps or chunks. For generic outdoor maps, legacy actor tile placements lazily initialize missing global positions, while stored actor positions resolve back to local tiles when their positions fall within the current map and target cells remain valid. The player's continuous local tile position is synchronized to a global position using the fixed metric surface transform and calibrated elevation; a matching saved global position restores the sub-tile local position on re-entry. Current movement, collision, rendering, and interactions still use the transitional local-map representation. Interior floor elevations and underground depth remain uncalibrated, so those spaces retain local-only positions until their vertical mappings are defined.

## 9. Spatial chunks and streaming

Use uniform 16 × 16 × 16 metre base spatial chunks (16,000 mm per axis) as the common technical loading unit. This cubic layout is the initial production coordinate contract, versioned independently from macro-geography. It is a deliberately simple baseline informed by TEUS Lab's one-metre ground grid and small traversable scene; it is not yet a measured streaming-performance optimum. Desktop and representative Android profiling must validate active-chunk memory, generation/loading latency, frame pacing, and boundary prefetch before broad environments are expanded. Any later dimension/layout change must be explicit rather than silently reinterpreting persisted chunk identities. Large locations and environments are composed of more chunks, not special map types with unrelated streaming rules.

The first outdoor surface-geometry increment reconstructs each 16 × 16 m horizontal chunk footprint as a 17 × 17 heightfield sampled at one-metre intervals. Its horizontal address is aligned with the X/Z axes of the cubic chunk grid; vertex elevations remain absolute global Y values. This is a geometry sampling grid over the existing 4 m local-surface projection and 32 m macro-geography lattice, not newly generated one-metre source detail. Ocean bathymetry remains unknown and is not fabricated. The v0.53.60 implementation added a bounded active/prefetch candidate planner. The v0.53.61 runtime increment adds a viewport-derived horizontal surface window for the transitional outdoor renderer, with a minimum 7 × 7 active / 9 × 9 resident window and a hard 17 × 17 residency cap. It caches and reuses heightfields, evicts derived geometry outside the window, culls non-active local scene entities, and selects NPC/corpse presentation by global chunk position where available. Prefetch is CPU geometry only, and a changed window currently rebuilds the active scene subset as a group. The v0.53.63 increment adds sparse world-owned elevation deltas on the same global one-metre vertex lattice; resident geometry and active render meshes invalidate only for chunks intersecting changed vertices, including both sides of shared edges. This remains bounded streaming within the transitional local-area representation; roaming hostile encounters can now cross authored connections between already-materialized areas, but this does not provide continuous multi-area player traversal, general NPC simulation, full environmental modification, or modification-aware collision/navigation. The viewport-derived radii are camera-coverage bounds, not performance budgets. The one-metre sampling resolution is also an initial reconstruction choice, not a validated performance target.

A chunk is not a region, location, biome, or simulation domain. It is a technical unit for spatial generation, loading, memory management, and possibly persistence partitioning. A small location may fit within one chunk or a few chunks; a large settlement, forest, cave system, or underground complex may span many. Different environments may contain very different geometry and entity counts within the same base chunk dimensions.

Keep three independent decisions:
- **Spatial loading:** whether geometry and runtime spatial structures are resident.
- **Simulation activity:** what entities and processes are currently updated in detail, aggregate form, or through deferred work.
- **Rendering:** what is visible or needed by the camera and presentation.

A loaded chunk need not be fully simulated or rendered. A relevant entity or process may need simulation while outside the rendered area. A visible region may use simplified presentation while retaining authoritative geometry and state.

Streaming is relevance-based, not distance-only. Consider proximity, expected movement, visibility, likely paths, connected doors/passages, active encounters, NPCs, scheduled activity, simulation dependencies, and memory/performance budgets. Predictive loading should prepare connected spaces before the player reaches them and avoid visible loading boundaries during ordinary movement.

The player should move naturally between chunks and logical locations. Chunk boundaries must not require an interaction, travel selection, scene transition, or artificial pause.

## 10. Unloading, persistence, and reconstruction

Unloading releases temporary runtime representations and resources; it does not erase the world.

Persist meaningful state, including as applicable:
- Modified or destroyed geometry and structures.
- Excavations and construction.
- Items and entities that remain in the world.
- Stable entity identities, ownership, relationships, and important memories.
- Discoveries and spatial changes.
- Ongoing processes, deadlines, and state needed for deterministic catch-up.

Do not automatically persist every transient physics-engine detail. Persist the authoritative gameplay state needed to reconstruct a valid result. When a chunk reloads, reconstruct geometry and runtime entities from deterministic base generation plus persistent modifications and current world state.

Ongoing processes must either continue through an appropriate active/aggregate simulation or be resolved through scheduled/deferred updates. Unloading cannot freeze a fire, erase an obligation, or make an NPC forget a consequential commitment unless the relevant gameplay rule explicitly says so.

## 11. Platform and validation constraints

Desktop and Android remain first-class targets. The architecture must support bounded active geometry, relevance-based streaming, and different rendering detail without changing authoritative gameplay outcomes.

Validation should eventually cover:
- Continuous traversal across chunk, region, location, building, cave, and underground boundaries.
- No visible or gameplay discontinuity when adjacent chunks load in different orders.
- Correct collision and navigation across supported geometry representations.
- Different actor capabilities producing valid, distinct traversal results.
- Stable global positions during local-origin changes.
- Persistent destruction, excavation, construction, item placement, and entity state after unload/reload and save/load.
- Correct separation of simulation, loading, and rendering relevance.
- Deterministic generation and idempotent reconstruction.
- Bounded CPU, memory, GPU, and loading costs on representative desktop and Android hardware.

## Details intentionally left open

The following are not settled by this specification:

- Backend choices for geometry types beyond the initial cave/interior floor implementation. Cave and interior walkable floors use one welded triangulated mesh derived from saved walkable-cell topology, anchored to the area's calibrated global floor datum; existing tile art remains a transitional presentation fallback. Outdoor terrain continues to use globally sampled heightfields and their derived meshes. Other underground formations and structures remain open to focused prototypes.
- Which additional world processes warrant physical simulation and their active/aggregate update policy.
- Navigation representation and algorithms for each geometry type.
- Exact streaming radii, relevance weights, prefetch rules, and memory budgets.
- Exact world dimensions for regions, settlements, interiors, and continents.
- Fine camera follow/zoom tuning, material authoring, lighting, and scalable shadow/effect implementation details.
- The integration of additional geometry types and gameplay systems beyond the current outdoor terrain and local-map collision window.

These should be resolved through focused design and representative prototypes, not guessed in this document. Real-time shadows remain deferred while the TEUS Lab mobile shadow issue is unresolved.

## Related specifications

- [World topology and seamless traversal](world-topology-and-travel.md).
- [Procedural content generation](procedural-content-generation.md).
- [World scale and travel](world-scale-and-travel.md).
- [World simulation](world-simulation.md).
- [NPC behaviour](npc-behavior.md).
- [Spatial gameplay](spatial-gameplay.md).
- [3D visual direction](3d-visual-direction.md).
- [Architecture](../architecture.md).
