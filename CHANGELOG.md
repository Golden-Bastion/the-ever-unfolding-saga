# Changelog

This file records completed work in the current unreleased development line. Older releases are preserved in [CHANGELOG-HISTORY.md](CHANGELOG-HISTORY.md), while unfinished work remains in [ROADMAP.md](ROADMAP.md). The concise, manually authored summary for the release being prepared or most recently published belongs in [RELEASE-NOTES.md](RELEASE-NOTES.md).

## Unreleased — v0.53.x

### v0.53.114: Align the 3D player model with legacy presentation

- Drive the imported model's ground-contact X/Z from the same projected player transform as the compatibility sprite, avoiding a second position path that can visibly separate during movement or presentation-origin rebases. Keep vertical elevation sourced from authoritative global physics state.
- Calibrate the provisional 1.900226 m model's visual height to the existing 24 px player sprite at the default camera scale. This is presentation-only; world scale, movement, and collision remain unchanged.
- Update the spatial-exploration system reference and roadmap. Bump Rust and Android metadata to 0.53.114 / 5300114. No local build or Rust/application tests were run; CI and owner device verification remain the validation path.

### v0.53.113: Fix Android startup panic in spatial camera synchronization

- Make the legacy 2D camera and dedicated 3D camera queries explicitly disjoint with reciprocal `Without` filters. Both queries access `Camera` and `Transform`, and Bevy 0.20 correctly rejected their previous potentially overlapping access with runtime error B0001 on Android startup.
- Bump Rust and Android version metadata to 0.53.113 / 5300113. No local build or Rust/application tests were run; CI and owner device verification remain the validation path.

### Character pipeline headless rendering runtime fix

- Install the Mesa EGL, OpenGL, and GBM runtime libraries alongside Blender on the GitHub Actions runner. The first render-enabled dispatch exposed the missing `libEGL.so.1` runtime; the later Blender 4.0.2 run then exposed an unavailable `build_options.ffmpeg` property. Detect FFmpeg support defensively, isolate preview failures from the mandatory GLB export, export only the selected character rig, and make Blender Python exceptions fail the workflow step instead of silently uploading partial output.
- Add a default-enabled workflow option that commits a successfully validated GLB and its provenance/docs directly to main using SYNC_PUSH_TOKEN. Main-branch license checks validate the bundled asset without requiring the token to have pull-request creation permission.
- Upgrade the workflow's checkout and artifact-upload actions to actions/checkout@v7.0.1 and actions/upload-artifact@v7.0.2.

### Character pipeline visual review outputs

- Extend the headless Blender character workflow to render a material-lit 640 × 640 idle-pose JPEG and, when FFmpeg is available, a short 24 fps H.264 MP4 of the generated Walk clip. Include both previews with the existing GLB, editable `.blend`, and JSON report in the same downloadable Actions artifact.
- Add preview metadata to the report and document that rendered previews are review aids only; visual deformation and production suitability still require review.

### Bundled provisional 3D player model

- Add the processed Meshy-derived humanoid GLB at the bundled runtime path. The existing 3D player loader now resolves it from base game assets while retaining higher-priority mod overrides and the sprite fallback.
- Record the source, CC BY 4.0 attribution, and processing details beside the model. The generated rig and Idle/Walk clips remain provisional pending in-game deformation and movement review.

### v0.53.112: Establish the production 3D rendering and GLB asset foundation

- Enable Bevy's native 3D PBR and glTF animation features. Add a dedicated three-quarter orthographic 3D world camera while retaining the existing camera viewport, user interface, and renderer-independent movement/collision model.
- Render active streamed outdoor heightfield chunks as native 3D PBR land, water, and backing meshes. Keep prefetch geometry CPU-side and rebuild rendered chunks from their existing world-modification signatures. Suppress the legacy projected terrain/floor presentation when the 3D surface renderer owns an active outdoor scene.
- Add self-contained GLB 2.0 validation and staging through the existing mod asset system. Reject malformed GLB headers/JSON, external resource URIs, unsupported formats, and models larger than 64 MiB. Add an optional rigged player scene with named Idle/Walk animation playback; missing or invalid model content keeps the existing sprite fallback.
- Establish the fully 3D world-art standard: retain the three-quarter camera, use deliberate low-to-mid-poly models and physically based materials, drive visual LOD from projected screen contribution rather than player distance, and keep simulation fidelity and streaming decisions independent. Mark the previous pixel-art world direction as historical.
- Add a manually dispatched GitHub Actions character-preparation workflow using headless Blender on a standard CPU runner. It reduces mesh geometry, generates normals/UVs, applies a proportion-derived humanoid skeleton and skin weights, and exports blockout Idle/Walk clips as a downloadable artifact. The first successful run produced an artifact, but inspection exposed a Blender Z-up/glTF Y-up coordinate mismatch between the exported mesh and rig. The pipeline correction processes geometry and bones in Blender's native Z-up space and validates exported GLB height and ground pivot; the corrected output still requires visual deformation review. This is a constrained humanoid template, not a general AI auto-rigger.
- Update architecture, asset/mod documentation, spatial system references, roadmap, and Android/Rust version metadata to 0.53.112 / 5300112. The broader migration of characters, creatures, equipment, buildings, interiors, vegetation, route scenes, animation, lighting, effects, graphics settings, and screen-space LOD remains unfinished. No local builds, Rust tests, application test suites, or character-workflow runs were executed; repository CI and owner device verification remain the validation path.

### v0.53.111: Stabilize gameplay overlays and repair Gothic scrollbar assets

- Move the Pause and World Map overlays into an independent top-level presentation root rather than parenting them to the spatial scene root that is destroyed during dirty refreshes. Keep the live viewport/canvas, camera transform, menu controls, and scroll state mounted through spatial-world rebuilds; hide and restore the overlay across dedicated-screen navigation and remove it when the gameplay menu closes.
- Replace the malformed Gothic scrollbar track and thumb PNGs with valid RGBA artwork. The previous track had no IDAT/IEND chunks, and the previous thumb contained an invalid chunk, so Bevy's PNG decoder could not load either image and the themed fallback remained visible.
- Update architecture, World Map, UI presentation, roadmap, and asset-manifest documentation. Bump Rust and Android version metadata to 0.53.111 / 5300111. No local builds, Rust tests, or application test suites were run; physical-device verification remains with the owner.

### v0.53.110: Preserve World Map camera state and align Gothic scrollbars

- Preserve the World Map's current zoom and pan through temporary navigation gaps and viewport/canvas recreation while the World Map remains the active gameplay menu. Those interruptions cancel in-flight gestures without clearing camera identity, preventing the view from snapping back to its default after zoom controls are used. Closing the map still ends the camera session; the existing initial zoom and explicit Fit/Reset behavior remain unchanged.
- Give feedback overlays and Developer Lab scroll panels the same explicit Gothic-width Bevy scrollbar gutter used by the other shared scroll surfaces.
- Bumped Rust and Android version metadata to 0.53.110 / 5300110. No automated tests, local builds, or test suites were run; physical-device verification remains with the owner.

### v0.53.109: Restore complete procedural World Map cartography

- Replaced the surveyed-region colour fill with a bounded procedural surface texture sampled from the world's deterministic elevation, biome, mountain-barrier, ocean, lake, and river geography.
- Made the surface World Map independent of exploration fog, region surveys, and discovered-route records. It now represents all ordinary surface locations and actual surface routes at their persisted geographical positions, preserving parallel route identities and explicit direction.
- Show unvisited locations as unlabelled cartographic markers; retain character-known labels, tracked-objective markers, and fast-travel actions under their existing knowledge and route-permission rules. Keep underground locations/routes out of the surface atlas.
- Retained the current map viewport, zoom/pan persistence, Android touch routing, safe spatial spawning, and UI fixes rather than restoring the original archive wholesale. Updated the World Map system reference and roadmap; the separate fogged Exploration Map/minimap, zoom-level detail, distance/scale reference, and dedicated underground view remain unfinished.
- Bumped Rust and Android version metadata to 0.53.109 / 5300109. No new unit tests were added and no local builds or test suites were run; physical-device verification remains with the owner.


### v0.53.108: Keep overflowing panels and World Map camera state visible and stable

- Match the custom scrollbar's reachable range to Bevy/Taffy's scroll-height calculation, including border and scrollbar contributions, so the indicator is shown whenever the panel has scrollable overflow. Keep the Gothic rail and bronze thumb visible at idle rather than requiring a drag or scroll, and retain a restrained themed fallback underneath the bundled sprites in case image resolution is unavailable.
- Preserve World Map zoom, pan, and reset baseline while its entire overlay tree is temporarily absent during spatial presentation refreshes. Track both viewport and canvas replacement, and clear the saved camera state only when the World Map closes or navigation leaves spatial exploration. The Android joystick and completed World Map toolbar controls are unchanged.
- Bumped Rust and Android version metadata to 0.53.108 / 5300108. No new unit tests were added and no local builds or test suites were run; physical-device verification remains with the owner.

### v0.53.107: Stabilize Gothic scrollbars and Android spatial controls

- Resolve Gothic scrollbar images and text/layout-affecting UI changes before Bevy's layout pass. Base custom scrollbar visibility on the actual computed scroll range rather than requiring Bevy to expose optional native gutter bounds; size the thumb from visible-content proportions and remove opaque flat-colour underlays so the bundled ornate artwork remains visible. Reconcile mounted tracks against live child entities so stable-host content clears cannot permanently despawn a scrollbar.
- Route the World Map Zoom In, Zoom Out, Fit, and Reset toolbar controls through the shared spatial completed-touch adapter, separate from map-canvas pan/pinch gestures. Keep the toolbar target alive for the full touch gesture, commit its action directly to viewport state on release, and preserve map zoom/pan when the spatial presentation replaces the viewport entity tree.
- Move the Android joystick into a persistent overlay root outside the streamed spatial scene, preserve touch ownership by ID until explicit release/cancellation, and tolerate transient missing touch samples. Chunk-residency rebuilds can continue without destroying the joystick or interrupting its active gesture.
- Bumped Rust and Android version metadata to 0.53.107 / 5300107. No new unit tests were added and no local builds or test suites were run; physical-device verification remains with the owner.

### v0.53.106: Stabilize spatial entry, live controls, and Gothic scrolling

- Retry up to eight deterministic world seeds when a new campaign's authored starting area has no land in its continuous-surface projection, preventing the generic local-map fallback from being used over an all-water start. Validate the player's complete collision footprint before activating the spatial controller; if the generated entry is obstructed or too close to water, choose the nearest safe walkable tile. Report and log any area that still has no safe spawn.
- Route Android pause-menu choices through the same completed-touch activation path as spatial controls, and mark the pause header for a single manual activation path. Defer destructive spatial-scene refreshes while the virtual joystick base, spatial action controls, pause header, or pause-menu choice buttons are being touched, keeping live targets intact throughout a gesture.
- Give every scrollable panel an explicit Bevy scrollbar gutter. Keep the scroll range aligned with Bevy's content-minus-node-size `ScrollPosition` limit, derive thumb proportions from Bevy's computed vertical-scrollbar geometry, and provide visible stone/bronze fallback styling.
- Bumped Rust and Android version metadata to 0.53.106. No new unit tests were added and no local builds or test suites were run; physical-device verification remains with the owner.

### v0.53.105: Geography-backed World/Region Map

- Added a geography-backed surface-map presentation using persisted location anchors, discovered route paths/crossings, and the existing bounded regional terrain survey summary. The renderer keeps surveyed-region disclosure coarse rather than resampling detailed terrain, climate, or hydrology.
- Preserved individual route identities and directions, and retained the graph presentation whenever visible locations lack complete geography anchors.
- Added no new unit tests; existing test fixtures were updated only for the expanded renderer-neutral view data.
- Bumped Rust and Android version metadata to 0.53.105. Desktop/Android visual verification remains with the owner.

### v0.53.104: Complete Android touch hit-test transform compatibility

- Converted the remaining Android spatial-control release hit-test to Bevy 0.20's `UiGlobalTransform` input type. The initial fix covered the corresponding press hit-test but left this release hit-test call site unchanged.
- Bumped Rust and Android version metadata to 0.53.104.

### v0.53.103: Android touch hit-test build compatibility

- Converted the Android touch-release hit-test transform to Bevy 0.20's `UiGlobalTransform` input type, restoring native Android library compilation.
- Bumped Rust and Android version metadata to 0.53.103.

### v0.53.102: Continuous surface ground and reliable interaction

- Added an opaque, chunk-sized outdoor ground backing surface so active global chunks remain visually covered beyond the former local-map rectangle.
- Added a flat sea-level water presentation for classified water cells without inventing ocean bathymetry or changing collision/navigation authority; calibrated land relief remains derived from the shared global surface samples.
- Routed Android spatial action and radial interaction-wheel taps through an explicit completed-touch adapter, distinguishing taps from drags and keeping live spatial controls mounted until an in-progress touch ends.
- Corrected Gothic scrollbar range calculation to match Bevy's computed content/viewport dimensions, clamped wheel and touch scrolling to the same range, and prevented the Options rows host from shrinking its scroll content to the viewport.
- Removed the generic 96%-to-100% scale-in animation from screens and contextual overlays; their presentation now appears at its intended size immediately. Kept the short overlay exit transition and the separate cave-shaft fade traversal intact.
- Moved UI-scale reconciliation to `PostUpdate` before Bevy UI preparation, so viewport-relative spacing and Android touch-target compensation are applied to newly spawned nodes before their first layout rather than correcting them a frame later.
- Updated the spatial streaming and UI presentation references, roadmap, and Rust/Android version metadata to 0.53.102. Physical-device verification remains with the owner.

### v0.53.101: Continuous authored area connectors

- Added optional authored global-millimetre waypoints to same-location area connections. Endpoint positions are resolved independently through each area's transform; paths without waypoints use a deterministic direct segment, and reverse traversal is available only for bidirectional connections.
- Replaced aligned-endpoint-only handoffs with physical connector traversal. The player walks a generated floor corridor with bounded side-wall collision geometry and matching local presentation; collision and visuals stream around the player rather than building a world-scale route mesh. The source area remains active until the destination threshold is physically reached.
- Preserved one global character position and a continuous presentation frame across exterior/interior transitions, including chunk-origin rebasing. Saves retain the connector ID/direction and the character's global position so a mid-passage traversal can be reconstructed. No save-envelope migration was added.
- Bumped Rust and Android metadata to 0.53.101.

### v0.53.100: Autonomous cross-location NPC travel

- Added persistent, deterministic NPC travel state and bounded world-time decisions. NPCs seek safe connected locations when their current location is dangerous, otherwise select exploratory journeys using stable per-NPC destination preferences, and periodically return home through the shortest available directed route.
- Journeys respect route direction, route infrastructure availability, estimated travel time, and existing destination spatial-area blueprints. Departing NPCs leave their local placement; arrivals update narrative location and authoritative actor-to-area ownership, including for areas that have not yet been materialized.
- The rotating scheduler runs on canonical world-time advancement and processes at most 32 due NPC decisions per update; large time skips do not replay missed decisions. NPCs in the player's active narrative location remain under detailed local simulation; background travel does not generate or materialize unvisited areas.
- Added defaulted persistent state without changing the save envelope or introducing old-save migration. Bumped Rust and Android metadata to 0.53.100.


### v0.53.99: Cinematic vertical-shaft traversal

- Added explicit contextual Climb up/down actions for calibrated vertical cave connections, including reciprocal traversal after a shaft has been materialized.
- Shaft activation displays a brief climbing cue, fades the scene to black, switches to the destination's calibrated global endpoint while hidden, then fades back in as the character emerges. Movement and world-time advancement pause during the transition; accidental proximity traversal remains disabled.
- Kept the transition transient and renderer-owned. No save-format, local-map-generator, geography-ruleset, or old-save migration change.
- Bumped Rust and Android metadata to 0.53.99.

### v0.53.98: Walking-driven frontier expansion

- Pending cardinal frontier passages now materialize their deterministic adjacent region, destination location, and world route when the player physically steps onto the passage tile. The existing idempotent materialization and in-place passage upgrade are reused.
- Ordinary established world-route exits remain deliberate interactions; this only changes pending frontier thresholds. No save-format, local-map-generator, or geography-ruleset change.
- Bumped Rust and Android metadata to 0.53.98.

### v0.53.97: Align surface blueprint and threshold coordinates

- Corrected unmaterialized 4 m surface-area entry origins to use the owning location's metric surface projection, including map dimensions, authored offsets, and the actual entry tile.
- Built unmaterialized outdoor residency bounds from the same anchor-centred physical footprint used by materialized surface projections, independent of entry-tile defaults or generator relocation.
- Same-location area-connection checks and transitions now resolve each outdoor threshold's own sampled surface elevation instead of reusing the area's entry height.
- Added a lightweight bilinear global surface-height sampler that reuses the macro-terrain lattice without constructing a complete local surface projection.
- No save-format or existing-save migration change. Full exterior-to-interior collision/navigation continuity and vertical-shaft traversal remain unfinished.
- Bumped Rust and Android metadata to 0.53.97.

### v0.53.97: Integrate Old Shrine's physical exterior threshold

- Split Old Shrine into its existing 32 × 24 interior chamber and a new 25 × 17 outdoor forecourt, retaining one narrative location and its existing world routes.
- Added a reciprocal authored area connection whose interior doorway and exterior threshold tile centres resolve to the same global position at the location anchor's sampled surface elevation. Crossing the threshold switches areas physically without a separate interaction.
- Kept the Black Altar and Fresh Soot discoveries on the primary interior area, preventing location-wide clues from appearing again in secondary area previews.
- Allowed one explicit `default` spatial-area blueprint in content validation, matching the existing default-area seeding contract. Made the shrine's inner threshold tile explicitly walkable.
- No old-save migration or save-format change. New and inherited worlds receive the authored forecourt. Bumped Rust and Android metadata to 0.53.97.

### v0.53.96: Expand the Ashen Gate outdoor footprint

- Expanded Ashen Gate's eastern approach from 64 × 48 to 96 × 64 tiles while retaining the fixed 4 m surface scale.
- Shifted the approach centre to a 320 m eastward offset so its 384 × 256 m bounds meet the primary 256 × 192 m area edge-to-edge, creating a contiguous 640 × 256 m authored footprint.
- Kept global chunk dimensions, the eight-area residency cap, deterministic area identity, and existing-save behavior unchanged. The larger blueprint applies to newly seeded worlds; existing saves are not migrated.
- Bumped Rust and Android metadata to 0.53.96.

### v0.53.95: Physical thresholds and multi-area surface travel

- Physically aligned authored same-location spatial-area connections and cave surface entrances/horizontal passages now activate when the player physically steps onto their reachable threshold tile, entering the connected area without a separate interaction-wheel selection. Unaligned area connections retain their explicit interaction path.
- Surface-area terrain projections, sampled elevations, and global transforms now share each area's authored metric offset from its owning location anchor, providing the spatial foundation for adjacent multi-area outdoor locations.
- Added a generic 64×48 eastern road extension to Ashen Gate. It shares the location identity and surface geography, and the player crosses into it continuously without a separate route exit.
- Kept vertical shafts, ordinary world-route exits, and pending frontier passages interaction-driven; they still require deliberate interaction because vertical locomotion and journey transitions are not represented by these threshold handoffs.
- Advanced LOCAL_MAP_GENERATOR_VERSION from 15 to 16 so surface-area metric offsets participate in deterministic projection and regeneration. Save format remains v11; older generator-version saves are rejected without migration. Bumped Rust and Android metadata to 0.53.95.

### v0.53.94: Integrate continuous surface travel into campaigns

- New and inherited worlds now seed calibrated default spatial-area blueprints for all authored and generated locations with a known physical environment, plus authored extra-area definitions and connections. This is new-world setup only; loading existing saves does not add or migrate spatial areas.
- Ashen Gate and Hollow Market keep their authored layouts while using the global 4 m surface lattice, absolute player positions, Rapier terrain collision, and bounded area streaming. Surface-area generation provenance now recreates those layout overlays deterministically.
- Nearby surface locations are prefetched and activated as the player physically reaches their footprints. Surface-to-surface WorldRoute links remain topology/discovery metadata and no longer create local-map edge exits; explicit interior and frontier passages remain.

### v0.53.93: Restore movement across spatial areas

- Fixed the Rapier adapter to resolve the active cached map and collision geometry by ExplorationSession.area_id, rather than its owning narrative location_id.
- Corrected resident-map exclusion and post-movement map validation to use the active area identity, restoring controller initialization and position commits when the two IDs differ.
- Documented the area-ID cache contract. No save-format change or unit-test expansion.

### v0.53.92: Authored cross-area encounter travel

- Roaming encounters that witness the player crossing an authored same-location area passage now retain the destination area and endpoint as their last-known target.
- Encounters pathfind to the connecting passage, transfer their persistent record to the destination area, and arrive on the nearest valid tile beside its endpoint.
- Preserved encounter identity, health, profile snapshot, action schedule, and original home area across transfers. Searching encounters return through available directed connections when possible.
- Added deterministic shortest-path routing across already-materialized areas, within the existing eight-area and 32-actor world-time budgets.
- Kept unmaterialized blueprints, general NPC/corpse movement, and cross-location/region-scale actor travel outside this encounter-specific system.

### v0.53.91: Unified spatial-world migration

- Replaced persisted generated-terrain snapshots with compact `SpatialAreaGeneration` provenance. Area loads regenerate base terrain and room topology from the current pinned generator, then reapply mutable gameplay state and sparse terrain changes.
- Stored the deterministic area seed, stable original generation key, current generator version, dimensions, layout, entry position, and the world-surface inputs required to reproduce geography-backed outdoor maps, including metric area offsets and persisted route-derived river-crossing targets.
- Bumped the compressed save envelope to v11. The loader rejects older envelope versions and uncompressed legacy JSON before game-state deserialization; no flattened-map, actor-placement, cartography, route, or historical-generator migrations are retained.
- Kept actor-to-area ownership in the world-level registry and runtime `LocalMap.interactables` as a rebuilt projection.
- Completed calibrated cave-area floor collision using topology-derived triangulated meshes, the versioned cave-elevation datum, and persisted area transforms while retaining tile-based visual presentation.

### v0.53.90: Live-memory area residency benchmark

- Extended the authored-area residency workload to retain production-generated local maps and local-surface projections for the active working set, reusing resident areas and evicting them as traversal changes.
- Sampled process RSS while generated area data remains live, alongside CPU and frame-time measurements, so Android/Linux runs can capture a meaningful resident-set peak.
- Kept actual device budget claims pending measured runs on representative desktop and Android hardware.

### v0.53.89: Coarse simulation for inactive areas

- Continued persistent roaming encounter AI in materialized unloaded areas while the world clock advances.
- Added a deterministic rotating budget of eight inactive areas per world minute and 32 due actor decisions per area update, with stable actor ordering and no catch-up bursts.
- Unloaded actors cannot perceive the player; persisted pursuit transitions to searching and return-home behavior using the existing local pathfinding and leash rules.
- At that milestone, encounter movement and awareness remained local to each persistent area; cross-area travel and general NPC AI were deferred.

### v0.53.88: Calibrated cave and interior floor geometry

- Replaced the origin-zero indoor/cave physics frame with an area-relative frame anchored at the calibrated global floor datum and entry tile.
- Generated one welded triangulated floor collider from each area's saved walkable topology, retaining authored obstacle geometry and the existing tile-based visual presentation.
- Applied persisted area tile scale and floor-level offsets to physics movement and collision; cave floors use the independently versioned cave-elevation model's physical passage datum.
- Kept calibrated indoor/cave character positions in global signed millimetres through movement and save synchronization.

### v0.53.87: Resident-area surface projection benchmark

- Extended the authored-area residency benchmark to construct production local-surface projections for each unique selected active area across a multi-position traversal sequence.
- Covers CPU-side macro-geography, climate, shoreline, and river projection at the existing Standard, Stress, and Scaling area dimensions.
- Clarified that persistence I/O, Bevy scene creation, Rapier rebuilds, GPU uploads, and representative device budgets remain outside this benchmark.

### v0.53.86: Authored-area streaming benchmark coverage

- Extended the outdoor residency Benchmark Lab workload to measure deterministic authored-area descriptor construction and bounded selection across 64, 256, and 1,024 candidates at multiple player positions.
- Kept the measurement explicitly planner-scoped; saved-map loading, active surface projection, Rapier collision rebuilds, Bevy entity work, GPU uploads, and representative device budgets remain unmeasured.
- Updated spatial streaming documentation and the roadmap. No gameplay behavior or save format changed.

### v0.53.85: Global-origin presentation and authored-area streaming

- Rebased outdoor terrain relief meshes, authored map tiles and objects, actor sprites, the player sprite, camera, and interaction-wheel anchoring around the player's current global 16 m chunk.
- Removed the former location-anchor movement and presentation cap. Global signed-millimetre coordinates remain authoritative; floating-point coordinates are derived only after rebasing into the nearby presentation or physics frame.
- Added deterministic, bounded runtime residency for already-persisted generic outdoor maps. The eight-area working set pins the active area and excludes authored interiors, underground spaces, and locations without saved maps.
- Combined authored collision blockers and ford/bridge platforms from resident areas inside the active Rapier physics window, including crossing-aware suppression of global water-edge barriers.
- Switched the active exploration map/session frame when the player enters another resident area's walkable footprint, preserving the exact global position and reconciling actor placements from persistent world records.
- Kept residency transient and save-compatible. No neighbouring locations are generated, and no global NPC simulation, unloaded-area AI, or actor ownership migration is introduced.
- Updated spatial system documentation, world-scale design references, roadmap, and Rust/Android version metadata to 0.53.85. Automated CI and owner physical-device validation remain subject to the repository workflow.

### v0.53.84: Production Rapier spatial physics

- Added `bevy_rapier3d 0.37.0` with default features disabled and only the 3D backend enabled. Rapier is confined to the Bevy spatial adapter; the renderer-neutral model and persistence layers remain independent.
- Replaced the live grid-step movement path with Rapier's kinematic character controller, including gravity, ground snapping, slope limits, autostep, and contact sliding. Keyboard and Android virtual-joystick movement now feed the same controller.
- Built a bounded 3 × 3 outdoor collision window (48 × 48 m) from nine globally sampled 17 × 17 heightfields. The shared 49 × 49 vertex grid is welded into a dedicated triangle mesh with internal-edge correction, and uses the same deterministic global sampler and world-owned elevation modifications as surface streaming.
- Added a separate fixed compound collider for primitive local-map walls/water, pillar/table footprints, active encounters, and closed/locked doors, with compound internal-edge correction between touching parts. Calibrated land collision, water-edge barriers without fabricated ocean bathymetry, and authored ford/bridge crossing platforms remain in the terrain window. The terrain mesh and obstacle compound are rebuilt together.
- Added local interior collision using flat 1 m floor cells plus authored walls/water, props, active encounters, and door panels. Interior/underground Y remains local and is not falsely persisted as a global elevation.
- Added chunk-centred, sea-level physics origins. The kinematic body and stitched collider rebase on chunk changes while the authoritative global signed-millimetre position remains unchanged. Physics entities and transient velocity are reconstructed after save/load; they are not serialized.
- Ordered Rapier writeback before camera, sprite, interaction, and save synchronization. The existing pixel-art 2D renderer remains in place.
- Kept the existing location-centred presentation cap at approximately 7.85 km per horizontal axis. Local physics rebasing is in place, but full map/sprite presentation-origin rebasing and multi-area authored content streaming remain separate work.
- Did not enable PBR, debug-renderer, lighting, or shadow features. Real-time shadows remain deferred pending the TEUS Lab mobile shadow investigation.
- Updated spatial system references, architecture/design documents, roadmap, Cargo dependency lock, and Rust/Android version metadata to 0.53.84. Automated and physical-device validation remain subject to the repository's normal CI and owner playtest process.

### v0.53.83: Continuous outdoor traversal beyond local-map bounds

- Extended the persisted local-surface coordinate transform beyond its original rectangle while retaining the location anchor as the projection origin.
- Enabled collision-checked player movement over globally sampled outdoor land beyond the saved local map; ocean, lakes, and river channels remain impassable outside authored local crossing geometry. Outside-map collision does not yet resolve slope, structures, vegetation, or other 3D obstacles.
- Kept the existing bounded active/prefetch terrain window centred on the player's absolute position, and allowed the outdoor camera and elevation projection to follow beyond local-map bounds.
- Restored and saved the active character's absolute global position beyond the local map. The legacy local grid position remains clamped for map-owned systems.
- Preserved local-map ownership of authored props, doors, rooms, encounters, exits, actors, and discoveries. These are not generated or duplicated outside their persisted map.
- Bounded anchor-relative projection to approximately 7.85 km per horizontal axis, leaving room for the full maximum chunk window inside the existing f32 precision limit. Global-origin rebasing and authored multi-area streaming remain future work.
- Reused TEUS's global surface sampler and active/prefetch chunk streamer. TEUS Lab's rolling-window and connected-collider experiment informed the bounded streaming review; its synthetic terrain and Rapier physics were not imported.
- Updated spatial system references, roadmap, changelog, and Rust/Android version metadata to 0.53.83.

### v0.53.82: Gothic scrollbars and Start-screen framing

- Removed the redundant horizontal divider from the Start screen and reused the four existing Gothic corner arches on its fixed panel.
- Added an auto-hidden vertical scrollbar to shared scrollable panels. Its fixed-size diamond thumb tracks the current scroll position and supports mouse/touch dragging and track seeking.
- Added Gothic scrollbar track and thumb assets.
- Updated the UI presentation reference, asset manifest, roadmap, and Rust/Android version metadata.

### v0.53.81: Fine-tune Gothic health-gauge alignment

- Shifted the single blood fill slightly upward and widened it beneath both side rails, keeping its height and straight health-loss edge unchanged.
- Updated the active UI references and Rust/Android version metadata.

### v0.53.80: Correct the Gothic health-gauge frame and fill bounds

- Cleared the baked-in blood from the Gothic gauge frame PNG, leaving its inner channel transparent and preserving the metallic frame.
- Removed the gauge container's opaque dark backing and border so empty health no longer appears as a black rectangle.
- Updated the asset manifest, UI presentation reference, roadmap, and Rust/Android version metadata to 0.53.80.

### v0.53.77: Correct Gothic surface composition and health gauge

- Removed compact-panel atlas frames from full-screen and large scroll surfaces across lifecycle, record, combat, interaction, pause, and world-map interfaces. These surfaces now use their existing dark-stone material, restrained borders, and intentional dividers; compact frames remain for bounded content cards.
- Added a dedicated wide Gothic health-gauge frame with a broader inner channel and matching nine-slice end treatment. Updated the proportional blood fill geometry to match the new channel while preserving right-to-left drain and the underlying health values.
- Recorded generated asset provenance and updated the UI presentation contract.
- Updated Rust and Android version metadata to 0.53.77.

### v0.53.76: Cohesive Gothic screen framing and centered actions

- Applied coordinated compact Gothic panel treatments to the Start, Load, Quit Confirmation, Death, and Life Complete screens while preserving the existing scrollable panel and content-host behavior. Character Creation retains its larger fixed stone frame.
- Added compact Gothic frames and restrained dividers to Inventory Detail, Quest Detail, Meditation, Meditation Result, Chronicle Detail, and Journal Entry screens.
- Framed the Pause surface and World Map with reusable compact Gothic panels; added subtle separators without changing their content or navigation behavior.
- Moved level-up and quest-reward content into individual centered Gothic cards inside the existing scrollable feedback overlay.
- Centered icon-and-label content in standard action buttons, set a 196-pixel minimum width, and widened Start menu actions to 240 pixels. Longer labels continue to grow naturally within the shared group width limit.
- Updated the UI presentation system reference, roadmap, and Rust/Android version metadata to 0.53.76.

### v0.53.75: Refine Gothic dividers and health gauges

- Reduced the Options plain divider while preserving its source aspect ratio.
- Kept the complete, uncropped Character Hub crest artwork and moved it to an absolutely positioned overlay on the panel's top edge, so it no longer consumes content height or pushes the identity line, tabs, and list downward.
- Extended health-gauge blood fill across the full inner channel at maximum health; the empty region now remains on the right as health decreases.
- Removed the numeric current/maximum overlay from health gauges without changing underlying health values or gameplay calculations.
- Updated UI presentation documentation and Rust/Android version metadata to 0.53.75.

### v0.53.74: Gothic UI typography and artwork cleanup

- Bundled the Alegreya variable typeface (weights 400–900) with its full SIL Open Font License 1.1 text; the font is loaded through the mod-aware asset resolver.
- Applied medium-weight Alegreya to UI text and semibold to screen headings.
- Added a restrained near-black glyph contour beneath UI text, capped at two device pixels and without changing text layout or touch-target geometry.
- Removed the unused compact corner crop and its manifest entry because the compact panel atlas already supplies carved corner details.
- Recorded font provenance and licensing in the UI asset manifest and updated the UI presentation documentation.
- Updated Rust and Android version metadata to 0.53.74.

### v0.53.73: Arrow and vertical Gothic dividers

- Extended the shared Gothic divider API with the arrow ornament and both vertical divider variants.
- Added the arrow separator between the conversation heading and scene, and vertical separators between appearance artwork/controls and conversation participants.
- Loaded the vertical variants from independent source rectangles and kept their layout sizing responsive.
- Updated UI system documentation and Rust/Android version metadata to 0.53.73.

### v0.53.72: Compact Gothic panel variants

- Added a reusable nine-sliced compact-panel treatment with four source variants from the supplied small-panels atlas.
- Applied distinct panel treatments to combat actor, event-log, and action surfaces, and to interaction screens without changing their scroll containers or content behavior.
- Updated UI system documentation and Rust/Android version metadata to 0.53.72.

### v0.53.71: Reusable Gothic dividers

- Added a shared Gothic divider primitive with ornate, plain, and crest variants loaded through the mod-aware UI asset resolver.
- Integrated the crest separator into the Character Hub, the plain separator into Options, and the ornate separator into the Developer Console.
- Kept the large ornate panel artwork as a visual reference rather than stretching its central crest and carved details across arbitrary panel dimensions.
- Bumped Rust and Android metadata to 0.53.71.

### v0.53.70: Gothic stone UI foundation

- Integrated the supplied Gothic UI artwork into shared styled buttons, including idle, hover, and selected/pressed sprite states; destructive actions retain their danger treatment through a restrained red tint. Button skins use nine-slice rendering to preserve their carved corners at different widths.
- Added mirrored Gothic corner ornaments to fixed panels and shifted their base surface to a dark stone tone.
- Replaced the shared health-gauge frame with the supplied nine-sliced stone frame. The blood fill remains a separate proportional layer, and current/maximum text and gameplay state remain unchanged.
- Added shared stone, bronze, and highlight theme tokens. Documented the agreed Gothic stonework direction and asset integration boundaries.
- Bumped Rust and Android metadata to 0.53.70. Physical-device visual review remains outstanding.

### v0.53.69: Verdandi defeat and retreat stinger integration

- Updated Verdandi to the published crates.io `0.10` release, which provides the public `MusicStinger::Defeat` and `MusicStinger::Retreat` variants.
- Mapped combat outcomes independently: Victory remains Victory, Defeat plays Defeat, and Fled plays Retreat. Existing CombatStart behavior and music-context transitions are preserved.
- Updated the audio system reference and design integration status. Bumped Rust and Android metadata to 0.53.69.

### v0.53.68: World Map modal layout

- Expanded the World Map modal to use nearly all available screen space, removing the fixed width cap and increasing its usable height.
- Moved the Close action into the top-right header, removed the action row beneath the map, and kept the map viewport as the final expanding element. Essential controls remain visible without relying on scrolling.
- Restored the shared softer overlay tint instead of applying the unusually dark map-specific backdrop.
- The owner built and playtested the modular animated character pipeline and confirmed it is satisfactory; closed the remaining profiling task tracked by #491.
- Updated the roadmap and bumped Rust and Android metadata to 0.53.68.

### v0.53.67: Local NPC knowledge progression

- Added bounded NPC-to-NPC claim exchange during active local exploration. Scheduled hourly conversations require two placed NPCs within four Manhattan tiles and unobstructed line of sight; each actor can participate in at most one exchange per hour.
- Each exchange transfers at most one deterministically selected unreceived claim in each direction. Stable claim IDs and revision-aware updates prevent duplicate propagation and allow higher revisions to correct stale NPC accounts.
- Preserved immediate speaker attribution and original epistemic basis/attribution across retellings. Transmitted claims are treated as hearsay; authored deliberate-deception metadata propagates without exposing a truth label to the player.
- Updated the Casebook to retain earlier versions and append explicitly collected corrections. NPC knowledge remains world-persistent while collected Casebook entries remain character-owned and are not inherited.
- Added serde-defaulted NPC exchange timestamps and claim provenance/revision/deception fields without changing the save-envelope version. Updated NPC behaviour, spatial exploration, content, persistence, and roadmap documentation. Bumped Rust and Android metadata to 0.53.67.

### v0.53.66: Global surface residency benchmark coverage

- Updated the outdoor chunk-residency workload to use the production `GlobalSurfaceSampler` and `SurfaceChunkResidency::reconcile_global` path.
- The eight-window movement run now crosses and continues beyond the legacy local-map edge for each benchmark dimension; the largest stress stage reconstructs a full 17×17 active window entirely outside the 96×64 rectangle.
- Added coverage for the benchmark window positions at all dimensions and the out-of-bounds stress window.
- This improves CPU/process-RSS measurement of global residency; GPU mesh upload/execution/memory and actual device performance still require separate measurements. No gameplay or save-data behavior changes. Bumped Rust and Android metadata to 0.53.66.

### v0.53.65: Global outdoor surface mesh projection

- Added an unbounded map-relative projection transform for global X/Z positions while preserving the existing bounded transform for gameplay and local-map queries.
- Updated projected outdoor chunk meshes to use the unbounded transform, allowing globally reconstructed active chunks beyond the old local-map rectangle to render in the same continuous isometric coordinate frame.
- Preserved exact projected shared-edge positions for adjacent chunks both inside and outside the transitional map bounds.
- Added regression coverage for positive and negative out-of-bounds projection, outside-map mesh creation, and shared-edge continuity.
- Movement, collision, interactions, and local actor placement remain bounded; no save schema, geography ruleset, or generator changes. Bumped Rust and Android metadata to 0.53.65.

### v0.53.64: Global outdoor surface reconstruction

- Added a world-coordinate surface sampler that reconstructs terrain, climate, shoreline, inland-water, and river classifications directly from deterministic macro-geography, without requiring a containing local map.
- Added bounded FIFO caches for macro samples and global four-metre river cells (maximum 289 and 2,048 entries respectively). The underlying river-segment cache rotates after 32 unique watershed query cells, avoiding permanent cache saturation during long journeys. Chunk reconstruction reuses cached geography across overlapping active/prefetch work rather than allocating a new projection per chunk.
- Switched production outdoor chunk residency to the global sampler. Chunks that cross or lie beyond a location's former map rectangle can now produce complete 17 × 17 heightfields, with the existing sparse world-owned elevation edits applied at the same global vertex coordinates.
- Retained the bounded local-map reconstruction API for transitional callers and compatibility tests. Existing movement, collision, tile interactions, actors, and location presentation remain local-map bounded; this increment does not yet enable seamless multi-area traversal.
- Added parity, negative-coordinate determinism, out-of-bounds reconstruction, global residency, and persistent-edit coverage. No save schema, geography ruleset, or dependency changes. Bumped Rust and Android metadata to 0.53.64.

### v0.53.63: Persistent outdoor surface deformation

- Added sparse, world-owned elevation deltas keyed by absolute global one-metre X/Z vertex coordinates. The records are independent of local maps and runtime chunk residency, sorted for deterministic lookup, and remove cleanly when a delta is reset to zero.
- Added save/load compatibility through serde defaults and load-time normalization. Existing saves without terrain edits load unchanged; malformed off-lattice, zero, and duplicate records are normalized deterministically without changing the save-envelope version.
- Applied saved deltas over deterministic generated land heights during heightfield reconstruction. Shared boundary vertices receive identical modifications from either adjacent chunk; unknown ocean bathymetry remains unknown.
- Rebuilt only resident chunks whose inclusive vertex bounds intersect changed records. Active render meshes use matching per-chunk modification signatures, preserving unrelated heightfields and GPU mesh handles.
- Added regression coverage for sparse mutation semantics, old-save defaults, save round trips, normalization, shared seams, chunk eviction/reconstruction, and local invalidation.
- Updated spatial/persistence documentation and roadmap. Bumped Rust and Android metadata to 0.53.63.

### v0.53.62: Projected outdoor terrain meshes

- Rendered existing one-metre outdoor heightfields as projected isometric `Mesh2d` terrain meshes, one per active chunk with complete land geometry. Shared global edge samples project to identical screen positions across adjacent chunks.
- Applied calibrated surface elevation consistently to terrain meshes and corresponding floor tiles, walls, props, passages, points of interest, actors, the player, and interaction-wheel anchoring.
- Added a bounded render-mesh cache keyed by world/geography/surface identity and chunk coordinate. Mesh handles are reused through active/prefetch promotion and released on eviction or surface changes.
- Prefetch-only chunks retain CPU heightfields without creating meshes or requesting GPU uploads. All meshes share one translucent `ColorMaterial`; the existing 2D renderer remains enabled without adding a 3D/PBR pipeline.
- Kept unknown ocean bathymetry out of land geometry and preserved the existing water-tile presentation. Mesh presentation does not become authority for collision, navigation, persistence, or world topology.
- Added regression coverage for exact projected edge continuity, elevation-aware player positioning, and stable active/resident chunk iteration.
- Updated spatial chunk, Benchmark Lab, and roadmap references. Bumped Rust and Android metadata to 0.53.62.

### v0.53.61: Runtime outdoor surface chunk residency

- Added a bounded horizontal active/prefetch residency plan for transitional outdoor surface chunks, using a viewport-derived active window (minimum 7 × 7, maximum 17 × 17) with one additional prefetch ring when the cap allows.
- Added an incremental CPU geometry cache that reuses overlapping heightfields, promotes/demotes chunks between active and prefetch tiers, evicts chunks outside the window, and retains partial map-edge chunks without fabricating missing geometry.
- Updated the outdoor Bevy renderer to instantiate local terrain, walls, props, passages, discovered points, encounters, NPCs, and corpses only for active chunks. NPC/corpse chunk activation uses authoritative global positions when available, with legacy local-tile fallback.
- Added runtime diagnostics for residency counts, geometry coverage, estimated cached payload bytes, and lifecycle deltas.
- Extended Benchmark Lab with an eight-boundary-shift residency workload and routed the spatial-scene frame-pacing workload through active outdoor chunk culling.
- Preserved full local-map and world actor state across chunk eviction. Interiors and underground maps remain on their existing local-scene path.
- This remains streaming within the existing bounded outdoor local map. Prefetch is CPU-side geometry only; the renderer refreshes the active scene subset as a group when the window changes. Continuous multi-area traversal, global actor simulation, GPU mesh residency, persistent chunk modifications, and measured production budgets remain unfinished.
- Added regression coverage for bounded planning, cache reuse/eviction/promotion/demotion, partial edge coverage, active scene filtering, and global actor-position precedence.
- Bumped Rust and Android metadata to 0.53.61.

### v0.53.60: Surface heightfield reconstruction and bounded chunk planning

- Added a renderer-neutral 17 × 17 one-metre heightfield representation for each 16 × 16 m outdoor surface chunk, reconstructed from the existing continuous local-surface projection.
- Shared chunk-edge vertices sample identical global positions, preserving deterministic seam heights across adjacent chunks and generation order.
- Retained ocean samples without inventing bathymetry; land triangles are emitted only where all four cell corners have calibrated surface heights.
- Added a bounded, deterministic 3D chunk-selection planner with separate active and prefetch tiers, a validated active-capacity floor, stable prioritization, and explicit prefetch truncation.
- Added a repeatable Developer Tools Benchmark Lab workload for reconstructing 4, 16, and 36 surface chunks at increasing scales.
- Kept chunk geometry and selection transient. This does not yet load/unload Bevy entities, move actors between chunks, persist geometry modifications, or expand existing local-map bounds.
- Added regression tests for shared heightfield seams, source-map bounds, negative chunk addressing, deterministic ordering, capacity validation, and prefetch limits.
- Bumped Rust and Android metadata to 0.53.60.

### v0.53.59: Persistent global position for the active character

- Added an optional absolute global position to the active character, preserving compatibility with existing saves and character creation.
- Synchronized continuous sub-tile outdoor movement to signed-millimetre global coordinates and calibrated surface elevation.
- Restored a matching saved global position to the same continuous local position when re-entering its outdoor location.
- Preserved the active character's global position on their persistent corpse record when death occurs.
- Kept interiors and underground maps on their local representation until their vertical mappings are calibrated.
- Added regression coverage for character save compatibility, sub-tile position round trips, out-of-bounds positions, and surface-height mismatches.
- Bumped Rust and Android metadata to 0.53.59.

### v0.53.58: Persistent global positions for outdoor actors

- Connected NPC and corpse global-position fields to generic outdoor local maps.
- Lazily initialized missing global positions from persisted tile-centre placements using calibrated surface elevation.
- Resolved existing global positions back into local placements when in bounds and valid, without relocating actors onto unrelated cells.
- Preserved legacy local placements for actors without global positions and retained the existing local representation for interiors and underground maps.
- Added regression coverage for global/local round trips, actor placement reconciliation, out-of-bounds handling, and legacy fallback.
- Bumped Rust and Android metadata to 0.53.58.

### v0.53.57: Fixed-metric local surface projection

- Established a fixed 4,000 mm (4 m) horizontal scale for transitional outdoor local-map tiles.
- Made map dimensions determine physical bounds, with continuous local millimetre offsets mapping to global X/Z positions around the persisted macro anchor.
- Sampled terrain elevation and river geometry against the same metric projection, including non-integer macro-sample half-extents for custom map dimensions.
- Kept location `footprint_radius_samples` as placement/clearance metadata instead of using it to stretch or resize local maps.
- Added regression coverage for default and World Lab map extents, sub-tile positions, metric sampling bounds, and route-edge projection.
- Advanced the local-map generator version to 14 and bumped Rust and Android metadata to 0.53.57.

### v0.53.56: Physical surface elevation calibration

- Calibrated normalized surface elevation to physical height above sea level: Q16 +1.0 is 5,000 metres, with deterministic nearest-millimetre conversion.
- Added a separately versioned surface vertical-scale contract and checked macro-sample position construction using the calibrated height.
- Mapped zero to sea level and kept negative elevations as ocean classification; no ocean-floor depth is inferred. Underground strata and interior floor heights remain uncalibrated.
- Added regression coverage for endpoints, midpoint, rounding, invalid values, negative macro coordinates, underground rejection, and coordinate overflow.
- Preserved deterministic geography output, GEOGRAPHY_RULESET_VERSION, and existing save data.
- Bumped Rust and Android metadata to 0.53.56.

### v0.53.55: Persistent global positions for world actors

- Added optional absolute global 3D positions to persistent NPC and corpse domain records, using signed integer millimetres on all three axes.
- Added explicit mutation methods that avoid reporting unchanged positions as updates.
- Added regression coverage for exact position round-trips, idempotent assignment, clearing, and backward-compatible deserialization when older records omit the field.
- Kept current location IDs and saved local-map tile placements intact. No positions are fabricated from local grid tiles, macro terrain elevation, or underground strata.
- Documented that the production local-scene path still consumes map-local placements; global-position-driven geometry, actor streaming, and terrain-height calibration remain future work.
- Bumped Rust and Android metadata to 0.53.55.

### v0.53.54: Metric macro-geography coordinates

- Calibrated each horizontal macro-geography sample cell to 32 metres, with sample centres at a 16-metre offset from their cell's lower corner.
- Established the physical extent of a 256 × 256 macro-geography region-coordinate partition as 8.192 km × 8.192 km, independent of the 16-metre cubic spatial-chunk grid.
- Added checked conversion from surface macro coordinates to global reference-plane positions and exact macro-cell addressing from signed-millimetre world positions, retaining within-cell offsets and vertical height.
- Used Euclidean division for negative positions and added regression coverage for positive/negative boundaries, round-trips, malformed offsets, partition extents, underground-stratum rejection, and signed overflow.
- Kept physical calibration separate from deterministic terrain generation, GEOGRAPHY_RULESET_VERSION, save data, terrain elevation, and underground depth. No existing world or map is migrated or regenerated.
- Bumped Rust and Android metadata to 0.53.54.

### v0.53.53: Local spatial coordinate frames and rebasing

- Added an exact runtime spatial origin and signed-millimetre local positions, with checked global-to-local and local-to-global transforms.
- Added chunk-local position conversion back to exact global coordinates without floating-point arithmetic.
- Added a guarded conversion to f32 world units. The current helper rejects local offsets beyond eight kilometres per axis so millimetre-scale resolution is retained; callers must re-origin before exceeding that range.
- Added regression coverage for rebasing identity, positive/negative offsets, signed overflow, chunk-local bounds, and the f32 precision boundary.
- Kept local origins transient and renderer-neutral; no persistent chunk state, save migration, geometry generator, or streaming runtime was introduced.
- Bumped Rust and Android metadata to 0.53.53.

### v0.53.52: Global spatial coordinates and chunk addressing

- Added a renderer-independent 3D global-position contract using signed integer millimetres, with X/Z horizontal axes and Y vertical.
- Added fixed 16-metre cubic chunk coordinates and lossless position/address conversion using Euclidean division, including negative coordinates, exact boundaries, and checked overflow behavior.
- Calibrated the initial chunk dimension against TEUS Lab's one-metre grid and 8×8-metre scene scale. This is a coordinate/layout baseline, not a claim of measured desktop or Android streaming performance.
- Kept chunk addresses separate from macro-geography regions, named locations, renderer state, and persistence ownership. No parallel chunk save store or save-format migration was added.
- Clarified that legacy local maps are migration inputs only; preserve consequential world state without making their container or one-map-per-location model a target constraint.
- Added focused tests for metric scale, three-axis addressing, positive/negative boundaries, extreme signed coordinates, checked neighbors, malformed offsets, and serialization round-trips.
- Bumped Rust and Android metadata to 0.53.52.

### v0.53.51: Authored knowledge claims and testimony foundation

- Added a reusable, content-authored knowledge-claim contract with globally stable claim IDs, shared subject IDs/titles, statements, and explicit epistemic basis (direct observation, hearsay, or inference). Hearsay requires named attribution; provenance is not treated as a truth score.
- Added mod-aware claim merging and validation for duplicate IDs, incomplete claims, hearsay attribution, and consistent subject titles.
- Persisted NPC-held claims and reconciled newly authored claims into existing saves idempotently. Added authored conflicting interpretations of the Ashen Gate tracks from Bram and Mira.
- Added explicit conversation collection into the current character's Casebook, preserving the statement snapshot, source NPC, basis, attribution, and collection time. Claims sharing a subject are presented together for comparison; no account is automatically declared correct.
- Extended manual deductions with all-of/any-of claim prerequisites, allowing physical evidence and conflicting accounts to jointly unlock a player-recorded conclusion. The Ashen Gate example requires both claims and the Dead Road evidence before the player can record its direction.
- Added compatibility defaults and regression coverage for legacy NPC content/saves, claim validation, idempotent seeding, explicit transfer, provenance, Casebook presentation data, and successor inheritance boundaries.
- Kept general rumor propagation, dynamic corrections, deceptive claims, and NPC-to-NPC communication outside this increment.
- Bumped Rust and Android metadata to 0.53.51.

## v0.53.50: Graceful Android audio shutdown

- Routed Android Quit through Bevy's normal `AppExit` flow instead of finishing the Activity while the Bevy app and Verdandi's endless music source remained active.
- Immediately paused music and muted Verdandi's music, effects, and ambience output paths before Activity teardown; the Activity is now finished only after the exit signal is observed.
- Qualified the audio-manager sibling-module calls from lifecycle handling so Android builds resolve the shutdown helper correctly.
- Added regression coverage for the Verdandi shutdown controls and documented the Android lifecycle sequence.
- Bumped Rust and Android metadata to 0.53.50.

### v0.53.49: Expanded Benchmark Lab performance suite

- Added a spatial-scene rendering workload that generates a disposable local map and presents it through the production Bevy spatial renderer, including terrain, walls, props, passages, points of interest, actors, and the player.
- Added asset-loading/preparation workloads using the existing mod-aware PNG resolver and decoder. Samples cover 3, 6, or 9 real spatial assets and remove temporary image handles after each operation.
- Added Linux/Android process RSS sampling with per-stage baseline, sampled peak, and final values. The UI identifies unsupported process-memory targets rather than estimating values.
- Preserved bounded warm-up and measurement stages. Spatial-scene results distinguish one-time map preparation CPU time from steady rendered-frame pacing.
- Added explicit capability reporting for GPU timestamp timing, per-process GPU memory, and allocator traffic. These remain unavailable; no fabricated estimates or global allocator replacement were introduced.
- Added automated coverage for workload selection, spatial-scene lifecycle/position restoration, scene sample aggregation, asset workload scale planning, and procfs RSS parsing.
- Updated Benchmark Lab, architecture, and roadmap documentation; bumped Rust and Android metadata to 0.53.49.

### v0.53.48: On-device developer Benchmark Lab

- Added a Benchmark Lab to Developer Tools with repeatable Standard, Stress, and three-stage Scaling profiles.
- Benchmarked the shared RGBA character-atlas compositor, deterministic local-map generator, and connected world-graph generator using the real runtime code paths.
- Ran one workload sample per frame after bounded warm-up samples, avoiding a long synchronous batch that would freeze the interface.
- Reported min/average/median/p95/max CPU timings and observed frame pacing, including average FPS and the FPS equivalent of the slowest sampled frame (not a statistically meaningful 1% low percentile).
- Documented the distinction between workload CPU timings and application frame pacing. GPU timing, GPU memory, and total process memory remain outside the tool's measurements.
- Added renderer-neutral tests for profile plans, selection order, and statistical aggregation.
- Bumped Rust and Android metadata to 0.53.48.
- Aligned Android NDK cross-linker API levels with the Gradle `minSdk` (31), making the AAudio platform library available without changing the supported device floor.

### v0.53.47: LRU-bounded spatial character cache and profiling

- Replaced the fill-once character atlas cache with a 128-entry least-recently-used cache. Cache hits refresh recency, and new appearance combinations can evict stale lookup entries after the cache reaches capacity.
- Kept cache eviction separate from active actor presentation: sprites already using a composed atlas retain their own image handles until their scene entities are removed.
- Added per-scene diagnostics for composition requests and requested layer counts, cache hits/misses, successful compositions, evictions, failures, cache occupancy, estimated resident RGBA bytes, and total/maximum CPU composition time.
- Added renderer-neutral regression tests for least-recently-used eviction, recency refresh on reads, replacement behavior, and zero-capacity handling.
- Documented a repeatable desktop/Android profiling procedure. Actual representative device measurements remain outstanding and are still required before increasing the number of character layers or effects.
- Bumped Rust and Android metadata to 0.53.47.

### v0.53.46: Authoritative equipment and corpse appearance snapshots

- Added persistent equipped-item references keyed to existing inventory instance IDs, with one item per authored slot and replace/unequip behavior that never duplicates or deletes the underlying inventory item.
- Added validated, mod-mergeable equipment definitions mapping exact item names to stable equipment IDs, slots, and explicit character-part IDs. Only two unambiguous Echoes of Depth items are mapped initially: Stagebound Mask and Ashen Pick.
- Added Equip/Unequip inventory detail actions and equipped-state labels; items without an authored equipment mapping remain ordinary inventory.
- Connected equipped part IDs to the existing spatial character compositor without randomizing them or granting automatic combat-stat bonuses.
- Death now transfers inventory and equipment ownership into one corpse and snapshots stable appearance IDs, conditions, draw layers, slots, and placeholder colours. Corpse rendering uses the saved layers as a static, subdued silhouette and preserves geometric fallbacks when mod assets are unavailable.
- Recovering remains returns former equipment as ordinary inventory; it is not automatically equipped by a successor. Quest consumption and developer item removal clear affected equipment references.
- Added coverage for explicit layer resolution, slot replacement, equip/unequip, mapping validation/mod merging, corpse snapshots, recovery/inheritance boundaries, save round-trips, and legacy defaults.
- Kept the existing version-4 save envelope; all new character/corpse fields default safely for older saves. Bumped Rust and Android metadata to 0.53.46.
- Equipment in this increment changes appearance and slot ownership only; stat modifiers, dedicated downed-pose artwork/animation, and platform profiling remain future work.

### v0.53.45: Local witness reports and Casebook provenance

- Added structured NPC-owned first-hand reports for persistent spatial encounter defeats, restricted to witnesses within eight Manhattan tiles and clear door-aware line of sight.
- Stored witness identity, encounter/event details, location, direct-sight provenance, and absolute world observation minute on the NPC; same-location presence alone does not grant knowledge.
- Added an explicit dialogue response to collect unshared accounts into the current character's Casebook, with source and observation day displayed. Repeat collection does not duplicate reports.
- Kept NPC reports world-persistent while collected Casebook entries remain character-owned and are not inherited by successors; a successor may ask the original NPC for the account again.
- Added regression coverage for range, blocked sightlines, explicit transfer, NPC persistence, successor inheritance boundaries, Casebook display, and legacy-save defaults.
- Kept rumor propagation, contradictory/deceptive testimony, and broad NPC memory simulation deferred.
- Bumped Rust and Android metadata to 0.53.45.

### v0.53.44: Manual investigation and Casebook deductions

- Added authored, manually recordable conclusions with stable IDs and character-owned persistence; successors do not inherit a predecessor's deductions.
- Extended clue prerequisites with mandatory evidence, alternative evidence branches, and conclusion gates, including graph-wide reference and cycle validation.
- Added a Casebook Character Hub tab for known evidence, available deductions, and recorded conclusions; recording a deduction synchronizes matching quest objectives.
- Expanded the opening investigation with alternate routes through Ashen Gate or Charred Watchtower that converge at Hollow Market, then require explicit conclusions before the Old Shrine altar can be examined and its quest evidence completed.
- Kept existing saves compatible through defaulted character and POI fields; no save-envelope migration is required.

### v0.53.43: Persistent local roaming encounters

- Added optional data-driven stationary/roaming behaviour profiles with validated detection range, home-leash radius, and world-time decision interval.
- Persisted movement, awareness, last-known player position, home position, and next decision time on existing local encounter records; older saves and content default to stationary behaviour.
- Added deterministic bounded local roaming, line-of-sight detection, pursuit and searching, with one-step BFS navigation that respects terrain, props, occupied cells, exits, and door state.
- Integrated encounter decisions with active local exploration time only, with no catch-up bursts or off-screen simulation; map updates are copied to authoritative world persistence immediately.
- Added return-home pathfinding after pursuit/search so actors that leave their roaming leash recover before wandering resumes.
- Defined terminal-by-default lifecycle: defeated records retain their spawn-group reservation, while later threats require separate authored encounter groups/events. Inactive maps defer roaming; reactivation applies at most one due decision per actor and reschedules from current world time without catch-up replay.
- Added a roaming Rootbound Stalker profile and regression coverage for save compatibility, pathfinding, deterministic roaming, perception, pursuit/search, mod override precedence, and content validation.
- Kept automatic respawn/replenishment, cross-location roaming, general NPC decision-making, and real-time spatial combat outside this increment.
- Bumped Rust and Android metadata to 0.53.43.

### v0.53.42: Modular character anatomy layers

- Added a dedicated `spatial_appearance` selection mode for anatomy that belongs in spatial actors but not dialogue portraits.
- Expanded the bundled catalogue with independent arms and legs layers; the existing body placeholder now represents the torso rather than duplicating the legs.
- Added deterministic NPC anatomy selection on a separate seed stream, preserving existing portrait choices; player anatomy IDs are explicit and persisted through character creation.
- Kept all anatomy layers on the shared 32×48 directional idle/walk atlas, common ground baseline, mod-aware asset contract, and generated placeholder fallback.
- Added validation and tests for portrait isolation, stable player/NPC selection, layer ordering, anatomy geometry, and creation-screen selection.
- Implemented in [PR #564](https://github.com/Golden-Bastion/the-ever-unfolding-saga/pull/564).
- Bumped Rust and Android metadata to 0.53.42.

### v0.53.41: Modular animated character foundation

- Extended the stable-ID character-part catalogue with optional spatial atlases, placeholder colours, and explicit appearance/condition/explicit selection modes.
- Added renderer-neutral deterministic RGBA source-over composition and generated geometric placeholder layers aligned to the existing 32×48, 6×8 directional idle/walk atlas contract.
- Reused player appearance selections and deterministic NPC/hostile identities in spatial rendering; condition overlays now follow exact authoritative character condition names.
- Added bounded composed-atlas caching, mod-aware spatial asset loading, dimension/format fallback, and retained whole-character sprite fallbacks.
- Documented the placeholder-first visual-development policy and moved authored environmental/character art into the non-blocking backlog (#561). Equipment-state and corpse-snapshot integration is tracked separately in #562.
- Added tests for deterministic layer selection, explicit/condition modes, alpha composition, atlas alignment, placeholder generation, mod overrides, and invalid references.
- Implemented in [PR #563](https://github.com/Golden-Bastion/the-ever-unfolding-saga/pull/563); equipment/corpse state follow-up is #562.
- Bumped Rust and Android metadata to 0.53.41.

### v0.53.40: Realistic gameplay audio integration

- Connected spatial movement to Verdandi's Realistic footstep generator. Footsteps are paced by distance travelled and selected from local terrain/biome, including shallow-water splashes.
- Added semantic combat audio requests for weapon draw, strike contact, guard/block contact, player damage, and weapon sheathing on victory or retreat. The Realistic family is selected exclusively; TEUS does not use Verdandi's Retro family.
- Added a bounded gameplay-event queue and retained generated PCM clips for their playback lifetime, keeping gameplay rules separate from Verdandi playback and mixing.
- Added a world-seeded, crossfaded Realistic wind loop for active outdoor exploration. The prepared clip is cached per world and uses Verdandi's keyed ambience loop/fade controls.
- Did not connect rain: the current climate model exposes precipitation potential, not dynamic weather. Rain playback awaits dynamic weather; additional water/fire/cave/wildlife/settlement ambience generators are tracked in Verdandi issue #45; non-contact weapon swings are tracked in #46. Defeat/retreat musical stingers remain missing from the 0.9.0 API; follow-up work is tracked in issue #47 (after #21 was closed without those variants).
- Added automated coverage for bounded semantic cue queuing, terrain/biome footstep selection, and ambience-loop crossfade continuity.
- Bumped Rust and Android metadata to 0.53.40.

### v0.53.39: Verdandi 0.9.0 unified audio integration

- Updated the Verdandi dependency from 0.6.0 to the released 0.9.0 commit.
- Removed TEUS's separate Bevy one-shot/loop cue queue, AudioPlayer spawning, AudioSink gain routing, and custom ambience lifecycle. Verdandi now owns music, effects, ambience, procedural generation, mixing, and playback through its unified Bevy controller.
- Routed independent music, effects, and ambience preferences to Verdandi's three audio buses. Existing two-value settings files remain compatible; ambience defaults to 80%.
- Kept game-state-to-music-context mapping and the existing combat-start/victory stingers. Procedural sound families are available, while gameplay event and location-ambience triggers remain to be connected.
- Kept defeat/retreat and extensible event stingers tracked in Verdandi issue #21 at the time; the missing API follow-up is now tracked in issue #47. Issues #19 and #20 are complete.
- Aligned cache warm-up with PR validation by installing Linux ALSA development headers required by Verdandi's Bevy audio output backend.

### World clock pacing

- Increased active local-exploration clock speed from one in-game minute per five real seconds to one per three real seconds. This yields three real minutes per in-game hour, 72 minutes per day, 8h24m per week, and 18 days 6 hours per 365-day year.
- Kept meditation, action costs, and route travel on the shared in-game-time advancement path; meditation recovery remains based on elapsed in-game time.

### v0.53.38: Verdandi-backed audio foundation

- Integrated the Verdandi procedural-music plugin, pinned to a reviewed repository commit and Bevy 0.20-compatible API.
- Added state-driven music contexts for title, exploration, settlement, danger, and combat. Contexts select deterministic world-seeded presets and arrangement intensity; Verdandi handles continuous playback and two-second preset crossfades.
- Wired combat-start and victory musical stingers without coupling audio playback to combat-resolution rules. Defeat/retreat and extensible event stingers were tracked in Verdandi issue #21 at the time; that issue was later closed without the variants, so the missing implementation is now tracked in issue #47.
- Added persistent, independently configurable music and sound-effects volume preferences with an Audio tab in Options.
- Added a host-owned Bevy audio cue queue for one-shot effects and looping ambience. No sound assets are bundled; selecting compatible, redistributable assets and recording provenance remain future work.
- Documented the ownership boundary: Verdandi handles procedural music, while Bevy handles host-supplied non-musical audio. Follow-up API/scope work was tracked in Verdandi issues #19–#21; the missing defeat/retreat variants now have a replacement follow-up in issue #47.
- Added automated coverage for audio preference bounds, category independence, Options navigation, and music-context mapping.

### Underground geological material foundation

- Added a deterministic, renderer-independent underground material sampler with three stylized families: pale granite, veil slate, and cinder basalt.
- Combined broad, regional, and fine spatial fields with a restrained depth influence to produce coherent formations that vary horizontally and between underground strata.
- Exposed relative hardness and fracture descriptors for future material-aware systems; these are game-design values, not physical measurements or active mining mechanics.
- Kept geological sampling independent from cave topology: solid rock, chambers, and passages receive the same material-field treatment at matching coordinates.
- Added coverage for surface/underground boundaries, deterministic seed and depth variation, all material families, region-seam sampling order, and material descriptors. No save schema, geography ruleset, cave connectivity, or local-map generator version changed.

### Underground geological material presentation

- Added the first spatial-renderer integration for the deterministic underground material field. Each cave location resolves its material from the persisted underground geography anchor and world seed; the sampler remains independent from cave topology.
- Integrated the existing six-cell geology tile sheet as a 48×24 sprite atlas: pale-granite, veil-slate, and cinder-basalt floor tiles plus matching raised-rock ledge tops. Material selection is driven by the underground geology sample, not gameplay terrain rules.
- Mechanically reduced the supplied sheet to a compact 48-entry RGBA palette when re-encoding the PNG; the original six-cell layout is retained, and no new stone artwork was generated.
- Retained the existing isometric wall-face art and its material palette, along with discovered/undiscovered shading. The generic rubble and masonry art remain safe fallbacks when the optional geology atlas is absent or invalid.
- Added sparse deterministic fracture/outcrop accents on discovered wall and rubble tiles. Details are transient, non-colliding, capped per map, and avoid entrances, actors, props, encounters, and points of interest.
- Added renderer tests for underground texture selection, material/discovery palettes, and deterministic location-specific detail placement. No save schema, geography ruleset, cave connectivity, or local-map generator version changed.
- Larger geological formation silhouettes and richer cave-wall structures remain future work.

### Cave transition artwork

- Added the optional transparent six-cell cave-transition atlas, validated as 96×96 pixels with 32×48 cells.
- Rendered natural cave entrances, vertical shafts, and natural cave passages from their dedicated atlas cells, sized against the current player sprite dimensions.
- Kept ordinary routes on the existing `passage.png` marker and retained it as the fallback when the cave atlas is missing or invalid. The other three atlas cells remain reserved for future variants.
- Added regression coverage for atlas dimensions, all six transparent sprite cells, and the three cave-exit category mappings. No cave topology, interaction, persistence, or save-format behavior changed.

### Macro-geography surface presentation

- Carried authoritative elevation, mountain-ridge strength, moisture, and shoreline adjacency through the bounded local-surface projection for renderer use.
- Added elevation/ridge relief shading, shallow-water coastal tinting and shoreline accents, deterministic sparse vegetation for suitable biomes, and rocky ridge details.
- Bilinearly interpolated continuous elevation, ridge-strength, moisture, and shoreline-influence values across the bounded projection grid, while preserving nearest-sample biome, water, barrier, river-width, and directional shoreline classifications.
- Changed coastal water and land-edge treatment to blend gradually across the local projection instead of applying one full-strength tint to every coarse shoreline sample.
- Kept environmental details non-colliding and bounded to 256 detail anchors per local map. They are transient presentation only; no save data, geography ruleset, or local-map generator version changed.
- Dedicated terrain/water artwork, finished mountain and vegetation silhouettes, and dedicated underground geological artwork remain future work.

### Neighboring-region continuity regression coverage

- Added cross-chunk regression coverage across positive and negative region boundaries for terrain, mountain uplift, climate, shoreline adjacency, watershed, and composed surface-water classification.
- Re-evaluated the same border samples in reverse order and verified region-local/global coordinate round trips, ensuring chunk ownership and visitation order do not alter derived geography.
- Verified that both sides of every tested shared edge report reciprocal shoreline adjacency. No generation algorithm, save data, or geography ruleset changed.

### Route infrastructure state and availability

- Added persistent world-owned route infrastructure records for roads, trails, fords, bridges, ferries, and mountain passes, attached to stable route IDs and optional crossing indices.
- Separated construction state, operational condition, access policy, and optional ownership. Unowned infrastructure can be built and operational; ownership does not imply access.
- Built bridges and ferry services now require matching, operational, public infrastructure records before physical travel or known-route fast travel can use their crossings. Natural fords and mountain passes remain possible without constructed records; legacy combined river crossings retain their prior behavior. Older saves default to an empty registry, so previously traversable bridge/ferry requirements now remain blocked until explicit infrastructure records are supplied rather than treating old route metadata as proof of construction.
- Unified infrastructure availability checks across passage interactions, physical travel, World Map reachability, and known-route pathfinding. Removing a route also removes its dependent infrastructure records.
- Added backward-compatible empty defaults for older saves and automated coverage for persistence, unowned infrastructure, access/condition states, bridge/ferry requirements, route cleanup, and direct/fast-travel consistency. No save-format version bump is required.
- Construction interfaces/material costs, maintenance/repair, ownership transfers, and permission resolution are deferred to v0.55.x so they can reuse the shared resource/inventory/work and social/authority foundations; see the topology, livelihoods, and social-influence design records.

### Established-world compatibility regression coverage

- Strengthened the legacy geography embedding fixture with saved terrain edits, tile discoveries, discovered/interacted points of interest, persistent props, and an established passage; the migration must leave the complete local map unchanged.
- Added coverage proving authored location IDs and exact macro-geographic anchors are applied when first embedded and are not moved by later content changes.
- Expanded assertions for stable route identity, endpoints, direction, history, runtime IDs, and the `next_id` boundary. No migration behavior or save format was changed.

### Spatial-first interaction documentation alignment

- Removed obsolete dashboard-era descriptions of optional location-level Explore actions and detached direct actions from the topology and spatial-gameplay design specifications.
- Clarified that locations are experienced through spatial local areas, nearby NPC interactions such as Talk are contextual, future Trade belongs in that same in-world interaction flow, and Meditation remains in the spatial pause menu under its existing safety rules.
- Removed the obsolete exploration-policy and local-exploration-availability tasks from the v0.53.x remaining-work roadmap.

### v0.53.37: Route-specific local river crossings

- Projected persisted river-bank midpoint targets now select their own nearest feasible local ford/bridge spans, including multiple route crossings on one connected river component.
- Targets selecting the same span share it, and intersecting spans retain both runs; components without route targets retain one deterministic fallback crossing. Incomplete channels and runs without two fitting land banks remain blocked.
- Added regression coverage for multiple distinct targets on one component, input-order independence, duplicate targets, and untouched river tiles between crossings.
- Advanced the local-map generator version from 12 to 13. Established maps remain unchanged; no save-format or geography-ruleset version change is required.
- Bumped Rust and Android metadata to 0.53.37.

### v0.53.36: Authored local passage anchors

- Added per-destination authored local-map passage placements using a compass edge and normalized Q16 offset, avoiding dimension-specific tile coordinates.
- New passages resolve to the nearest valid, reachable tile on the authored edge; normalized placements override legacy side-only `exit_sides` preferences, which remain supported as a fallback.
- Updated Ashen Gate campaign content to demonstrate exact normalized edge anchors and added validation/coverage for declared destinations, preference precedence, legacy defaults, and both ends of the playable edge.
- Established passage IDs and positions remain unchanged; no save-format or local-map generator version change is required.
- Bumped Rust and Android metadata to 0.53.36.

### v0.53.35: Active spatial world clock

- Added a continuous campaign clock during active local exploration at one in-game minute per five real-world seconds, including while the player stands still.
- Pauses world-time accrual outside the active local map and during pause/gameplay menus, interaction overlays, combat, and route transit; World Lab sandbox time remains isolated.
- Persists the minute remainder within the existing two-hour time point, preserving action and route time costs as additive advancement through the shared world-time logic.
- Updates the spatial HUD to show HH:MM and interpolates celestial position between the existing two-hour sky anchors.
- Added coverage for pacing, active-session gating, two-hour accumulation, additive action costs, and old-save defaults. No save-format version change is required.
- Bumped Rust and Android metadata to 0.53.35.

### v0.53.34: Terrain-aware route travel time

- Added deterministic travel estimates from persisted route distance, existing elevation/ridge cost, up to 16 biome samples, and explicit mountain-pass, ford, and ferry delays.
- Geography-backed routes now advance world time according to their estimated cost. Legacy routes without usable geography retain the four-hour minimum.
- Physical passage travel and known-route fast travel use the same route estimate; fast travel now chooses the least-time discovered path rather than simply the fewest hops.
- Known World Map destinations display their total estimated travel duration. Arrival events, threat interruptions, history, quest synchronization, and per-hop turn advancement remain in place.
- Added automated coverage for distance/terrain/crossing estimates, elapsed-time application, least-time path selection, and duration labels.
- No persistent schema, save-format, geography-ruleset, or local-map generator version change is required.
- Bumped Rust and Android metadata to 0.53.34.

### v0.53.33: Hybrid world discovery

- Added world-persistent regional surveys. Visiting a location reveals a broad overview of its region's deterministic macro-geography without exposing exact local terrain or landmarks.
- Local route passages become known only when their exit tile enters the existing revealed-tile area. The World Map now hides undiscovered routes and their destinations.
- Known-route fast travel requires every route in the path to be discovered, in addition to the existing visited-location and infrastructure requirements.
- Added a one-time migration that preserves the previous known-route behavior for existing saves. New cartography state uses backward-compatible defaults; save format, geography ruleset, and local-map generator versions remain unchanged.
- Added automated coverage for progressive passage revelation, route-gated fast travel, persistent cartography state, and legacy migration.
- Bumped Rust and Android metadata to 0.53.33.

### v0.53.32: Terrain-aware physical route journeys

- Physical use of a geography-backed route now begins with a short transient panorama derived from its persisted macro path and viewed in the direction travelled.
- The renderer samples at most 16 evenly spaced path positions and distinguishes water, coast, desert, forest/taiga, tundra, open country, relative valleys, and mountain terrain with colored placeholder silhouettes.
- Exact resolved river ford, bridge, and lake ferry scenes continue after the terrain panorama. Known-route fast travel remains unchanged and skips the physical-travel presentation.
- Added automated coverage for bounded deterministic sampling, forward/reverse ordering, and distinct landscape placeholder categories.
- No save-format, macro-geography ruleset, or local-map generator version change is required.
- Bumped Rust and Android metadata to 0.53.32.

### v0.53.31: Macro-route connections meet local geography

- New outdoor-map route exits use the first/last persisted macro-route segment to intersect the location's aspect-ratio-aware footprint. New exits are placed deterministically near that exact normalized edge position; authored compass-side overrides and established passage positions remain authoritative.
- Exact persisted river-bank midpoints are projected into the corresponding local surface map. When a route crossing falls inside that footprint, local ford/bridge selection prefers the nearest feasible span on the same river component; unrelated components retain their deterministic fallback.
- Destination arrivals now use the matching reciprocal route passage when one exists. One-way arrivals on newly generated maps prepare a safe corridor from the projected inbound edge; arrivals on established maps use only existing walkable paths and never rewrite saved terrain.
- Route and frontier passage corridors on maps containing water use bounded deterministic pathfinding. They may carve non-water terrain and cross existing fords/bridges, but never convert water into floor or bypass closed doors; if no physical connection exists, the passage is not added.
- Added automated coverage for footprint-edge projection, exact Q16-to-tile projection, route-prioritized local crossings, reciprocal and one-way arrivals, and water barriers with and without a ford.
- Advanced LOCAL_MAP_GENERATOR_VERSION from 11 to 12. Established saved maps and passage positions are preserved; no world save-format or macro-geography ruleset change is required.
- Bumped Rust and Android metadata to 0.53.31.

### v0.53.30: Route-specific river crossings and travel enforcement

- Route transitions sequence verified river crossings as provisional ford or bridge scenes, oriented from exact persisted Q16 bank pairs. Existing ferry scenes remain for verified lakes; mixed routes present all resolved crossings in travel order.
- Route travel rejects open-ocean crossings, unresolved/survey-required water, lakes without verified shores, and new rivers without verified banks. Legacy FordOrBridge river records remain traversable.
- Known-route fast travel applies the same requirements and excludes blocked route edges, allowing an alternate explored route where one exists.
- Contextual passage labels distinguish ferry/river transitions and explicitly identify unavailable crossings.
- Added tests for resolved crossing order, incomplete infrastructure, legacy behavior, and direct/fast-travel enforcement.
- Crossing scenes are transient; no save-format or local-map generator version change is required.
- Bumped Rust and Android metadata to 0.53.30.

### v0.53.29: Ferry landing and crossing scenes

- Resolved lake crossings with stable lake identity and both verified Q16 shores now identify their local-map route passage as a ferry landing. The interaction prompt explicitly offers boarding rather than presenting it as an ordinary passage.
- Using a ferry landing plays a transient three-stage boarding, crossing, and landing scene before applying the existing authoritative world-route travel. Routes crossing multiple lakes play one short crossing sequence per resolved lake, ordered from the character's current endpoint.
- The cutscene's provisional colored shoreline, water, and boat shapes orient horizontally or vertically from the exact shore pair. Movement and other spatial input are suspended during transit; normal fast travel remains unchanged.
- Routes without a complete verified shore pair do not receive a fabricated ferry landing scene and retain their existing route behavior.
- Added automated coverage for endpoint-relative crossing order, filtering unresolved lake crossings, and ferry-specific interaction labels.
- Ferry presentation is transient and renderer-owned; no save-format, geography-ruleset, or local-map generator version bump is required.
- Bumped Rust and Android metadata to 0.53.29.

### v0.53.28: Exact lake route-bank intersections

- Added stable generated lake identity to persisted `RouteCrossing` records when a planned surface route enters an inland lake.
- For route paths with land on both sides, resolve both lake shores using a bounded fixed-point bisection along the existing route segment and persist the Q16 bank-entry/exit positions in route travel order. The crossing coordinate is now their rounded midpoint.
- Lake coverage is checked at every node of the already bounded route path so lake shore transitions are not skipped by the coarser ocean/river water-probe cadence. River/ocean/unresolved-water classification retains its existing cadence and bounds.
- Crossings that lack two resolvable land shores retain the ferry requirement and stable lake identity but leave bank metadata absent; no shore is invented through ocean, another lake, or a river channel.
- Added automated coverage for deterministic shore resolution, all optional crossing metadata, and legacy route records without lake fields.
- New optional `lake_id` and `lake_banks` fields default empty when loading older route records. No save-format or geography-ruleset bump is required.
- Bumped Rust and Android metadata to 0.53.28.

### v0.53.27: Physical local river crossings

- Added renderer-neutral `Ford` and `Bridge` terrain types that are walkable through the existing collision/pathfinding queries.
- Newly generated geography-backed outdoor maps group connected river tiles and choose at most one deterministic, complete cardinal crossing per component. The shortest valid span is preferred; channels without two walkable banks inside the local map remain impassable.
- Narrow/medium river spans become fords; wide/very-wide spans become bridges, matching the route crossing width thresholds. Ocean and lake water are never treated as river channels.
- Rendered fords with the existing rubble texture and bridges with the existing floor texture, using distinct discovered/undiscovered provisional stone and wood tints.
- Advanced `LOCAL_MAP_GENERATOR_VERSION` from 10 to 11. Existing saved maps and authored layouts are not regenerated.
- Added automated coverage for crossing selection, width mapping, deterministic results, walkable paths, missing-bank rejection, and renderer material/depth handling.
- Exact placement at persisted macro route-bank coordinates, route-specific infrastructure state, ferry presentation, and dedicated artwork remain future work.
- Bumped Rust and Android metadata to 0.53.27.

### v0.53.26: Local river channels and exact route-bank intersections

- Added deterministic curved river channel segments derived from the existing downstream watershed links. Adjacent segments share exact coarse-cell endpoints, keeping connected channels continuous across region and local-map boundaries.
- Converted existing relative river width classes into bounded Q16 channel bands. These are local presentation widths, not physical discharge or calibrated real-world dimensions.
- Projected channel bands at local tile centres for newly generated generic outdoor maps. Only the river strip becomes impassable water; entire watershed cells are not flooded. Existing saved maps and authored layouts are not regenerated.
- Route planning now records a river crossing only when a route segment intersects both generated banks, storing exact Q16 entry/exit positions alongside river identity, relative width, and flow direction.
- Added backward-compatible defaults for bank metadata on older route records. Established route plans are not silently rewritten.
- Added bounded geometry caches and automated coverage for deterministic shared endpoints, local channel footprints, bank intersections, coarse-cell false-positive rejection, and legacy serialization.
- Advanced `LOCAL_MAP_GENERATOR_VERSION` from 9 to 10 so new maps identify the added river-terrain rules; established saved maps remain unchanged.
- Updated settlement freshwater proximity to use generated channel geometry and lake coverage rather than coarse river-bearing watershed-cell membership.
- Kept physical ford/bridge/ferry structures, dedicated water artwork, fluid simulation, physical discharge calibration, and seasonal water balance out of scope.
- Bumped Rust and Android metadata to 0.53.26.

### v0.53.25: River networks and route-crossing requirements

- Added deterministic, bounded downstream river-course tracing over the existing coarse watershed graph. Traces expose ordered macro-coordinate centre-points, immediate downstream links, flow directions, and relative width classes.
- Added stable outlet-based river identities shared by tributaries that drain to the same watershed outlet. Route planning uses bounded outlet and immediate-flow queries instead of materializing whole river traces.
- Extended new route-crossing candidates with optional river identity, width, and flow direction. Narrow/medium channels require a ford; wide/very-wide channels require a bridge. Lakes require ferries, open ocean is impassable to overland routes, and inconclusive water remains a survey requirement. Crossing coordinates currently identify channel-bearing watershed cells, not exact bank-to-bank intersections.
- Preserved deserialization of legacy `FordOrBridge` crossings and added defaults for optional river metadata. Existing persisted route paths and crossings are not silently replanned.
- Added automated coverage for river width thresholds, deterministic connected river traces, downhill flow, outlet identity, ford/bridge/ferry/impassable classification, and legacy crossing deserialization.
- Kept physical discharge calibration, fluid simulation, detailed local river rendering, riverbanks, and physical bridge/ford/ferry assets out of scope.
- Bumped Rust and Android metadata to 0.53.25.

### v0.53.24: Geography-shaped outdoor local maps

- Added a bounded renderer-neutral projection from persisted location macro-geography footprints into local-map terrain. Macro samples are resampled across the local tile grid; no one-to-one macro-sample/tile conversion is assumed.
- New generic outdoor maps now use open terrain shaped by the sampled geography: ocean and inland lakes become impassable water, coast/desert become sand, and alpine/strong ridge areas become rocky rubble. Random indoor walls and furniture props are removed from these wilderness maps.
- Entry and initial discovery placement use the same reachable land component, so water cannot strand a newly generated character or discovery.
- Existing saved maps and authored spatial layouts are unchanged. Existing generic maps may use the projection for per-tile biome shading, but their stored terrain is not regenerated.
- Water/sand currently reuse the existing floor texture with provisional material tints. Fine river centre-lines, bridges/ford artwork, vegetation, detailed mountain silhouettes, and dedicated shoreline/water assets remain future visual work.
- Added automated coverage for deterministic bounded footprint sampling, aspect-ratio-aware resampling, surface/underground boundaries, outdoor reachability, water collision, and new material presentation.
- Bumped Rust and Android metadata to 0.53.24.

### v0.53.23: Authored local-map connection-side preferences

- Added optional `exit_sides` mappings to authored locations, keyed by stable destination content IDs and supporting north/east/south/west.
- Authored side preferences take precedence over macro-route headings when a new local-map passage is placed. Exact tile positions remain generator-selected, reachable, centered, and deterministic.
- Existing local-map passages retain their saved IDs and positions; changing campaign preferences does not relocate established connections.
- Added validation for undeclared destinations, backward-compatible empty defaults for older content, and base-campaign examples for Ashen Gate and Hollow Market.
- Added automated coverage for legacy content deserialization, authored-reference validation, and side-driven passage placement.
- Bumped Rust and Android metadata to 0.53.23.

### v0.53.22: Environmental location placement archetypes

- Added optional authored `settlement`, `wilderness`, and `landmark` archetypes to location content. Older content defaults to wilderness.
- Settlement placement favors flatter land and nearby classified rivers or inland lakes, checking freshwater only among a bounded shortlist of 24 candidates; landmark placement favors elevation and mountain-ridge character; wilderness placement retains broad environmental flexibility.
- Land and footprint validity remain primary, archetypes are preferences rather than hard biome constraints, and explicit authored anchors remain authoritative.
- Advanced the location-geography embedding version. Existing persisted anchors are not moved; older worlds without anchors use the new policy when embedded.
- Added automated coverage for archetype scoring and legacy content defaults.
- Clarified in the roadmap and macro-geography system documentation which generated geography features are currently visible and which still require local-map visual integration and dedicated assets.
- Bumped Rust and Android metadata to 0.53.22.

### Biome-aware local presentation and expanded exploration scale

- Connected each location's persisted macro-geography anchor to its climate biome and applied distinct provisional floor tints in local exploration. Existing wall, ash, and rubble material treatments remain intact; this does not yet render actual water, vegetation, elevation, or mountain geometry.
- Increased newly generated outdoor local maps from 24×16 to 64×48 tiles and expanded World Lab presets to 64×48, 80×56, and 96×64. Compact interiors remain smaller where appropriate (the authored shrine chamber uses 32×24). The local-map generator version advances; established saved maps are never resized or regenerated.
- Adapted the Hollow Market layout's gate and stall placement to the larger map dimensions and increased procedural prop density for the expanded footprint.
- Added a world-scale and travel design specification: outdoor traversal should take several minutes, regions must be much larger than individual local maps, and large spaces should eventually use bounded chunk streaming rather than simply slowing player movement.
- Added automated coverage for the new map dimensions, path reachability, and biome-specific floor presentation.

### v0.53.21: Provisional spatial material palette

- Added distinct, restrained material tints for existing floor, ash, rubble, and wall tiles, plus stone pillars and wooden tables.
- Preserved discovery shading while allowing discovered surfaces and props to retain their material identity.
- Kept route-connection and actor tints unchanged. The palette is renderer-only and does not add biome or simulation state.
- Bumped Rust and Android version metadata to 0.53.21.

### v0.53.20: Route connection placement and semantic presentation

- New ordinary route and frontier passages now prefer the middle of their selected map edge, expanding outward for additional connections instead of starting at a corner. Existing saved passage positions and IDs are never moved.
- Route allocation remains deterministic and continues to honor macro-geography heading preferences, authored gate thresholds, and fallback compass sides.
- Added renderer-neutral semantic categories for frontiers, trails, mountain passes, river/water crossings, mixed or uncertain routes, unclassified legacy routes, cave entrances, vertical shafts, and horizontal cave passages.
- The spatial renderer now applies restrained provisional tints to those categories. These are interim distinctions, not substitutes for dedicated assets; the remaining art requirements are recorded in [#491](https://github.com/Golden-Bastion/the-ever-unfolding-saga/issues/491).
- Advanced the local-map generator version to 7. This does not regenerate established maps; newly introduced passages use the improved placement while old passage identities and positions remain intact.
- Added automated coverage for centered route/frontier placement and semantic presentation classification.
- Bumped Rust and Android metadata to 0.53.20.

### v0.53.19: Physical cave transitions on local maps

- Added persistent cave-transition metadata to local-map passages, with backward-compatible defaults for maps saved before cave topology integration.
- Surface entrances, horizontal chamber passages, and vertical shafts now appear as reachable interior transitions. They are not misrepresented as overland map-edge exits.
- Cave transitions are discovered through the existing contextual interaction system. The selected connection is revalidated and materialized on use, then the same local passage is upgraded to the authoritative bidirectional world route.
- Existing maps are migrated in place on entry: deterministic cave transitions are added and the local-map generator version advances without discarding established terrain, discoveries, props, encounters, or route passages.
- Surface locations expose at most three nearby cave entrances to keep local maps readable. Cave chamber maps expose their immediate reciprocal horizontal and adjacent-stratum links.
- Added automated coverage for reachable interior placement, idempotent map reconciliation, legacy map-exit defaults, and pending cave interaction discovery.
- Bumped Rust and Android version metadata to 0.53.19.

### v0.53.18: Persistent individual cave chambers

- Added `geography::caves` to expose immediate cave connections from a persistent location: reciprocal horizontal chamber passages, surface entrances, and shafts between adjacent underground strata.
- Materializing a connection creates or reuses one cave chamber location and its owning region, using a stable key and macro anchor derived from the generated cave network rather than runtime entity IDs.
- Persisted each materialized connection as one bidirectional authoritative `WorldRoute`. Repeated materialization reuses the same destination and route; reverse traversal from a cave chamber resolves the existing surface endpoint instead of creating a duplicate.
- Kept cave routes separate from overland path geometry. The existing surface A* planner is not misapplied to underground coordinates; local-map physical transitions remain the next integration step.
- Added automated coverage for shaft materialization, stable chamber identity, horizontal connection discovery, and reciprocal route reuse.
- Bumped Rust and Android version metadata to 0.53.18.

### v0.53.17: Deterministic vertical cave connections

- Added surface-to-first-stratum entrance candidates only where the surface sample is land and the corresponding underground sample is open cave space.
- Added inter-stratum shaft candidates only where both immediately adjacent underground strata are open at the same global horizontal coordinate. Connections never skip layers.
- Each cave network cell exposes at most one stable connection per adjacent layer pair. Candidate selection is coordinate-seeded and independent of region visitation order or runtime entity IDs.
- Added bounded nearby queries, clamped to 25 cave cells, with no world scan, generated-state cache, or persisted cave geometry.
- Added automated coverage for surface/underground validity, adjacent-stratum invariants, deterministic identity, negative coordinates, and bounded queries.
- These are geography connection candidates, not yet authoritative world routes, generated cave locations, or local-map entrances. Those integrations remain follow-up work.

### v0.53.16: Deterministic on-demand frontier materialization

- Added stable cardinal frontier target identities derived from a source location's persisted geography key and adjacent region coordinates. Listing or displaying a frontier does not generate a region or location.
- Added deterministic, edge-biased land-anchor candidates for adjacent regions. Frontier materialization requires the bounded terrain-aware route planner to find a valid land path before changing world state.
- Materializing a frontier creates or reuses only its adjacent region and one destination location, then persists the canonical bidirectional world route and planned macro path. No neighboring regions are generated recursively.
- Added persisted pending frontier passage markers to local maps. The player can use a pending passage to materialize its destination; the same passage ID and position are then upgraded in place to the new authoritative route. Existing passages and local-map geometry remain unchanged.
- Repeated materialization reuses stable region/location/route records and does not depend on runtime allocator position. Older saves default the optional frontier passage field; no save-format or geography-ruleset bump is required.
- Added automated coverage for read-only frontier listing, deterministic identity, allocator-order independence, bounded materialization/idempotence, invalid frontier rejection, pending passage interactions, in-place passage upgrade, and legacy field defaults.

### v0.53.15: Terrain-aware route planning and physical passage profiles

- Added bounded deterministic A* route planning over the shared macro-geography lattice. Ocean terrain is impassable; elevation and mountain ridges contribute soft route costs.
- Persisted canonical route paths, planning status, total cost, broad route profiles, and explicit crossing records. River crossings require a ford or bridge, lake crossings require a ferry, unresolved river estimates require survey, and mountain ridges are marked as pass candidates.
- Generate route geography during location embedding and when adding routes to geography-backed worlds. Existing route plans are preserved; older saves default the optional route field and receive deterministic plans through the existing geography migration.
- Connected route geography to local-map passages. New passages inherit route profiles and prefer the compass side indicated by the macro path. Existing passage IDs, positions, and saved map geometry remain unchanged; missing profiles are backfilled.
- Kept cave-route generation deferred until explicit vertical entrances connect surface locations to underground strata. Frontier materialization also remains future work.
- Added automated coverage for deterministic bounded paths, land/end-point invariants, route-heading reversal, persistence defaults, route-plan idempotence, passage direction, and compatibility-preserving profile backfill.

### v0.53.14: Geography-backed locations and route corridor assessment

- Added persisted geography seeds, ruleset/embedding versions, and stable macro-geographic anchors/footprints for world locations.
- Added deterministic compatibility embedding for legacy regions without coordinates. Placement order follows saved route-graph structure with stable ID tie-breaking; existing coordinates and all established world identities remain unchanged.
- Derived a compatibility geography seed from saved immutable identities when a legacy world has no generation seed. The migration preserves IDs, next_id, routes, history, and saved local maps and is idempotent.
- Added optional authored exact surface anchors and footprint radii. Generated anchors are deterministic within their owning region and authored placement can preserve deliberate geography.
- Added bounded candidate-route corridor assessment with distinct ocean, lake, river, unresolved-water, and mountain-ridge signals. This is a terrain diagnostic, not a pathfinder or travel authorization.
- Added automated tests for embedding, deterministic placement, authored anchors, bounded footprints, and corridor assessment. No save-format or geography-ruleset bump was required.

### v0.53.13: Deterministic underground cave networks

- Added renderer-independent underground sampling for negative geography strata, with independent deterministic layers and modestly increasing chamber frequency at greater stratum indices.
- Generated deterministically jittered chamber nodes on a shared 64-sample global lattice. Neighboring nodes connect through reciprocal cardinal passages only when both chambers exist and their deterministic shared edge is open.
- Exposed solid rock, chamber, and passage classifications, stable chamber-center coordinates, and connected-neighbor masks for future route and local-map integration.
- Kept each query bounded to one node and at most four neighbors, with checked coordinate arithmetic and correct negative-coordinate behavior. No world-sized searches, mutable generation caches, persisted generated geometry, or save migration.
- Added automated coverage for deterministic sampling, independent strata, cave/solid distribution, reciprocal passages, region-boundary continuity, negative coordinates, and extreme-coordinate safety.
- Bumped Rust and Android version metadata to 0.53.13.

### v0.53.12: Route-facing mountain barriers

- Exposed mountain-ridge strength and a consistent mountain-barrier classification through the shared surface-terrain sample, avoiding duplicate mountain-field sampling by future route and location-placement systems.
- Defined ridge strength as a soft crossing-resistance signal: lower-strength corridors can guide candidate mountain-pass placement, while actual crossing requirements remain the responsibility of route type and local-map connections.
- Kept the change derived, deterministic, fixed-point, and backward-compatible with geography ruleset 1. No save-format or geography-ruleset change.
- Clarified that physical discharge calibration and seasonal water balance are not required for the current geography milestone; seasonal rainfall/drought consequences are deferred to time-driven world simulation.
- Added automated coverage for barrier-signal consistency, land-only mountain classification, underground rejection, and legacy-ruleset behavior.
- Bumped Rust and Android version metadata to 0.53.12.

### v0.53.11: Deterministic mountain ranges

- Added a deterministic, warped ridged-noise mountain field with broad connected belts and regional variation.
- Integrated bounded mountain uplift into the shared surface elevation sampler, so climate, watersheds, rivers, and inland depressions consume the same terrain.
- Kept generation fixed-point, stateless, renderer-independent, and region-order independent. Ocean and underground samples receive no uplift.
- Advanced geography ruleset to version 2 while preserving exact ruleset 1 elevation behavior for existing worlds. No save migration or persisted mountain state was introduced.
- Added automated coverage for deterministic mountain sampling, uplift integration, region-edge continuity, underground rejection, and legacy-ruleset compatibility.
- Bumped Rust and Android version metadata to 0.53.11.


### v0.53.10: Surface-water connectivity

- Added a renderer-independent hydrology sampler that identifies ocean, inland-lake, and river-channel cells using the existing geography layers.
- Exposed each river channel's immediate downstream coarse cell and classified the destination as ocean, lake, another river channel, lower-threshold land, an inconclusive truncated estimate, or a closed basin. Truncated below-threshold accumulation remains unresolved rather than being treated as dry land. Lake and ocean coverage take precedence at terminal water cells.
- Reused the existing strictly downhill watershed graph; no second routing simulation, persistent generated-water state, or physical discharge claim was introduced.
- Added automated coverage for terminal ocean/lake nodes, deterministic river links, downhill destination invariants, and underground rejection.
- Bumped Rust and Android version metadata to 0.53.10.

### v0.53.9: Deterministic inland lakes and waterbody state

- Extended depression samples with a compact connected-basin footprint and deterministic coarse-cell membership checks.
- Added inland-lake coverage derived from closed-basin geometry, basin-floor precipitation potential, and coarse-cell elevation. Water surfaces are bounded between basin floor and local spill saddle; this is a relative first-pass fill model, not calibrated hydrology.
- Added stable lake IDs derived from world seed, geography ruleset, and basin outlet, plus an initial river-inflow indicator using the existing outlet river-channel estimate.
- Added optional generic world-persisted waterbody modification records keyed by stable IDs. Generated geography remains derived on demand; old saves default to no modifications without a save-format version bump.
- Added automated coverage for connected basin membership, deterministic lake sampling and identity, underground rejection, region ownership, modification round-trips, and backward-compatible defaults.
- Kept the basin-count convenience helper test-only so strict Clippy checks do not flag production dead code.
- Bumped Rust and Android version metadata to 0.53.9.

### v0.53.8: Precipitation-weighted river accumulation

- Extended bounded reverse-watershed accumulation to sum each contributing coarse cell's deterministic climate precipitation-potential value alongside contributing area.
- Exposed the sum as an unsigned Q16 × coarse-cell relative index. It is not a physical discharge or water-volume estimate; existing river-channel classification remains area-based until flow thresholds can be calibrated against a fuller water model.
- Preserved the 128-contributor and 1,024-neighbor-candidate bounds. Truncated results expose lower-bound contributing counts and precipitation sums.
- Added automated coverage for deterministic weighted accumulation, upstream/downstream contribution inclusion, fixed-point bounds, ocean exclusion, negative coordinates, region ownership, and underground rejection.
- Kept hydrology renderer-independent, on-demand, and free of persisted state or save-format changes.
- Bumped Rust and Android version metadata to 0.53.8.

### v0.53.7: Bounded depression and spill analysis

- Added deterministic closed-basin resolution by tracing the existing coarse watershed to an inland sink, then finding its lowest local spill level with a minimax flood over a fixed 17 × 17 coarse-cell window.
- Exposed basin-floor elevation, local spill elevation, depression depth, and the connected below-spill footprint; disconnected low terrain is excluded.
- Kept the result renderer-independent, bounded, and derived on demand. Ocean outlets, unresolved traces, and underground strata are excluded. This does not yet place persistent lakes or simulate precipitation, discharge, or water volume.
- Added automated coverage for closed-sink resolution, deterministic sampling, lowest-saddle selection, connected basin footprints, negative coordinates, region ownership, and flat-window behavior.
- Bumped Rust and Android version metadata to 0.53.7.

### v0.53.6: Bounded river-channel extraction

- Added deterministic reverse traversal of the coarse watershed graph to estimate contributing area for each queried drainage cell.
- Capped each query at 128 contributing coarse cells and exposed truncation explicitly; truncated results are lower bounds rather than fabricated complete basin totals.
- Classified confirmed river channels at eight contributing coarse cells, while keeping below-threshold truncated results inconclusive.
- Kept hydrology renderer-independent, on-demand, and free of persisted state or save-format changes. Added automated coverage for determinism, bounds, classification thresholds, truncation, negative coordinates, region ownership, and underground rejection.
- Bumped Rust and Android version metadata to 0.53.6.

### v0.53.5: Hierarchical watershed foundation

- Added deterministic coarse drainage cells on a 4,096-sample global lattice, with downstream links to the lowest strictly lower neighboring cell and stable signed-coordinate tie-breaking.
- Added local D8 drainage direction within each coarse cell, keeping local minima distinct from the larger drainage network.
- Added bounded coarse-network outlet tracing that distinguishes ocean outlets, closed inland basins, and explicit search-limit continuations.
- Kept watershed sampling renderer-independent, on-demand, fixed-point-terrain-backed, and independent of region visitation order. No save-format or persistence changes.
- Added automated coverage for deterministic drainage, downhill coarse links, local direction constraints, outlet classification, negative coordinates, region boundaries, and underground rejection.
- Bumped Rust and Android version metadata to 0.53.5.

### v0.53.4: Explicit shoreline data

- Added a deterministic shoreline sampler exposing opposite-terrain adjacency for both land and water samples.
- Added an eight-direction mask for shoreline orientation, derived from neighboring global elevation samples and consistent across region chunk boundaries.
- Reused the shared shoreline sampler for coastal biome classification instead of duplicating neighbor checks.
- Added automated coverage for land/water shoreline classification, direction masks, deterministic sampling, negative coordinates, region-boundary continuity, and underground rejection.
- Bumped Rust and Android version metadata to 0.53.4.


### v0.53.3: Surface climate and biome generation

- Added deterministic regional temperature and moisture fields on the shared global macro-coordinate lattice. Elevation cools high ground, and nearby ocean samples contribute bounded maritime moisture influence.
- Derived precipitation potential from moisture and temperature, and exposed signed/unsigned Q16 climate values with renderer-independent biome classification.
- Added the initial surface biome catalogue: ocean, coast, desert, grassland, temperate forest, taiga, tundra, and alpine. Coast classification uses adjacent ocean elevation samples; underground strata remain excluded.
- Added regression coverage for deterministic sampling, environmental variation, elevation cooling, ocean moisture influence, biome thresholds, region-edge coast continuity, and underground rejection.
- Bumped Rust and Android version metadata to 0.53.3.


### v0.53.2: Continuous surface elevation foundation

- Added a renderer-independent surface elevation sampler on the shared global macro-coordinate lattice.
- Generated continent-scale landmasses with regional and fine-scale variation for bays, peninsulas, and smaller islands. Elevation uses fixed-point interpolation so land/ocean classification does not depend on platform floating-point behavior.
- Sampling is deterministic from world seed, geography ruleset version, global coordinates, and independent noise channels. Negative coordinates and region boundaries use the same global field.
- Kept underground strata explicitly outside the surface sampler; explicit coast/watershed data, rivers, mountains, lakes, terrain-backed locations, and legacy-world embedding remain future work.

### v0.53.1: Macro-geography coordinate foundation

- Added renderer-independent signed region-chunk and global macro-sample coordinate types. Regions occupy 256 × 256 macro samples, with checked coordinate conversion and correct Euclidean partitioning for negative coordinates.
- Added deterministic coordinate-derived sample seeds keyed by world seed, geography ruleset version, and global coordinate; the result is independent of generation order and runtime entity IDs.
- Persisted optional region coordinates and geography ruleset metadata. New generated worlds receive stable region coordinates; legacy saves default to unembedded geography (`coordinate = None`, ruleset version `0`) for the planned explicit compatibility migration.
- Bumped the save format to v6 and added v5 backward-compatibility coverage. Terrain fields, continental features, legacy embedding, and physical location/route placement remain future work.


### v0.53.0: Persistent world route identities

- Added persistent `WorldRoute` records with stable string IDs, canonical endpoint ordering, and explicit bidirectional, A-to-B, or B-to-A travel direction. `World.routes` is the sole persisted authority for connectivity; location exit lists are rebuilt as a transient compatibility view.
- Added deterministic migration of legacy location adjacency into route records. IDs derive from saved endpoint IDs, one-way edges remain one-way, and the migration does not allocate runtime entity IDs or change `World.next_id`.
- Bumped the save format to v5. Legacy local-map passages retain their original IDs and positions while receiving matching route IDs; new route connections are reconciled into existing maps without regenerating terrain or relocating established passages.
- Linked physical passage interactions to their exact route identities, allowed distinct routes to share the same destination, and updated normal travel, fast-travel pathfinding, the interim World Map, campaign seeding, procedural generation, and World Lab route authoring to use route records.
- Added regression coverage for legacy save migration, one-way travel, route-linked passages, multiple routes to one destination, numeric ordering in the destination-only compatibility helper, compass-side passage allocation, and idempotent map reconciliation. New passages cycle east, west, north, and south before reusing a side; authored gate layouts keep north/south passages beyond the threshold. World Lab coverage compares stable route identities and destinations rather than the lossy legacy adjacency cache.
- Bumped Rust and Android version metadata to 0.53.0.

### Release and workflow maintenance

- Added an artifact-only `publish` operation to CI/CD dispatch. It locates successful tag-triggered desktop and Android workflow runs by the tag commit, verifies all five desktop archives and all three unexpired APK artifacts, and publishes them to GitHub Releases, itch.io, or both without rebuilding or re-signing. Cross-run promotion uses the filename-derived artifact names from the existing single-file desktop uploads.
- Added a manually maintained `RELEASE-NOTES.md` for concise, version-specific GitHub Release summaries. CI/CD validates its version heading and uses its title and body instead of extracting the large development changelog.
- Removed automatic workflow-run cleanup from GitHub Actions. The standalone cleanup script now targets a specified release, previews deletions by default, requires `--apply` to delete, retries transient API errors, and preserves the selected release runs and active runs.
