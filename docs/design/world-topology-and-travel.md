# World Topology and Seamless Spatial Traversal

> Design record migrated from [GitHub issue #365](https://github.com/Golden-Bastion/the-ever-unfolding-saga/issues/365). This document preserves the settled direction, constraints, and intentionally open design choices. Implementation status and sequencing belong in the root [roadmap](../../ROADMAP.md); this document is not a progress log.

The prior graph/local-map design and its implementation history are retained below for migration context. They no longer define the target player experience. The approved target is a continuous, progressively generated 3D spatial world, as described in [3D Spatial World and Presentation Architecture](3d-spatial-world-and-presentation.md).

**Current v0.53.113 decision:** the temporary known-route fast-travel action and map destination selection have been removed. The route graph remains authoritative for physical passage validation, route discovery, journey estimates, and logistics. Any future journey-skipping mechanic must be separately designed as an in-world system; the World Map remains informational. Historical fast-travel references in the transitional implementation record below describe superseded behavior.

## Scope

This document owns world connectivity and topology: geographical adjacency, route connectivity, frontier expansion, and the relationship between logical locations and physical traversal. It does not own metre-scale movement values, travel-time expectations, or the detailed geometry/streaming representation; those belong to [World Scale and Travel](world-scale-and-travel.md) and [3D Spatial World and Presentation Architecture](3d-spatial-world-and-presentation.md), respectively.

## Goal

Define a persistent, progressively generated world whose geography, locations, and routes remain coherent independently of loading and rendering. The world expands by adding distinct neighboring regions at established geographical boundaries; regions do not grow to absorb exploration.

## Current target architecture

The approved target is a seamless, physically traversable 3D world. Outdoor terrain, settlements, buildings, interiors, caves, dungeons, and connected underground spaces belong to the same continuous spatial world wherever they physically connect. Crossing a logical location or region boundary does not inherently trigger a map transition or destination-selection menu. Spatial chunks are streamed around relevant activity; they are not player-facing destinations.

The world model exists independently of loaded geometry, spatial chunks, and rendering. Regions are stable, variable-sized geographical units with boundaries derived primarily from natural geography. Generate broad geography first, then progressively derive regional detail, locations, and detailed spatial geometry. The regular coordinate/sample partition used by the current macro-geography implementation is a technical indexing/generation structure, not the definition of natural region boundaries.

Keep geographical adjacency, travel connectivity, and physical traversability distinct. Geographical adjacency records which regions meet. Travel connectivity records roads, paths, passes, bridges, ferries, and other journey-level infrastructure. Physical traversability is determined by 3D geometry, current barriers, and actor capabilities. The travel graph remains useful for route knowledge, physical passage validation, journey estimates, and logistics; it does not replace continuous movement or provide a current fast-travel action.

Regions organize natural geography, world locations, and connections. They do not own all simulation state. Settlements, factions, NPCs, resources, ecosystems, and historical events retain their own identities and domain ownership, and may span multiple regions.

The world uses 1 world unit per metre. Global, region-relative, and local coordinates describe the same authoritative position. Uniform base spatial chunks are streamed according to relevance, while loading, simulation activity, and rendering remain independent. Unloading a chunk releases its runtime representation but preserves meaningful world changes and the state required to reconstruct it.

These are target design decisions, not a claim that the current v0.53.x local-map and route implementation already provides seamless traversal or streaming.

## v0.53 implementation record: graph-and-local-map transition model (transitional)

### 1. Two levels of geography

The world uses two complementary structures:

- **Regional layer:** a potentially very large set of regions identified by stable world coordinates. Regions establish broad geography and contain world-level locations and routes.
- **Location layer:** a graph of settlements, wilderness areas, ruins, landmarks, and other travel destinations. Explicit graph connections determine which locations can be reached from which others.

A region is not a continuous tile map. Regions and locations are connected through the world graph. Intermediate locations may connect major destinations, as in area-based exploration games where travel occurs through linked maps.

The global world does not need one seamless terrain surface. Each location has its own local map, loaded as the active spatial area when the player enters that location.

### 2. Spatial locations and interaction ownership

Spatial gameplay is the normal player-facing context. There is no separate location-level **Explore** action or dashboard that the player must enter before playing a location.

- A world location reached through the route graph is experienced through its own local spatial map. Entering or returning to that location loads its spatial area; it is not an optional activity layered on top of a detached location screen.
- Local maps may be authored or procedurally generated, and their scale and detail can vary by location. A small or simple location does not need the same complexity as a wilderness region or major settlement.
- Generate a location's map lazily when it is first needed, rather than generating every location at world creation.
- Once established, a local map and its meaningful state must persist rather than silently rerolling on re-entry.
- Ordinary interactions belong in spatial gameplay and are exposed contextually by proximity and eligibility. Talking to nearby NPCs already follows this model; trade, when implemented, should use the same in-world interaction flow rather than a detached location-level action.
- Deliberate character and system activities may remain in dedicated interfaces. Meditation, for example, is available from the spatial pause menu only when the authoritative safety rules permit it; character records remain in their dedicated hub.
- Known-route fast travel is a convenience for skipping eligible journeys, not a replacement for spatial interaction within the current location.

### 3. Spatial travel between locations

Local maps can provide physical route exits such as roads, gates, mountain passes, bridges, docks, cave passages, and trailheads.

- A physical exit represents a connection in the authoritative world-location graph; the graph and map must not disagree about which destination is reachable.
- Reaching and using an exit transitions to the connected destination's separate local map. This is an area transition, not a seamless traversal of all terrain between the two locations.
- Some routes may pass through intermediate world locations. Those locations are real places that can be discovered and explored, not merely decorative sections of a loading screen.
- Routes to ungenerated frontier regions can be represented as stable frontier exits. Using one creates the destination region and connects it to the already established world.
- A route must not become a one-way dead end by accident. Intentional one-way transitions must be explicit; otherwise the graph connection and its physical exits should be reciprocal.
- Map exits should use stable route/destination identities rather than depending on arbitrary tile coordinates or display names alone.

Walking to a physical exit should be the natural way to discover new routes, approach dangerous or authored travel situations, and explore places along a journey.

#### Macro-route entry geometry

For a geography-backed location, a new local-map route exit is derived from the first or last segment of its persisted macro route path. That segment is intersected with the location's aspect-ratio-aware rectangular footprint, producing a compass side and normalized position along that side. A matching authored exit-side preference remains an intentional override. If legacy route geometry cannot be projected, the existing deterministic compass-side fallback is used. Established passage positions are never moved during reconciliation.

When an exact persisted river-bank pair falls inside the location footprint, its midpoint is projected into the local tile grid and used to prioritize the nearest feasible local ford/bridge span on that connected river component. Other river components retain the deterministic fallback. This does not create a crossing when the relevant river span cannot be resolved inside the local map.

On arrival, the destination map uses the matching reciprocal passage when one exists. For a one-way route without a reciprocal exit, a newly generated map prepares a corridor from the projected inbound edge to its entry; the corridor may clear non-water terrain but cannot cut through water or closed doors. An established map is never modified to accommodate an arrival: it uses an already walkable inbound path when available and otherwise retains its normal entry position.

A local passage corridor must respect the map's actual water. On maps containing water, a bounded deterministic path search can route through land and already established fords/bridges, and may clear non-water blocking terrain. It never turns a water tile into ordinary floor. If the required physical connection is absent, the passage is not added; route topology must not be made to look traversable by drawing a corridor through a river or lake.

#### Lake ferry transitions

A route that crosses an inland lake should expose a physical ferry landing at the route passage in the current location. The player boards there, enters a distinct crossing scene, and arrives at the opposite shore before the connected destination location loads. Treat this as a short authored-feeling cutscene rather than a second explorable map or a seamless global-water simulation. When a route crosses multiple lakes, present the crossings in travel order.

The crossing scene consumes the exact persisted lake identity and shore pair. It must not invent a dock in an endpoint local map when the macro crossing lies elsewhere, and it must not fabricate shore positions when geography cannot resolve both banks. Provisional colored shapes are acceptable until dedicated landing, boat, and water artwork exists. The sequence is transient presentation; world-route identity and travel remain authoritative. Known-route fast travel can continue to skip the local cutscene.

#### Terrain-aware physical route journeys

Using a geography-backed physical route begins with a brief, transient panorama derived from the persisted macro path in the direction travelled. A bounded set of up to 16 evenly spaced samples distinguishes broad water, coast, desert, forest, tundra, grassland, valley, and mountain environments using colored placeholder shapes. It gives the player a readable impression of the landscape between local areas without creating a seamless global map or a second travel simulation. Any resolved ford, bridge, or ferry crossing scene follows the panorama and continues to use its exact persisted crossing geometry. Known-route fast travel skips these presentation scenes.

### 4. Keep fast travel alongside spatial travel

The design retains fast travel as a convenience, rather than forcing players to physically repeat every journey.

- Fast travel uses known, established routes. It cannot reveal or bypass an unknown frontier connection.
- By default, fast travel should be available for routes the character has discovered, provided the character is not in active combat, a blocking encounter, or another state that requires direct play.
- Fast travel consumes appropriate world time and invokes the route-level travel/event rules. It must not silently pause the world's consequences just because the player skipped the local map.
- Fast travel may skip intermediate locations only when those locations and the route are already known. Unknown or designated significant route segments can require spatial travel.
- Specific routes may disable fast travel when a quest, encounter, authored sequence, or gameplay rule depends on travelling through them directly.
- The normal travel interface should communicate when direct spatial travel is required and why fast travel is unavailable.

The current implementation uses the persisted route plan as a normalized travel-cost estimate. One hundred cost units represent one ordinary 32-sample route-grid step and advance two world-time points (four in-game hours); diagonal steps cost 141 units. The estimate separates polyline distance from the planner's existing elevation/ridge cost, then samples up to 16 route positions for biome difficulty: coast +10%, forest/taiga +15%, desert +20%, tundra +25%, and mountain/alpine +35%; grassland, valleys, and water samples add no biome surcharge. Each mountain pass or ford adds 50 cost units, a ferry adds 100, and a bridge adds none. Routes without a usable planned geography retain a four-hour minimum. Fast travel chooses the least estimated-time path through discovered, permitted routes rather than simply the fewest hops, and shows the estimate on known World Map destinations.

These are relative prototype units, not metres or kilometres. Exact physical scale, roads/trails and their condition, weather, encumbrance, character capability, and further time tuning remain future work; add those modifiers only when their authoritative systems exist.

### 5. On-demand regional expansion

The regional coordinate model enables broad expansion without generating the whole world in advance.

- Use stable signed coordinates for regions relative to the world's origin.
- Derive untouched region characteristics from the world seed, region coordinates, and an explicit generation-ruleset version. Region generation should not depend on the order in which other regions were visited.
- Generate a frontier destination only when it is actually reached or otherwise deliberately created by authored content.
- Do not recursively generate every neighboring region when one region is created.
- Each new region should have enough coherent structure to connect into the world graph and offer valid locations/routes before it is presented as an explorable destination.
- Existing region coordinates, generated locations, graph edges, authored anchors, and established local maps are persistent world state; they must not be overwritten by regeneration.
- Separate generation keys from runtime numeric entity IDs. Random choices should derive from stable keys, not from assumptions about the order in which global IDs were allocated.

The frontier materialization implementation follows this contract: opening a local map may present pending cardinal frontier passages, but the invitation has no world destination or route yet. Physically crossing the edge tile materializes one adjacent region (when absent), one destination location, and the connecting route. The destination anchor is selected deterministically near the shared edge and accepted only when the existing bounded overland planner finds a valid land path. The pending map passage is converted in place to the authoritative route, retaining its local ID and edge position. Reaching the frontier a second time resolves to the same persisted records, and no neighboring regions are recursively generated. Existing local maps remain authoritative. This stage does not yet generate richer frontier settlement content or detailed local connection-point geometry.

“Effectively unbounded” means the design supports continued expansion within practical coordinate, storage, and performance limits. It is not a requirement to simulate an infinite world or generate the entire surrounding world.

### 6. Persistence and inheritance

The world topology and world-persistent discoveries survive character death.

World-persistent state includes generated region/location identities, established travel connections, surveyed broad regional geography, physically discovered route passages, important local-map changes, and meaningful discoveries. Visiting a location surveys its broad region; exact local terrain, points of interest, and route passages are revealed only by physical exploration. Character-specific exploration session state—such as the dead character's exact position or temporary activity—does not automatically transfer to the next character.

A successor should be able to revisit locations and routes and encounter the persistent consequences of prior lives. Existing save files and established worlds should retain their current locations, exits, history, and local-map data through conservative migration.

**Legacy-world embedding decision (20 November 2026):** existing worlds must be brought into the coordinate-backed topology through a deterministic, one-time compatibility embedding. They will not remain on a separate topology-only path. The embedding must derive placements from the saved region/location identities and graph structure, use stable ID-based tie-breaking, and persist the result with migration provenance. It must preserve all existing runtime IDs, `next_id`, graph edges, world history, and saved local maps. This is a compatibility placement, not a claim that the generated coordinates recover the world's original physical geography. New terrain/geography synthesized around those placements must be explicitly understood as a compatibility layer and must fit around established routes and local maps rather than relocating them. Worlds without generation metadata must also receive a deterministic persisted compatibility seed if the geography layer requires one; that seed must be derived from stable saved data, not display names or mutable content.

## Existing route records and persistence

The route-record and save-compatibility details below describe the current graph-backed implementation and data that may remain useful during migration. They do not restore local-map boundaries as the target spatial architecture.

Persistent world connectivity is represented by first-class route records. `World.routes` is the sole saved authority for travel topology; each route has a stable string ID, two location endpoints stored in canonical numeric-ID order, and an explicit direction (`Bidirectional`, `AtoB`, or `BtoA`). Distinct route IDs may connect the same pair of locations. Route identity is independent of display names, local-map positions, and presentation order.

`Location.exits` is now a derived in-memory compatibility view only. It is rebuilt from route records after load and is omitted from new saves. Gameplay travel and known-route pathfinding consult route records directly. A physical `MapExit` carries the identity of the route it represents; entering a passage validates that exact route rather than merely checking that some connection exists between the same endpoints.

### Legacy save migration

Save format v5 migrates pre-route location adjacency deterministically. The migration normalizes each endpoint pair, derives a route ID as `route.compat.legacy.{lower_id}.{higher_id}`, and preserves whether the old adjacency was bidirectional or one-way. It does not allocate entity IDs or change `World.next_id`.

Existing local-map passages are assigned the first matching route ID in stable lexical order without changing their passage ID or grid position. When additional routes exist between the same locations, reconciliation appends distinct passages. Reconciliation never clears established exits or regenerates saved map geometry; repeated reconciliation is idempotent.

Route records establish identity and graph connectivity and now persist a deterministic terrain-aware path between their endpoint anchors. The bounded A* planner samples the shared macro lattice at 32-sample intervals, avoids ocean terrain, and treats elevation and mountain-ridge strength as soft costs. Each route stores its planning status, canonical endpoint-A-to-endpoint-B path, total cost, broad profile, and detected crossings. A confirmed river crossing is recorded only when a route segment intersects both banks of the deterministic local channel geometry; the record retains the river identity, relative width/flow, and Q16 bank-entry/exit positions. Inland-lake crossings retain the stable generated lake ID and, when the path enters and exits over dry land, exact Q16 shore-entry/shore-exit positions; the crossing coordinate is the rounded shore-pair midpoint. Narrower rivers require a ford and wider rivers require a bridge; lakes require a ferry; unresolved river estimates require survey; mountain-ridge crossings are identified as pass candidates. These remain route-level infrastructure requirements, not proof that the corresponding crossing has been constructed or is available.

Persistent infrastructure is stored separately in `World.route_infrastructure`. Each record has a stable ID, an authoritative route ID, a semantic kind (road, trail, ford, bridge, ferry, or mountain pass), and an optional crossing index into that route's canonical A-to-B crossing list. Route topology and geography remain authoritative; infrastructure records do not create or connect locations.

Construction, condition, access, and ownership are independent dimensions. Construction is natural, planned, under construction, or built. Condition is operational, degraded, closed, or destroyed. Access is public, permission-required, or private. Ownership is optional and, when present, references a stable external owner identity (faction, settlement, character, or organization); an unowned feature can be built and operational. Ownership alone does not grant access. Roads, bridges, and ferry services require built construction state; trails, fords, and mountain passes may be natural. Operational and degraded public infrastructure is currently usable; planned, unfinished, closed, destroyed, permission-required, and private infrastructure is not. Degraded infrastructure remains passable for now; its future travel penalty belongs with the travel-cost system.

A route that requires a bridge or ferry must have a matching, explicitly built, publicly available infrastructure record at the corresponding crossing index. A natural ford or mountain pass can remain traversable without a construction record. Legacy combined river-crossing records retain their established behavior. Older saves default to an empty infrastructure registry; therefore, existing routes whose persisted geography requires a bridge or ferry are now unavailable until matching infrastructure is explicitly supplied. This is intentional: old route requirements and placeholder visuals are not evidence that a structure or service was built. Optional road/trail records can describe route condition and access; an absent record does not claim that a route is a maintained road or trail. The same world-level availability check is used by physical passage travel, passage labels, World Map reachability, and known-route fast travel. Placeholder local crossing spans and renderer artwork are not evidence that a bridge or ferry has been built.

New geography-backed outdoor maps project river channels into local tiles and place deterministic walkable ford/bridge-shaped spans where the bank geometry permits. These spans are provisional local geometry and do not independently establish a built bridge. Resolved inland-lake crossings expose a ferry landing and transient boarding/crossing/landing sequence only when the route has an available ferry record. The ferry scene still uses colored placeholders rather than authored docks or full boat animation.

The persistent record and travel-enforcement foundation is implemented; the player-facing lifecycle is deliberately deferred to v0.55.x. The following are not implemented:

- **Construction:** contextual, in-world work that moves eligible infrastructure through planned, under-construction, and built states. Construction must validate the site and route/crossing requirement, account for worker capability and time where appropriate, and apply costs only when the work is committed.
- **Materials and costs:** consume resources through the shared inventory, storage, and resource representations. Do not introduce infrastructure-only material strings, an independent stockpile format, or hard-coded item-name checks. The resource model must support quantities, ownership/location of stock, and atomic cost deduction.
- **Maintenance and repair:** use the same resource and work foundations to restore degraded, closed, or destroyed infrastructure. Degradation must have a defined cause and progression before routine maintenance is simulated; avoid a maintenance chore loop without meaningful world consequences.
- **Ownership transfer:** change the optional owner reference through an explicit agreement, purchase, grant, succession, or other supported authority. Ownership remains independent of construction, condition, and access; being built or operational never implies that a player or faction owns it.
- **Permissions:** resolve permission-required/private access against structured relationships, agreements, faction/settlement authority, and relevant organizational rules. Ownership alone does not automatically grant public access or authorize every actor; unowned public infrastructure remains valid.

Until permission resolution exists, permission-required and private infrastructure remains unavailable rather than implicitly granting access. The v0.55.x work must integrate with the shared resource/inventory and livelihood foundations described in [Integrated Livelihoods, Preparation, and Tactical Command](livelihoods-preparation-and-command.md), and the relationship/authority foundations described in [Social Influence, Recruitment, Assignments, and Organizations](social-influence-and-organizations.md). This is a deferred gameplay integration, not missing route topology or a reason to weaken the current availability checks.

New local-map passages inherit the route profile and prefer the compass side indicated by the planned macro path. Existing passage positions, IDs, and saved map geometry are never relocated during reconciliation. The direct-corridor assessment remains available as a lightweight diagnostic, but route creation uses the overland A* planner, which blocks ocean terrain and treats elevation and mountain ridges as soft costs. Underground cave routes are handled separately through the generated cave network: deterministic surface entrances, reciprocal chamber passages, and adjacent-stratum shafts materialize or reuse persistent cave-chamber locations and bidirectional routes. Using a cave connection upgrades the same reachable interior map transition in place; older maps are augmented on entry without discarding established map state. Infrastructure record semantics and route availability enforcement are implemented. Player-facing construction, resource costs, maintenance/repair, ownership transfer, and permission resolution are deferred to v0.55.x and must build on the shared livelihood and social systems rather than creating parallel infrastructure-specific economies or authorization rules. Terrain-aware travel-time estimates, active local-world time progression, and authored compass-edge/Q16 local-map passage anchors are implemented. Established passage identities and positions remain authoritative during reconciliation. Route discovery is world-persistent: a local route becomes known when its passage tile is revealed, and known-route fast travel may use only discovered routes between visited locations. Frontier materialization is implemented as a deterministic, on-demand route-graph expansion and does not generate a terrain world-map chunk or populate a full settlement simulation.

## System boundaries

The responsibilities are deliberately separated:

- **World topology** owns region identity, location identity, and authoritative travel connections.
- **Local-map generation** owns map geometry and local points of interest for one location.
- **Travel** owns route discovery, transition rules, fast-travel eligibility, elapsed time, and travel-level events.
- **Content generation** populates regions and locations with inhabitants, resources, discoveries, and opportunities. It is designed separately.
- **World simulation** determines which supported entities and processes change over time; a large world does not imply that every entity runs a continuous simulation.
- **Persistence/inheritance** keeps established world changes and separates them from character-specific state.
- **Presentation/input** exposes contextual spatial interactions, physical exits, and fast travel without making Bevy presentation code authoritative for gameplay rules.

## Architectural constraints

- Extend the existing world/location graph and renderer-neutral spatial model rather than creating an independent parallel travel system.
- Keep ordinary world interactions contextual within spatial gameplay; use dedicated menus/screens for deliberate character and system activities.
- Use explicit route/destination identities and validate consistency between world-graph connections and local-map exits.
- Keep local-map generation deterministic where practical and preserve maps after creation.
- Do not require detailed simulation of distant regions merely because they exist.
- Introduce the capability incrementally with focused tests and safe save migrations.
- Spatial gameplay is the primary player-facing context; this document describes world topology and travel rather than a separate Explore-entry flow.

## Implementation sequence

1. **Topology specification and compatibility audit:** define region coordinates, stable generation keys, graph connections, and how existing worlds/saves are represented.
2. **Location-local spatial areas:** define and generate suitable local-map profiles for settlements, wilderness, ruins, and other location types, with lazy creation and persistence.
3. **Map exits and graph-linked transitions:** let the player reach and use physical exits that transition to the correct connected location, with reciprocal connections and persistence.
4. **Frontier region expansion:** create a region on demand through a frontier route, connect it into the world, and verify repeat visits do not reroll it.
5. **Known-route fast travel:** retain convenient travel while enforcing time, discovery, encounter, and authored-route rules.
6. **Persistence/inheritance integration:** preserve geography, routes, and local discoveries across saves and subsequent characters.
7. **Incremental content and simulation integration:** add meaningful generated opportunities and route-level consequences through their own designs.

Each stage should be separately testable. The sequence does not require every stage to ship at once.

## Acceptance criteria for the eventual system

- Entering a world location loads its corresponding spatial area; re-entry restores the established map and its persistent changes.
- Ordinary interactions with nearby NPCs and world targets are discovered contextually in spatial gameplay; dedicated character/system activities remain in their appropriate menus or screens.
- Physical map exits correspond to valid graph connections and transition to the correct destination.
- Connected locations and intermediate route locations can be explored independently without a seamless global terrain map.
- A frontier route can create a new region on demand; revisiting that route leads to the same established destination.
- Generation of a region is repeatable from stable world/region inputs regardless of exploration order, while already-persisted changes take precedence over the generator.
- Fast travel uses known routes, advances world time appropriately, and respects active encounter and authored-route restrictions.
- Existing worlds, authored starting locations, routes, local maps, and save files remain valid after migration.
- The system works through the shared gameplay model and can be used by supported frontends without duplicating authoritative world/travel logic.

## Additional geography requirements recorded during issue review

The intended regional/world map is a geography-informed route graph, not a generic illustrated background. The world data must describe a coherent landscape first; map presentation is then derived from that authoritative data.

### World-generation requirements

- **One continuous macro-geography:** regions are named/managed areas within a shared world space, not independently generated islands or unrelated maps. Terrain and large-scale features must remain coherent across region boundaries.
- **Stable global geography:** use the world seed, stable global coordinates, and an explicit generation-ruleset version to derive terrain fields. Adjacent regions must sample compatible values and features at their shared boundaries, regardless of generation order.
- **Meaningful physical features:** represent enough macro-scale data—such as elevation, biome/climate, watersheds, rivers, coastlines, and major terrain barriers—to make placement and travel routes plausible. This does not require simulating every distant tile continuously.
- **Locations anchored to the landscape:** generated and authored locations have stable geographical placement/footprints and environmental requirements. Their local spatial maps must fit their surrounding macro-geography rather than being unrelated themed scenes.
- **Physically plausible connections:** the authoritative location graph remains the source of travel connectivity, but its edges must correspond to physically possible routes through the shared landscape (roads, trails, passes, bridges, fords, docks, cave passages, and so on). Local-map exits must agree with those connections.
- **Authored/procedural compatibility:** authored locations can specify placement constraints, terrain/biome requirements, footprints, and connection points. Procedural placement must respect them and join them into the same continuous landscape.
- **Deterministic expansion and persistence:** region generation is independent of exploration order. Existing coordinates, generated geography, authored anchors, local maps, and established routes remain stable when frontier regions are created or rules evolve.
- **Conservative migration:** old worlds without geography metadata retain their existing region/location identities and graph. Migration must assign a stable compatible representation without arbitrarily rearranging or invalidating established content.
- **Derived map presentation:** the eventual illustrated world/region map is generated from the actual terrain, location visuals, and route data. It must not invent a separate generic landscape or maintain its own competing geography.

Mountain ridge strength is exposed as a soft route-corridor resistance signal, not an absolute impassability flag. Route placement should prefer weaker corridors through a ridge belt where practical; these low-resistance crossings are candidates for mountain passes. The actual route type (trail, road, engineered pass, or another authored connection) determines what infrastructure or local-map passage is required. Water remains a separate crossing constraint: oceans, lakes, confirmed rivers, and unresolved river estimates must retain their distinct classifications. A route must not silently treat a water feature or an inconclusive river estimate as ordinary dry land. Underground cave geography is sampled independently on negative strata. Chamber nodes expose stable global identities and reciprocal passage links to neighboring chambers; a physical cave route may use only a passage represented by that connected network. Separate strata are not implicitly connected vertically: only explicit deterministic entrance/shaft links between adjacent layers are traversable; matching horizontal coordinates alone never imply a connection.

### Selected macro-geography coordinate contract (current technical partition)

The initial macro-geography implementation uses a hierarchical signed coordinate model:

- The current implementation assigns one fixed **256 × 256 macro-sample chunk** to each `RegionCoordinate`. This is a technical generation/indexing partition, not the approved definition of a natural geographical region.
- `RegionCoordinate` identifies a chunk in signed technical coordinates. The origin is `(0, 0)`; negative coordinates support expansion in every direction. Its `stratum` is zero at the surface and negative for underground layers. The target natural-region identity and its variable boundary must be modeled separately.
- `MacroCoordinate` identifies a sample in one shared global lattice and carries the same stratum index. Conversion uses Euclidean division/remainder so negative coordinates partition consistently; separate underground networks can occupy independently addressable strata while sharing horizontal coordinates.
- A region-local sample `(x, y)` maps to global sample `(region.x * 256 + x, region.y * 256 + y)`, with checked arithmetic and local indices in `0..256`.
- Coordinate-derived sample seeds depend only on world seed, geography ruleset version, and signed global coordinate including stratum. Generation order, runtime entity IDs, and display names are excluded.
- Geography ruleset version `1` identifies the original coordinate and elevation sampling contract; ruleset `2` adds deterministic mountain uplift while preserving the ruleset 1 elevation field for existing worlds pinned to it. Legacy saves default to ruleset `0` and unassigned region coordinates until the explicit compatibility embedding migration.

The coordinate foundation has since been extended with deterministic elevation, climate and biomes, shorelines, hierarchical watersheds, river-channel estimates, closed-basin lakes, surface-water connectivity, mountain ranges, underground cave generation, and geography-backed location anchors/footprints. Persistent cave-chamber routes and reachable local-map transitions are implemented separately from the overland planner. More detailed underground geology and a geography-backed World Map presentation remain future work. Route-infrastructure records and availability enforcement are implemented; player-facing construction, resource costs, maintenance/repair, ownership transfer, and permission resolution are deferred to v0.55.x. Region coordinates are gameplay data, not World Map presentation positions. Macro samples are also distinct from local-map tiles; no fixed conversion between those resolutions is implied.

### Architectural boundary in the current implementation

The current implementation assigns region/location identity and route edges through the world topology model. Macro-geography owns the continuous terrain model; geography-aware location placement and footprints build on that foundation. Current local-map generation derives playable local environments from those anchors. This is a transitional implementation contract. The target architecture replaces per-location map transitions with continuous 3D spatial traversal and streamed chunks. Presentation remains non-authoritative.

The interim graph-style World Map must not introduce geographical coordinates or persist its temporary graph-layout positions. It consumes discovered route identities and region/location identities. Surveyed regions expose only a bounded broad-terrain summary derived from macro-geography; exact terrain and landmarks remain hidden until local exploration. The graph can later be replaced by a geography-backed presentation without changing gameplay travel rules.
