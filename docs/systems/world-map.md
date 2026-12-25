# World Map

The World Map is an informational, geography-first atlas opened from the spatial pause menu. It is not a destination selector and does not perform travel.

## Current presentation

The renderer samples deterministic macro-geography using the world's persisted geography seed and ruleset. Surface regions define the bounded cartographic canvas. Elevation, biome, mountain-barrier relief, ocean, lake, river, and unresolved-water data provide the base terrain. Multi-scale deterministic value noise adds broad and fine material variation so the map is not a flat field of uniform colours. This is presentation-only and does not alter world state.

The opening viewport is centered on the active spatial runtime's exact global surface position in millimetres. The persisted character position is the next fallback for older/incomplete runtime state; if neither exists, the current location's persistent macro anchor supplies a safe fallback. A distinct YOU marker identifies the player's position; the current location name and region are also shown in a compact line above the map.

Location labels are direct outlined text positioned at persistent geographical anchors. The view includes only:
- the current location;
- locations recorded as visited in persistent spatial-area state;
- locations identified by a concrete tracked quest objective;
- endpoints of physically discovered routes.

Fully unknown locations have no dot, marker, label, card, or anonymous placeholder. The terrain layer may still show generated geography around them; this does not reveal their identities or claim they are known. Only physically discovered route geometry and its supported crossing annotations are drawn.

There are no location cards, selectable destination nodes, tracked-objective symbols, graph-layout fallback, or fast-travel controls. The map has one close action; panning and zooming manipulate only the cartographic canvas. The compact header and current-location line leave the rest of the modal to the map itself. Android supports one-finger drag-to-pan and two-finger pinch-to-zoom; desktop supports pointer drag and wheel zoom. Fit frames the complete canvas and Reset restores the opening view.

The renderer does not show a fake graph when anchors or map geometry are unavailable. For an underground stratum without its own cartography, the UI reports that surface cartography is unavailable for that layer. A dedicated underground map remains future work.

## Knowledge and topology boundaries

The renderer-neutral map view contains the current location, exact player position when available, known location labels, discovered routes, surface-region bounds, and the geography seed/ruleset. It does not expose unknown locations or undiscovered route records to presentation.

Route discovery remains a world-persistent gameplay fact revealed through physical exploration of passage tiles. The route graph remains authoritative for physical route validation, route identity, direction, infrastructure restrictions, and travel-time estimates. Physical passage use continues through the route-aware travel action. The temporary known-route fast-travel implementation and its map destination-selection path were removed in v0.53.113; no current game action skips physical travel. If a future in-world fast-travel mechanic is designed, it must be implemented as a separate gameplay system rather than reintroducing map-node selection.

Tracked quests do not create a separate brass destination marker. When a tracked objective unambiguously identifies a location, that location is simply included among known names and uses the same outlined label as any other known place.

## Rendering and persistence

Location anchors, route identities, route paths, generated surface-region coordinates, and player global position are authoritative inputs. Pixel positions, label offsets, noise, baked texture pixels, pan, and zoom remain transient presentation data. The renderer never writes them to campaign data or uses them to determine reachability or discovery.

The map texture is cached by geography seed/ruleset, region bounds, known anchors, discovered route geometry, and the current player position used to establish its projection bounds. The current player marker and viewport camera are projected separately. The texture cache does not persist across saves.

## Remaining work

A separate fogged Exploration Map/minimap, dedicated underground cartography, zoom-level detail, and a distance/scale reference remain future work. Representative Android readability and navigation still require owner playtesting.
