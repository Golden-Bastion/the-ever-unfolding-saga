# World Map

The World Map is the complete geography-first atlas of the current world or selected region. It is opened from the spatial pause menu and represents the generated landscape independently of the active character's exploration state. Fast travel remains a separate gameplay action and continues to obey character knowledge, visited-location, route-discovery, and route-direction rules.

> **Companion design:** the player-facing Exploration Map/minimap is a separate fogged view derived from the same geography. Its fog must not affect the World Map. The intended separation and visual direction are defined in [World Map and Exploration Map](../design/world-map-and-exploration-map.md).

## Geography-backed presentation

The World Map samples the deterministic macro-geography fields directly to build a bounded terrain texture. Each texture sample uses the world's persisted geography seed and ruleset to derive surface elevation, biome, mountain-barrier shading, ocean, lake, river, and unresolved-river colours. The texture is a presentation cache; it does not create or persist geography. Its surface-region bounds come from the world's generated surface regions, not from survey or discovery records.

The renderer projects persisted location anchors and authoritative surface-route geometry into the same cartographic canvas. All ordinary surface locations and all actual surface route records are included, independent of whether the current character has visited a location or physically discovered a route passage. Parallel routes retain their stable route IDs and remain distinct. A route without a planned macro path is shown as a restrained dashed endpoint connection; that fallback is visual context, not proof of a traversable physical corridor.

Unvisited ordinary locations appear as unlabelled map markers. The marker does not expose the location name, danger state, description, services, or other character-facing details. Visited or otherwise character-known locations may display their name and supported details. A tracked quest destination may also be labelled because the objective is already known to that character. These presentation rules do not grant dialogue knowledge, reveal hidden gameplay discoveries, authorize travel, or change route reachability.

The map's initial camera scale remains a separate default from its Fit command. Zoom and pan are presentation state. The World Map lives in its own top-level gameplay-menu overlay root, separate from the disposable spatial scene root, so ordinary spatial dirty refreshes do not recreate its viewport or canvas. Navigation to another dedicated screen hides the overlay without discarding it; returning to spatial exploration restores the same live camera. The toolbar's Reset action returns to the default baseline, while Fit frames the complete canvas. Closing the map ends the overlay and camera session.

The World Map deliberately does not apply exploration fog. World.surveyed_region_ids, World.discovered_route_ids, and local revealed-tile state continue to govern gameplay knowledge and fast travel, not ordinary cartographic visibility. The current-region overview above the canvas remains a separate broad survey summary.

Known limitations of this implementation:

- The geography texture is bounded to 192 × 192 samples. The entire selected surface extent is baked at that resolution; pan/zoom transforms the existing texture and does not yet request higher-detail terrain at closer zoom levels.
- There is not yet a distance/scale legend or a dedicated underground map layer. When the current location is underground, the screen temporarily uses the same-stratum graph fallback; underground topology is excluded from the surface terrain texture and remains a separate presentation task.
- Surface terrain, water, elevation, and biome are represented by a restrained procedural colour treatment rather than final authored cartographic artwork.
- Deliberately secret content needs an explicit authoring/visibility contract before it can be represented as an ordinary persistent location. The current Location model has no dedicated secret-visibility field; secret discoveries and gameplay knowledge must remain in their existing systems rather than being inferred from map visibility.

## Compatibility fallback: topological route graph

When one or more surface locations lack a persisted macro-geography anchor (for example, a legacy save before geography embedding is complete), the screen uses the automatically arranged route graph instead of silently omitting locations. The graph is a compatibility layout, not a geographical projection. It includes the available ordinary location and route records and preserves the same separation between cartographic representation and character travel permissions.

- The current location is always visible and marked as the current position.
- Visited and character-known locations may display their labels. Unvisited ordinary locations remain unlabelled markers.
- All authoritative surface World.routes records are represented, retaining stable route IDs, canonical endpoints, and explicit one-way or bidirectional direction. Location.exits remains only a transient adjacency projection and is not saved.
- Node positions in this fallback are temporary graph layout, not geographical distance, direction, terrain, or scale.
- The current region and current location are shown explicitly above the graph.
- Locations with established local maps are previously visited places. These are the only destinations eligible for fast travel.
- The map marks a visited destination as fast-travelable only when a least-estimated-time directed path exists from the current location using physically discovered routes that permit travel in that direction and whose intermediate locations have also been visited. Route estimates include normalized distance, persisted elevation/ridge cost, bounded biome difficulty, and explicit crossing delays.
- Fast travel executes the normal travel action for every route hop. Each hop advances the world clock by that route's estimated duration, increments the turn, records history, synchronizes quests, and runs arrival events. Known destinations display the total estimated journey duration in two-hour world-time units.
- A death, active threat, or consequential arrival event interrupts a multi-hop journey at that stop. The player resumes ordinary spatial play there; fast travel never skips over an encounter or event.
- Visible but unvisited locations cannot be selected for fast travel. They must be reached through ordinary movement and physical passages in spatial gameplay.
- Choosing a fast-travelable map node is the fast-travel action; there is no separate destination-only Travel screen.
- Physical passage use remains the normal travel path inside spatial gameplay. It validates the passage's exact route ID and direction before entering the destination's local map; it does not invoke fast travel.

## Tracked quest destination marker

Quest tracking is explicitly selected from Character Hub → Quests. A character can track one offered, incomplete quest at a time. The quest title, description, objective list, and progress remain in the Character Hub; the spatial exploration HUD does not display a persistent quest panel.

The map resolves the first incomplete objective for the tracked quest and marks its destination with a small brass indicator on the corresponding location node:

- `VisitLocation` resolves by the objective's exact location name, with a numeric location-ID fallback for legacy objectives.
- `DiscoverEvidence` resolves the stable evidence ID through authored spatial discoveries, then finds the world location containing that discovery.
- `AcquireItem` and `DefeatEnemy` use the quest's explicitly assigned target location.

The marker advances when the current objective becomes complete. If the objective has no incomplete step or its destination cannot be resolved, no marker is shown. All ordinary locations are already present in the cartographic view. Tracking adds the brass objective marker and permits the known objective destination to be labelled, but does not mark the location as visited, invent route connections, or make it eligible for fast travel. Existing route records and visited-route rules remain authoritative.

The current region can also show a separate broad terrain survey derived from a bounded sample of its deterministic macro-geography. It reports broad biome/landscape categories (for example forest, desert, highlands, or mountain ridges) as world-persistent character knowledge. This summary does not gate or replace the full procedural terrain shown on the World Map.

Visibility and visit eligibility primarily use `World.spatial_areas`: creating or entering a persistent spatial area records a durable visit. For saves created before that persistence existed, the map also recognizes retained travel-history entries written by the active character or a recorded predecessor in the same inheritance line. This compatibility fallback can only recover visits still present in the bounded history; once an old travel entry has been trimmed, it cannot reconstruct that visit. New visits continue to be recorded through persistent spatial areas. For new games, local map exploration reveals route knowledge only when the exit tile enters the existing revealed-tile area. The route is then retained in `World.discovered_route_ids`; fast travel uses only those known routes. A one-time migration preserves the previous frontier visibility and fast-travel behavior for existing saves.

## Presentation-only layout contract

Both presentations compute their layout fresh when the map is rendered, and neither persists it. The geography-backed map projects every anchored ordinary surface location and actual surface-route geometry into a bounded pixel space chosen to fit the selected surface extent, including generated surface-region bounds, route paths, padding, and minimum/maximum texture dimensions. The graph fallback instead places nodes in columns by breadth-first graph distance from the current location, ordered deterministically by region name and stable location ID. The resulting pixel positions exist only in the presentation layer in both cases.

The world model must not receive temporary x/y coordinates, route bends, visual grouping offsets, map zoom, baked texture pixels, or other renderer-specific layout state. The renderer consumes stable location and route identities, surface-region coordinates, character-known label state, fast-travel eligibility, persisted geography anchors, and persisted route geometry; it must never make a displayed line or texture authoritative for travel, reachability, or discovery.

This boundary allows either presentation layout to be discarded or replaced without migrating saves or changing the authoritative travel model.

The map is presented inside a clipped two-dimensional viewport. Pan and zoom are transient presentation state held by the Bevy viewport controller; they are not written to campaign data or saves. Map destination buttons are canvas-positioned controls, not members of the shared vertically stacked menu-action group; the group organizer must leave absolute-positioned controls under their owning canvas. Previously visited fast-travel destinations use the map's warm accent treatment at rest and retain hover, pressed, and selected feedback. Opening the map starts at the base zoom centered on the current location. **Fit** frames the complete currently displayed cartographic canvas, and **Reset** restores the opening view. Android supports one-finger drag-to-pan and two-finger pinch-to-zoom. Desktop supports pointer drag-to-pan and mouse-wheel zoom centered on the cursor. Destination nodes use release-based manual activation: a press must begin on a destination and finish as a tap over that same node. Dragging or pinching cancels destination activation, even when the gesture ends over the original node. The toolbar and surrounding map information stay outside the transformed canvas so they remain at normal UI scale. The viewport controller retains zoom and pan while the spatial overlay tree is temporarily replaced, then resets the camera only when the World Map closes. When the viewport changes size, pan bounds and the reset position are recalculated without changing the map data or world state.

## Final geography boundary

The World Map now renders complete procedural surface cartography from the same coherent geography, location placement, and route data described in [World Topology, Local Exploration, and Hybrid Travel](../design/world-topology-and-travel.md). It is independent of exploration fog; fast-travel eligibility and personal knowledge remain separate. The map-scale projection, bounded texture, terrain sampling, pan, and zoom live entirely in presentation. Remaining work includes zoom-level detail, a distance/scale legend, a dedicated underground presentation, and the separate fogged Exploration Map/minimap; these are tracked in the root [roadmap](../../ROADMAP.md).

## Replacement strategy

Keep the current division between:

1. **World data:** stable region/location identities, local-map persistence, persisted geography anchors and route planning geometry, and authoritative route records with stable IDs and explicit direction.
2. **World-map view:** a renderer-neutral summary of ordinary surface locations (with their geography anchors), generated surface-region bounds, route endpoints and paths, character-known label state, exploration state, and fast-travel eligibility. Surface-region bounds define generated geography coverage, not a survey allowlist.
3. **Presentation:** the baked geography texture, location-marker and route-line placement, graph layout, visual states, and controls — all transient, all recomputed on render.
4. **Travel:** ordinary movement and physical-passage transitions remain authoritative in spatial gameplay; fast travel finds a path through previously visited locations and invokes the normal travel action for each hop.

Both presentations share the same screen entry point, stable route/location identities, fast-travel eligibility, and travel action. Do not migrate either presentation's pixel positions, baked texture, or layout state into world saves.


An empty fast-travel destination list does not add a separate explanatory notice to the map. The graph and its Back action remain visible, avoiding a redundant empty-state message while preserving navigation.
