# World Map and Exploration Map

> Scope: this document defines the intended cartographic World Map and the separate player-facing exploration map. [World Topology and Seamless Traversal](world-topology-and-travel.md) owns authoritative geography, location identity, and route connectivity. [Presentation Direction](presentation-direction.md) owns the shared visual language. Current implementation behavior remains documented in [the World Map system reference](../systems/world-map.md).

## Design intent

TEUS has two related but distinct map experiences:

1. **World Map:** a beautiful, geography-first representation of the world or selected region. It communicates the shape, character, and structure of the land.
2. **Exploration Map:** a smaller player-navigation map, which may appear as a minimap in the HUD, an expanded map screen, or both. It is derived from the same geographical source but applies the character's exploration fog of war.

The World Map is not the character's field of vision and must not use exploration fog to erase ordinary geography or hide ordinary locations. Its purpose is to represent the world, not to reproduce the character's current knowledge state.

## 1. World Map: the cartographic view

The World Map presents the complete generated geography of the selected world or region at its appropriate scale. It should feel like a crafted cartographic artifact: legible, distinctive, atmospheric, and beautiful enough to invite the player to study the world.

- Show the landform and broad geography whether or not the player has personally visited it: coastlines, islands, major bodies of water, rivers, mountain ranges, elevation, broad biome and vegetation patterns, and other meaningful natural features supported by authoritative geography.
- Place ordinary generated and authored locations at their real geographical anchors. Do not hide a settlement, ruin, landmark, or other ordinary location merely because the player has not visited it. The map should communicate that the place exists and where it belongs in the landscape.
- Discovery may enrich a location's presentation with its confirmed name, description, services, danger, opportunities, and other character-known details. It must not be used as a blanket switch that removes the location or surrounding geography from the World Map.
- Deliberately secret or concealed content remains distinct from an ordinary undiscovered location. A hidden entrance, secret chamber, concealed point of interest, or unrevealed authored plot detail may remain undisclosed until the relevant discovery condition is met.
- Show routes, roads, paths, bridges, passes, and other human-made connections according to their actual world records and the chosen cartographic presentation. Do not invent a route or imply traversability where authoritative topology and physical geography do not support it.
- Keep map scale and geography coherent. A region view and a world view may simplify detail differently, but they must be projections of the same world rather than independently generated illustrations.
- Provide useful zoom levels, a scale or distance reference, and readable labels at appropriate densities. Zoom may reveal cartographic detail, but must not silently change authoritative world data.
- Support surface and underground geography as distinct map layers or views when the corresponding geography exists. Underground presentation must use actual cave topology and connections rather than placing cave markers on an otherwise unrelated surface map.

The World Map may communicate facts that the character has not personally discovered because it is a cartographic representation of the world, not a literal map carried by the character. This is an intentional presentation choice. It does not grant the character knowledge for dialogue, quests, travel permissions, navigation assistance, or other gameplay rules.

## 2. Exploration Map: the player's navigation view

The Exploration Map is derived from the same geographical data and cartographic representation as the World Map. It adds the character's exploration state as a separate presentation layer.

- Apply fog of war to areas the character has not explored or otherwise learned about through supported gameplay.
- Reveal terrain and local details progressively through physical exploration and explicitly supported sources of knowledge.
- Retain revealed information according to the established persistence rules for character knowledge and world-persistent discoveries. Do not infer that all knowledge transfers between lives; ownership and inheritance remain governed by the character/world knowledge design.
- Show the player's current position, orientation where useful, nearby known points of interest, discovered routes, and relevant navigation markers.
- Allow the compact map to be presented as a minimap during spatial gameplay and/or opened into a larger navigation screen. Both presentations must use the same exploration data and reveal rules.
- Keep unknown areas visually distinct without making the map unreadable. Fog belongs to this player-navigation view; it must not leak back into or obscure the World Map.
- A tracked quest or destination may add a marker only when its target can be resolved under the quest and knowledge rules. Tracking must not reveal unrelated hidden content or fabricate a route.

The Exploration Map is not a second geography generator. It is a filtered, fogged view of the same authoritative geography used by the World Map.

## 3. Shared data and presentation boundaries

The two views share:

- Stable world, region, location, route, and point-of-interest identities.
- Authoritative geographical features, location anchors, and route geometry.
- A common cartographic projection and scale hierarchy where practical.
- Explicit discovery and exploration records, consumed only by the Exploration Map and by gameplay systems whose rules require character knowledge.

The World Map and Exploration Map must not become competing sources of geographical truth. Temporary pixel positions, label placement, zoom, pan, baked textures, fog masks, and other renderer-specific state remain presentation data. They must not be written into authoritative world geography or used to determine reachability, route validity, or character knowledge.

The cartographic renderer may simplify or stylize data for legibility, but it must preserve the identity and spatial relationships of the features it depicts. It must not generate a decorative landscape that contradicts the playable world.

## 4. Visual direction

The World Map should look authored rather than like a debug overlay or a graph of buttons. Use a deliberate cartographic composition with recognizable landforms, carefully balanced labels, terrain illustration, restrained ornament, and a clear hierarchy between geography, locations, routes, and annotations.

A parchment, ink, engraved, painted, or similarly crafted atlas treatment is appropriate, provided the result remains readable and consistent with TEUS's grounded dark-fantasy identity. Natural terrain may use a broader, more expressive palette than the onyx-and-bronze interface chrome; the map should not be reduced to a monochrome UI panel. Avoid bright, clean, cartoon-like map packs and generic node diagrams as the primary presentation.

The Exploration Map may reuse the same cartographic language at a smaller scale, but fog, current position, and navigation cues must remain immediately legible. Do not simply shrink the full World Map until labels and controls become unusable.

## 5. Acceptance criteria

- The World Map shows the complete generated geography at the selected world/region scale without exploration fog.
- Ordinary locations remain represented at their real geographical anchors before the player visits them.
- Discovery enriches annotations and gameplay knowledge; it does not make ordinary geography or locations appear from nothing.
- Deliberately secret content remains hidden until its own discovery rules are satisfied.
- The Exploration Map is derived from the same geography and applies fog of war using explicit exploration/knowledge state.
- A compact minimap and an expanded Exploration Map, if both are provided, agree on revealed areas and markers.
- Surface, underground, and multi-scale views preserve authoritative spatial relationships and route connectivity.
- Map rendering never grants gameplay knowledge, travel access, or route reachability by itself.
- Both views remain presentation-only and do not persist camera/layout artifacts as world geography.

## 6. Relationship to current implementation

The current v0.53.x World Map implementation filters visible locations and broad regional terrain through survey and route-discovery state, with a graph fallback for locations without geography anchors. That accurately describes the current implementation, but it is not the target product behavior defined here. Future work must separate the complete cartographic World Map from the fogged Exploration Map rather than extending the existing fog boundary across both views.

The current implementation reference is retained in [World Map system documentation](../systems/world-map.md). This specification supersedes its discovery-limited presentation as the intended design; it does not claim that the target has already been implemented.
