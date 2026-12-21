# World Map

The World Map is the focused surface for understanding the current region, current location, previously visited places, and established travel connections. It is opened from the spatial pause menu. It provides fast travel between known locations without replacing ordinary physical exploration or creating a second travel ruleset.

> **Design target:** this file records the current discovery-limited implementation. The intended product separates a complete cartographic World Map from a fogged player-facing Exploration Map; see [World Map and Exploration Map](../design/world-map-and-exploration-map.md). The current visibility rules below are implementation facts, not the final design.

## Geography-backed presentation

The map is now a geography-backed presentation rather than a generic diagram. It projects persisted location anchors and discovered route geometry into a bounded canvas, and builds the backdrop from the existing bounded broad-terrain summary for each surveyed visible surface region. Each region is represented by its dominant summary category; the renderer does not resample detailed terrain, climate, or hydrology across the region. This keeps map information within the existing survey contract rather than turning a survey into full-resolution cartographic knowledge.

Discovery boundaries are enforced at the data layer: `game::world_map::build_view` exposes a region summary only for regions that are both surveyed (`World.is_region_surveyed`) and contain a currently visible node. The summary is the same bounded regional overview already used by gameplay. Other regions remain undifferentiated fog. A route's persisted path and crossings are drawn only when that specific stable route ID is discovered and its planning status is `Planned`; undiscovered routes never contribute to the picture.

Known limitations of this first pass:

- Surveyed regions currently use one dominant broad-terrain category, not a detailed distribution or vector shoreline. Zoom is the existing transient pan/zoom scale, not a level-of-detail system that reveals additional information as you zoom in.
- Underground locations are placed at their shared horizontal coordinate as plain markers with no cave-topology backdrop; this screen remains a surface map.
- A discovered route with no persisted planned path (geography planning failed or has not run) renders as a straight, visually muted line between its two endpoint anchors so the connection remains legible.
- Water bodies and mountain ranges are not rendered as detailed local shapes: the map displays only the broad categories already disclosed by the regional survey. Dedicated underground presentation is also outstanding.

## Fallback: topological route graph

When any currently visible location lacks a resolved macro-geography anchor (for example, a legacy save before geography embedding has run), the map falls back to the original automatically arranged route diagram described below, with the same broad terrain summary for surveyed regions. This keeps the screen usable even when geography data is incomplete, and nothing about discovery, fast travel, or route identity differs between the two presentations.

- The current location is always visible and marked as the current position.
- Locations with established persistent spatial areas are shown as explored.
- A route and its destination appear only after the corresponding local passage tile has been physically uncovered. Merely visiting a location does not reveal every exit or the locations beyond them.
- Connections are derived from authoritative `World.routes` records and filtered through persistent route-discovery state. Each displayed route retains its stable route ID, two canonical location endpoints, and explicit bidirectional or one-way direction; separate route records remain separate even when they connect the same pair of locations. `Location.exits` is only a transient adjacency projection and is not saved.
- Node positions are a temporary graph layout, not geographical distance, direction, terrain, or scale; unrelated unvisited locations remain hidden.
- The current region and current location are shown explicitly above the graph. Region names are also attached to their location nodes.
- Locations with established local maps are previously visited places. These are the only destinations eligible for fast travel.
- The map marks a visited destination as fast-travelable only when a least-estimated-time directed path exists from the current location using physically discovered routes that permit travel in that direction and whose intermediate locations have also been visited. Route estimates include normalized distance, persisted elevation/ridge cost, bounded biome difficulty, and explicit crossing delays.
- Fast travel executes the normal travel action for every route hop. Each hop advances the world clock by that route's estimated duration, increments the turn, records history, synchronizes quests, and runs arrival events. Known destinations display the total estimated journey duration in two-hour world-time units.
- A death, active threat, or consequential arrival event interrupts a multi-hop journey at that stop. The player resumes ordinary spatial play there; fast travel never skips over an encounter or event.
- Visible but unvisited frontier locations cannot be selected for fast travel. They must be reached through ordinary movement and physical passages in spatial gameplay.
- Choosing a fast-travelable map node is the fast-travel action; there is no separate destination-only Travel screen.
- Physical passage use remains the normal travel path inside spatial gameplay. It validates the passage's exact route ID and direction before entering the destination's local map; it does not invoke fast travel.

## Tracked quest destination marker

Quest tracking is explicitly selected from Character Hub → Quests. A character can track one offered, incomplete quest at a time. The quest title, description, objective list, and progress remain in the Character Hub; the spatial exploration HUD does not display a persistent quest panel.

The map resolves the first incomplete objective for the tracked quest and marks its destination with a small brass indicator on the corresponding location node:

- `VisitLocation` resolves by the objective's exact location name, with a numeric location-ID fallback for legacy objectives.
- `DiscoverEvidence` resolves the stable evidence ID through authored spatial discoveries, then finds the world location containing that discovery.
- `AcquireItem` and `DefeatEnemy` use the quest's explicitly assigned target location.

The marker advances when the current objective becomes complete. If the objective has no incomplete step or its destination cannot be resolved, no marker is shown. A known tracked destination may be added as a visible map node even beyond the ordinary exploration frontier, but tracking does not mark it explored, invent route connections, or make it eligible for fast travel. Existing route records and visited-route rules remain authoritative.

The current region can also show a broad terrain survey derived from a bounded sample of its deterministic macro-geography. It reports only broad biome/landscape categories (for example forest, desert, highlands, or mountain ridges); it does not reveal exact local terrain, landmarks, or route passages. This regional knowledge is world-persistent and survives character inheritance.

Visibility and visit eligibility primarily use `World.spatial_areas`: creating or entering a persistent spatial area records a durable visit. For saves created before that persistence existed, the map also recognizes retained travel-history entries written by the active character or a recorded predecessor in the same inheritance line. This compatibility fallback can only recover visits still present in the bounded history; once an old travel entry has been trimmed, it cannot reconstruct that visit. New visits continue to be recorded through persistent spatial areas. For new games, local map exploration reveals route knowledge only when the exit tile enters the existing revealed-tile area. The route is then retained in `World.discovered_route_ids`; fast travel uses only those known routes. A one-time migration preserves the previous frontier visibility and fast-travel behavior for existing saves.

## Presentation-only layout contract

Both presentations compute their layout fresh when the map is rendered, and neither persists it. The geography-backed map projects each visible location's existing macro-geography anchor into a bounded pixel space chosen to fit the currently relevant area (visible anchors, discovered-route paths, and surveyed-region extents, padded and clamped to a minimum and maximum texture size); the graph fallback instead places nodes in columns by a breadth-first graph distance from the current location, ordered deterministically by region name and stable location ID. The resulting pixel positions exist only in the presentation layer in both cases.

The world model must not receive temporary x/y coordinates, route bends, visual grouping offsets, map zoom, baked texture pixels, or other renderer-specific layout state. The renderer consumes stable location identities, region identities/names, exploration flags, fast-travel eligibility, route endpoints, persisted geography anchors, and persisted route geometry; it must never make a displayed line or texture authoritative for travel, reachability, or discovery.

This boundary allows either presentation layout to be discarded or replaced without migrating saves or changing the authoritative travel model.

The graph is presented inside a clipped two-dimensional viewport. Its pan and zoom are transient presentation state held by the Bevy viewport controller; they are not written to campaign data or saves. Map destination buttons are canvas-positioned controls, not members of the shared vertically stacked menu-action group; the group organizer must leave absolute-positioned controls under their owning canvas. Previously visited fast-travel destinations use the map's warm accent treatment at rest and retain hover, pressed, and selected feedback. Opening the map starts at the base zoom centered on the current location. **Fit** frames the complete currently displayed graph, and **Reset** restores the opening view. Android supports one-finger drag-to-pan and two-finger pinch-to-zoom. Desktop supports pointer drag-to-pan and mouse-wheel zoom centered on the cursor. Destination nodes use release-based manual activation: a press must begin on a destination and finish as a tap over that same node. Dragging or pinching cancels destination activation, even when the gesture ends over the original node. The toolbar and surrounding map information stay outside the transformed canvas so they remain at normal UI scale. When the viewport changes size, pan bounds and the reset position are recalculated without changing graph layout or world data.

## Final geography boundary

The map screen now has a geography-backed presentation derived from the same coherent geography, location placement, and route data described in [World Topology, Local Exploration, and Hybrid Travel](../design/world-topology-and-travel.md); it is not a visual reskin of the graph, and it falls back to the graph rather than replacing it outright. The map-scale projection (bounding box, padding, and resolution bounds) lives entirely in presentation and is described above. Remaining geography-map work — level-of-detail zoom, a distance/scale legend, and any dedicated underground presentation — is tracked in the root [roadmap](../../ROADMAP.md).

## Replacement strategy

Keep the current division between:

1. **World data:** stable region/location identities, local-map persistence, persisted geography anchors and route planning geometry, and authoritative route records with stable IDs and explicit direction.
2. **World-map view:** a renderer-neutral summary of visible locations (with their geography anchors), region context, exploration state, route endpoints and paths, and the surveyed-region allowlist terrain may be sampled within.
3. **Presentation:** the baked geography texture, location-marker and route-line placement, graph layout, visual states, and controls — all transient, all recomputed on render.
4. **Travel:** ordinary movement and physical-passage transitions remain authoritative in spatial gameplay; fast travel finds a path through previously visited locations and invokes the normal travel action for each hop.

Both presentations share the same screen entry point, stable route/location identities, fast-travel eligibility, and travel action. Do not migrate either presentation's pixel positions, baked texture, or layout state into world saves.


An empty fast-travel destination list does not add a separate explanatory notice to the map. The graph and its Back action remain visible, avoiding a redundant empty-state message while preserving navigation.
