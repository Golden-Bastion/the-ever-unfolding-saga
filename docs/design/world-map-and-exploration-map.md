# World Map and Exploration Map

> Scope: this document defines the cartographic World Map and the future player-facing exploration map. [World Topology and Seamless Traversal](world-topology-and-travel.md) owns authoritative geography and route connectivity. [Presentation Direction](presentation-direction.md) owns the shared visual language. Current implementation behavior is documented in [the World Map system reference](../systems/world-map.md).

## 1. World Map

The World Map is a geography-first atlas for orientation. Its terrain layer may depict the generated landscape beyond the character's direct knowledge; its location and route annotations must never pretend the character knows more than they do.

- Always show the character's current position clearly. Open the map centered on the character's exact global surface position, not merely the center of the named location.
- Show a location only as its outlined name, placed at its persistent geographical anchor.
- A location is eligible for a name when the character has visited it, learned of it through a physically discovered route, or has a concrete tracked objective that identifies that location.
- A fully unknown location has no marker, dot, card, label, or other identifying annotation. Do not display anonymous pins.
- Draw only physically discovered routes and their supported crossing annotations. Do not expose undiscovered route connections.
- Do not use location cards, destination nodes, selectable map markers, or a graph-layout fallback. The map itself is the primary surface; labels are annotations over it.
- The World Map is informational. It has no fast-travel action, destination selection, or route-skipping control. Physical passage use remains authoritative. Any future skip-travel mechanic requires a separate, explicitly designed in-world system and must not be inherited from this removed map behavior.
- Keep the map viewport large and the header compact. The current-location line and close control must not consume the map's useful area.
- If the current stratum has no geographic cartography, say so plainly. Do not fabricate a graph of location cards as a fallback.

The map's terrain can remain visible beyond the character's knowledge because it is the generated cartographic base, not a claim that every place is known. Hidden discoveries, named locations, and route connectivity remain governed by authoritative gameplay knowledge.

## 2. Exploration Map / minimap

A separate fogged Exploration Map or compact minimap remains a future presentation. It must derive from the same authoritative geography and exploration state, not introduce a second terrain or topology model. It may emphasize explored ground, nearby points of interest, and immediate physical navigation cues. It must not reveal hidden locations or routes merely because they exist in generated world data.

## 3. Ground and cartographic artwork

Use authored assets where they are appropriate and licensed. Where generic outdoor ground has no fitting authored asset, generate small deterministic pixel-art tile textures from biome and surface material. Vary them by stable world coordinates so adjacent tiles do not repeat one flat fill. Water, sand, grassland, woodland, taiga, tundra, and alpine ground should remain visually distinguishable without bright or cartoonish palettes.

The World Map's terrain texture should use deterministic multi-scale noise and relief shading to avoid broad uniform colour blocks. Noise is presentation-only: it must be reproducible from world seed, ruleset, and geography coordinates and must never change authoritative terrain, water, route validity, collision, or character knowledge.

## 4. Data and rendering boundaries

The World Map and Exploration Map must not become competing sources of geographical truth. Temporary pixel positions, label placement, zoom, pan, baked textures, noise, and other renderer-specific state remain presentation data. They must not be written into authoritative world geography or used to determine reachability, route validity, or character knowledge.

Stable location and route IDs, macro-geography anchors, generated surface-region bounds, and persisted route geometry are authoritative inputs. The renderer projects them into pixels. It must not persist visual grouping offsets or use a displayed route line as proof that a route exists.

## 5. Acceptance criteria

- The current player marker is visible immediately and the initial viewport is centered on the player's exact surface position.
- Known locations are labelled directly at their geographic anchors with outlined text.
- Fully unknown locations produce no marker, label, or card.
- Only discovered route geometry is drawn.
- No location cards, destination selection, graph fallback, or map-based fast travel remains.
- The map canvas occupies the available modal space; only a compact title/current-location line and close control sit outside it.
- Generic outdoor ground uses deterministic procedural artwork when no fitting authored texture exists; authored and material-specific assets retain precedence.
- Terrain noise and tile variation are deterministic and presentation-only.
- Underground cartography remains an explicit future view rather than a fabricated surface/graph hybrid.

## 6. Implementation status

The v0.53.113 implementation updates the surface World Map to this knowledge-limited annotation model, centers it on the continuous player position, removes the legacy map fast-travel path, and adds deterministic procedural ground artwork/noise. A separate fogged Exploration Map/minimap and dedicated underground cartography remain future work.
