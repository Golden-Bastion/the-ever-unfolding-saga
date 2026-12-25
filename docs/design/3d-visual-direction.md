# 3D Visual Direction

> Approved production direction. This document supersedes the historical [pixel-art visual direction](pixel-art-direction.md). It defines the target for world-space art and does not imply that all listed systems or assets are already implemented.

> **Current player-character status:** the prototype is not accepted for gameplay. On-device review found it too small relative to the scene and inconsistent in movement/positioning. The renderer and asset work are retained on `work/3d-player-character-rework`, outside the v0.53.x release line. See [3D Player Character Integration](3d-player-character-acceptance.md) for the observed gaps and acceptance criteria.

## Visual goal

TEUS is a fully 3D dark-fantasy adventure. Its world should feel authored, tangible, atmospheric, and worth exploring. The target is not a 2D game with 3D collision, nor a 2D scene decorated with a few 3D models. Characters, creatures, equipment, props, architecture, vegetation, terrain features, and environmental effects are ultimately three-dimensional assets operating in one coherent world.

Retain the flexible three-quarter camera already established by the spatial gameplay. Do not change to first-person or conventional over-the-shoulder third-person merely to make the game look more 3D. Camera work should preserve readable movement, environmental awareness, combat spacing, and the composition of the existing world.

The approved artistic references remain The Witcher 3, Kingdom Come: Deliverance, and Dark Souls Remastered. Draw on their environmental richness, material believability, grounded proportions, architectural weight, silhouettes, lighting, and atmosphere. Do not copy their assets, characters, UI, or compositions.

## Geometry and art quality

Use low-to-mid-poly geometry as the normal production baseline. This is a deliberate allocation of detail, not a low-quality visual target. Models should have clean silhouettes, intentional proportions, coherent topology, suitable normals, and carefully authored material response. Put geometry where it changes the silhouette or catches light; use textures and material maps for appropriate surface detail.

Use higher detail selectively for prominent characters, distinctive creatures, bosses, close architectural features, and other subjects whose screen contribution warrants it. Distant background objects and repeated scenery should use simpler meshes or impostors only where they still read as part of the same 3D world. Avoid a uniform polygon budget for every object.

Materials should use physically based rendering where it contributes to the result: base colour, roughness, metallic response, normal detail, and emissive elements as appropriate. Avoid relying on excessive metallic values, indiscriminate gloss, or noisy high-frequency textures. Materials must remain readable under both bright natural light and restrained dark-fantasy lighting.

Regional identity comes from combined geography, vegetation, terrain, weather, architecture, materials, and lighting—not random palette swaps. Natural landscapes are first-class visual subjects. The world can be beautiful, calm, welcoming, dangerous, bleak, or awe-inspiring according to its place and circumstances; it must not be uniformly black, grey, or grim.

## Scale, orientation, and animation

The established world scale is 1 world unit = 1 metre. Imported world models must use a consistent physical scale and ground-contact placement. Character and creature pivots should be at the feet or another explicitly documented point of contact. The standard model coordinate convention is +Y up and local +Z forward; an importing adapter may correct provider-specific orientation, but the asset contract must remain explicit.

Use rigged skeletal animation for characters and creatures. Animation must communicate weight, direction, intent, and state. Locomotion, turning, combat, reactions, climbing, and other capabilities should be authored for the actual movement/combat rules rather than treated as decorative loops. Animation must not become an alternate source of gameplay position or collision state.

The initial player-model integration contract is a self-contained binary glTF 2.0 (.glb) with named Idle and Walk clips. The model is optional during the transition; the existing sprite remains a compatibility fallback until an approved model is supplied and verified. New assets should use the same stable model/animation contracts rather than adding provider-specific runtime dependencies.

## Camera, visibility, and level of detail

The three-quarter camera is the standard spatial view. Orthographic presentation is the current baseline; perspective adjustments may be considered only where they improve the experience without invalidating spatial readability or existing interaction framing.

Visual level of detail is based on projected screen-space contribution: projected model size, camera zoom, pixel footprint, and visibility. Do not use player-to-object distance as the primary visual-detail rule. In the orthographic three-quarter view, approaching a character does not inherently increase its apparent size. A distant object that occupies many pixels may need more detail than a nearby object that occupies very few.

Keep three independent decisions separate:
- Visual detail is selected from screen-space contribution and the active graphics profile.
- Simulation fidelity is selected from gameplay relevance and the guarantees of the owning simulation system.
- Streaming and residency are selected from camera coverage, spatial bounds, and resource policy.

A nearby combatant may deserve higher animation or effect priority without automatically receiving a more detailed mesh. Lowering visual detail must never change collision, reachability, identity, simulation outcomes, or persistence.

## Lighting and scalable presentation

Lighting, shadows, ambient occlusion, bloom, volumetric effects, atmospheric fog, particles, foliage density, texture quality, render resolution, anti-aliasing, view distance, and model detail should be independently configurable where practical. Group them into understandable quality presets, but do not make one preset the only way to control expensive features.

The renderer should detect capability limits and select safe defaults. Optional effects may be disabled or reduced on constrained devices while preserving the core scene, material readability, camera composition, and gameplay information. The target visual direction is not capped by the current test device; performance is managed through measured budgets and configurable quality tiers.

Real-time shadows and other expensive features must have explicit fallback behavior. Prefer a stable, attractive scene with fewer effects over a scene that crashes, loses assets, or becomes unreadable.

## Asset production and integration

Use an AI-first and tool-independent asset workflow because contributors may not have access to a desktop modelling workstation. Cloud model-generation and browser-based preparation are valid production tools, but generated output is source material, not automatically game-ready. Every model still requires visual review, scale/orientation checks, material and texture validation, animation validation, geometry limits, and runtime testing.

Use glTF 2.0 as the preferred interchange format, with self-contained .glb files for the current runtime import path. Keep original project files and provenance where the provider permits, but do not couple the game to a generation service or require internet access at runtime. Record the source, creator/provider, generation or acquisition date, licence, attribution terms, modifications, and any restrictions for every imported asset.

A mod may supply 3D assets under its assets/ directory. The initial player path is assets/spatial/models/characters/player.glb. The current runtime accepts self-contained GLB 2.0 files up to 64 MiB and rejects external resource URIs. The initial player scene requires animations named exactly Idle and Walk. These are integration requirements for the current first increment, not a limit on future asset categories.

Use temporary geometric or existing sprite fallbacks while an asset is unavailable. Fallbacks are migration support only and must not be mistaken for the intended finished appearance. The world should progressively replace sprite-based characters, creatures, props, architecture, and environmental presentation with coherent 3D assets.

## Non-goals

- No mandatory desktop modelling application or single AI provider.
- No provider-specific runtime service or online dependency for loading game assets.
- No demand for uniformly high polygon counts or maximum effects on every device.
- No change to authoritative movement, collision, interaction, simulation, or persistence merely to satisfy an art pipeline.
- No imitation or reuse of third-party game assets without compatible permission.