# Bundled spatial exploration art

> **Transitional assets:** this folder contains the existing 2D spatial fallback artwork. It is retained for compatibility while production world presentation migrates to fully 3D models and environments. These sprites are not the final visual target; see [3D Visual Direction](../../../docs/design/3d-visual-direction.md). The production game does not yet bundle a 3D player GLB.

These are first-pass original pixel-art assets packaged as protected base-game defaults. They are loaded at runtime through the same mod-aware asset resolver used for UI icons and other mod art.

- `terrain_floor.png`: worn wooden floor.
- `terrain_ash.png`: ash-covered ground.
- `terrain_rubble.png`: broken stone ground; retained as the generic underground fallback when the geology atlas is unavailable.
- `terrain_wall_top.png`: weathered masonry tops used outside caves and as the fallback for missing geology art.
- `geology_tiles.png`: 144×48 six-cell atlas (48×24 per cell), with pale-granite, veil-slate, and cinder-basalt floor tiles in the first row and their raised-rock ledge tiles in the second row. The supplied sheet was mechanically palette-reduced to a compact 48-entry RGBA palette when re-encoded as a valid PNG; the six-cell layout is unchanged. The renderer selects cells from the sampled underground material and retains nearest-neighbor sampling and discovered/undiscovered shading.
- `wall_face_left.png` and `wall_face_right.png`: textured isometric wall faces; remain tinted from the sampled underground geological material.
- `player_oathbound.png`: static fallback player character sprite.
- `player_oathbound_animated.png`: transparent 192×384 directional animation atlas (6 columns × 8 rows of 32×48 frames), with four idle frames and six walking frames per direction.
- `player_oathbound_animated.json`: mod-aware animation manifest defining frame/atlas dimensions and the row, frame range, duration, and looping behavior for each directional idle/walk clip.
- `passage.png`: physical edge-passage marker and fallback for cave transitions when the optional cave atlas is unavailable.
- `cave_entrances.png`: transparent 96×96 atlas arranged as six 32×48 cells (3 columns × 2 rows). The renderer uses cell 2 for natural cave entrances, cell 3 for vertical shafts, and cell 5 for natural cave passages; cells 0, 1, and 4 remain reserved for future variants. Cave sprites use the player's current sprite dimensions, while ordinary route exits continue to use `passage.png`.
- `prop_pillar.png`: small stone pillar; 32×40 pixels, one-cell collision footprint.
- `prop_table.png`: weathered wooden table; 72×48 pixels, two-cell collision footprint.
- `actors/npc.png`: neutral hooded traveller; transparent 32×48 upright sprite, displayed at 17×22 logical pixels.
- `actors/hostile.png`: armed old-road marauder; transparent 32×48 upright sprite, displayed at 17×22 logical pixels.
- `actors/corpse.png`: prone, searchable remains; transparent 48×32 landscape sprite, displayed at 21×13 logical pixels.

Ashen Gate currently uses the terrain and masonry set to represent its broken tower bases and gate wall. Hollow Market reuses the table sprite for abandoned stall counters and the pillar sprite for unlit lantern posts. These are functional first-pass placements, not dedicated final market/gate artwork; the layout definitions remain renderer-neutral so their assets can be replaced without changing collision or room topology.

Underground cave presentation uses the dedicated geology tile atlas for walkable rock floors and raised ledge tops. Existing isometric wall-face sprites remain in use and receive material-specific tinting; sparse fracture accents remain renderer-generated. Larger geological formation silhouettes and varied cave-wall structures have not yet been added.

The current art uses nearest-neighbor sampling. The static player fallback remains 16×24; the animated player contract uses 32×48 frames to provide room for a readable hooded adventurer, clothing, boots, and a sheathed sword. Terrain, wall, and prop dimensions continue to follow the existing 48×24 floor diamonds, 24×36 wall faces, and footprint/depth conventions.

A mod can replace any of these defaults by providing the same relative asset path under its own `assets/spatial/` directory. Highest mod priority wins.

Copyright (c) 2026 right-ward. Licensed under CC BY-NC-ND 4.0, as documented in `LICENSE-CONTENT`.

## Actor artwork provenance

The three role-specific actor sprites were generated as original TEUS artwork on 20 November 2026 using OpenAI image generation from the project's written art brief. The generated transparent artwork was separated into individual files, trimmed, resampled to the dimensions above, and reduced to a restrained pixel palette. No third-party game art or external character image was supplied as a source reference. These files are part of the project's bundled content and follow the same CC BY-NC-ND 4.0 content license.


The animated player sheet uses the JSON manifest at `spatial/player_oathbound_animated.json`. The base-game grid is 32×48 frames in a 6-column × 8-row atlas (192×384 total). Rows are north idle/walk, east idle/walk, south idle/walk, and west idle/walk. Idle clips occupy columns 0–3 and loop at 250 ms per frame; the last two cells in each idle row remain transparent. Walking uses all six columns and loops at 120 ms per frame. Feet must remain aligned to a common ground baseline in every frame. The runtime validates the manifest and PNG dimensions and falls back to the existing static player image if either optional animation asset is missing or invalid. Mods can override the PNG and JSON independently through the same relative paths. The bundled atlas uses corrected north-facing artwork in rows 0–1 and south-facing artwork in rows 4–5; the source magenta background is transparent, and the finished sheet was downsampled with nearest-neighbor sampling.


## Modular animated character layer contract

The shared spatial character pipeline reuses the stable-ID `character_parts` catalogue. A part may keep its existing portrait `asset` and additionally provide an optional `spatial_asset`. Portrait canvases and spatial atlases are separate contracts; a 64×96 portrait PNG must not be supplied as a spatial atlas.

The initial spatial animation profile uses the existing player contract: 32×48 pixels per frame, six columns by eight rows (192×384 total), with paired idle/walk rows for north, east, south, and west. Each layer atlas must use RGBA8 sRGB pixels, transparent unused areas, identical frame dimensions and row/column layout, and a consistent ground baseline in every frame. The existing `spatial/player_oathbound_animated.json` remains the authority for clip rows, frame ranges, durations, and looping. All parts in one composition share that profile; a different profile requires an explicit future contract and validation rather than an implicit per-part layout. Spatial-only anatomy entries use `selection: spatial_appearance`, omit the portrait `asset`, and may omit `spatial_asset` to request generated placeholder geometry. The starter catalogue composes the existing body slot as the torso, with separate `arms` and `legs` slots. The arms and legs placeholders use the same baseline and directional idle/walk rows as the torso. These placeholder layers establish the integration contract; they are not substitutes for authored artwork.

Layer ordering uses the part's stable `layer`, then slot, then stable ID. Alpha is composited source-over into one cached atlas; the renderer does not create a sprite entity per clothing/body layer. Mod assets use the same mod-aware relative-path resolution and stable-ID override precedence as portrait parts. Invalid or missing spatial atlases fall back to generated geometric layers, and the whole-character player/NPC/hostile sprites remain a fallback if the modular catalogue cannot produce a composition.

Until authored spatial layers are supplied, the runtime generates flat-colour geometric placeholder shapes by slot. These placeholders are deliberately temporary and must not be treated as final character art. `spatial_placeholder_color` may override the slot's default placeholder colour. The `selection` mode is `appearance` by default, `condition` for overlays driven by exact authoritative condition names, or `explicit` for layers supplied by a gameplay-owned selection source. Explicit layers are never randomized; this is the future integration point for equipped items. `requires_conditions` and `excludes_conditions` are valid only for condition-selected overlays. The visual pipeline never determines injuries or death outcomes.

All authored artwork must be original, carry recorded provenance, and comply with `LICENSE-CONTENT`. See the [production 3D asset backlog](https://github.com/Golden-Bastion/the-ever-unfolding-saga/issues/561) for the eventual character, equipment, condition, corpse, and aftermath production work.

## 3D model integration

The initial runtime contract accepts an optional mod-provided player model at assets/spatial/models/characters/player.glb. Use a self-contained GLB 2.0 file up to 64 MiB, with +Y up, local +Z forward, a ground-contact origin at the feet, and named Idle and Walk animation clips. The game stages validated GLB content into its private Bevy asset root. The bundled base-game model is a provisional Meshy 6 Lite derivative at spatial/models/characters/player.glb; its source, CC BY 4.0 licence, required attribution, and processing history are recorded in the adjacent model README. The generated template rig and blockout clips still require in-game deformation review. Enabled mods can override the same relative path by normal priority.
