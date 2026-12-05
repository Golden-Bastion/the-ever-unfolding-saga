# Spatial coordinates and chunks

## Responsibility

`spatial_chunks.rs` owns the renderer-independent global coordinate, local-origin, and technical chunk-addressing contracts. `spatial_streaming.rs` owns transient surface-heightfield reconstruction, bounded chunk plans, and the active/prefetch geometry cache. `bevy_spatial.rs` adapts that cache to the transitional outdoor renderer and its active-chunk entity lifecycle. These systems do not own persistent gameplay entities, authoritative simulation activity, or save partitioning.

Persistent gameplay facts remain owned by their domain models. A chunk coordinate identifies where runtime geometry may be generated or loaded; it is not a persistent entity identity, location ID, region ID, or save container.

## Coordinate representations

The canonical scale is 1 world unit (WU) = 1 metre.

- `GlobalSpatialPosition` is the authoritative 3D position in signed integer millimetres. X and Z are horizontal; Y is vertical.
- `SpatialChunkCoordinate` is the signed global address of a cubic 16 × 16 × 16 metre technical chunk.
- `SpatialChunkAddress` decomposes a global position into its chunk coordinate and a non-negative local millimetre offset. Each offset is in the half-open range [0, 16,000).
- `SpatialOrigin` is a transient nearby global position used as the origin of a simulation, physics, or render coordinate frame.
- `LocalSpatialPosition` is an exact signed-millimetre displacement from that origin. It is not an additional authoritative position.

Chunk addressing uses Euclidean division on all three axes. Negative global coordinates therefore resolve to negative chunk coordinates with non-negative local offsets. `SpatialChunkCoordinate::position_at` validates a chunk-local displacement and reconstructs the corresponding global position without floating-point arithmetic.

## Re-origining and floating-point conversion

Use `SpatialOrigin::to_local` to calculate an exact local millimetre displacement, and `SpatialOrigin::to_global` to reconstruct the original global position. Both operations use checked arithmetic and return `None` rather than wrapping when a difference or sum exceeds the signed 64-bit range.

Changing the origin only changes the local displacement. The same global position can be expressed relative to many origins and must reconstruct identically from each one.

`LocalSpatialPosition::to_world_units_f32` is the current boundary for conversion into Bevy-compatible metre coordinates. It accepts offsets up to 8,000,000 mm (8 km) on each axis and rejects larger offsets. This keeps millimetre-scale resolution in the f32 representation. Rebase the local frame before an active position exceeds that per-axis limit; the limit is a numeric precision safeguard, not a world-size or streaming-radius limit.

Keep global and local coordinate arithmetic in integer millimetres. Do not repeatedly convert a floating-point transform back into the authoritative global position.

Persistent NPC and corpse domain records support an optional `global_spatial_position` using this signed-millimetre 3D representation. When present, it is an absolute world position, not a local-origin offset or chunk identity. In generic outdoor surface maps, a missing value is initialized from the actor's persisted local tile centre once the calibrated surface height is available. An existing global position is resolved back to a local tile on entry when it falls within the map and the corresponding cell remains a valid actor placement; otherwise the actor is not relocated to an unrelated cell. Legacy placements without a global position remain supported.

The current renderer and interaction system still consume `SpatialEntityPlacement` grid positions for local placement. Outdoor NPC/corpse activation is now selected by authoritative global chunk position when available, with legacy tile-centre fallback; the resolved local placement remains the renderer/interaction bridge. This does not yet simulate actors across location boundaries. Interior and underground actor positions remain on their existing local representation until their physical vertical mappings are defined.

The transitional outdoor `LocalSurfaceMap` now defines an authoritative metric projection for its local grid. Each tile is exactly 4,000 mm (4 m) wide and deep. The map is centred on its persisted macro anchor sample centre; its width and height determine its physical extent independently (`64 × 48` is `256 × 192 m`, `80 × 56` is `320 × 224 m`, and `96 × 64` is `384 × 256 m`). A continuous offset measured from the map's minimum X/Z corner converts directly to global X/Z millimetres. The corresponding surface Y is interpolated from the same metric geography projection and uses the calibrated elevation scale. Tile-centre conversion is a convenience built on this continuous transform; movement need not snap to tile centres.

The location record's `footprint_radius_samples` remains placement/clearance metadata. It no longer determines the local surface map's physical bounds or tile spacing. Macro samples remain 32 m geography samples, and their integer lattice is sampled around the map's metric bounds; terrain fields, river channels, and route-edge projection use the same metric coordinates. This does not convert interior floors or underground strata into physical heights, and it does not yet connect world actors to streamed chunk geometry.

## Surface heightfield reconstruction and chunk selection

`SurfaceChunkCoordinate` addresses the horizontal 16 × 16 m footprint used by outdoor heightfields. It is aligned to the X/Z portion of the cubic chunk grid; height values remain absolute global elevations. Each `SurfaceHeightfieldChunk` contains a 17 × 17 vertex grid at one-metre intervals, including both edges, and indexed land triangles. Adjacent chunks sample their shared global boundary positions through the same continuous `LocalSurfaceMap` projection, so edge elevations and environmental classifications agree regardless of generation order.

The heightfield is reconstructed from the transitional local-surface projection, whose underlying broad geography samples remain 32 m apart and whose river classification remains tied to four-metre tiles. The one-metre grid is therefore a geometry sampling resolution, not a claim that the procedural world currently contains one-metre source detail. Ocean vertices are retained with no inferred elevation; triangles are emitted only when all four cell corners have calibrated heights. A chunk must be fully covered by its source map; sampling never clamps to an unrelated map edge.

`ChunkStreamingPlan` creates a deterministic, bounded candidate set around a global position. Active and prefetch tiers are separate, active capacity is validated before planning, and excess prefetch candidates are truncated after stable distance/coordinate ordering. The Developer Tools Benchmark Lab includes a repeatable surface-chunk reconstruction workload at increasing chunk counts. Its CPU and process-memory measurements are intended to establish real desktop/Android baselines before selecting production radii or expanding outdoor dimensions. The planner is advisory only: it does not schedule I/O, load or unload Bevy entities, decide simulation activity, or persist chunk state. The radius cap prevents accidental unbounded candidate generation; actual radii and memory/frame budgets still require representative device profiling.

## Runtime outdoor residency

The transitional outdoor renderer maintains a bounded `SurfaceChunkResidency` cache around the player's global X/Z chunk. The active square is derived from the camera viewport and transform scale, with a minimum radius of three chunks and a hard maximum radius of eight. The prefetch square extends one additional chunk where the cap allows. A 7 × 7 active / 9 × 9 resident window (81 chunks) is the baseline for a compact landscape viewport; larger or portrait views expand the active window, up to 17 × 17 chunks (289 resident chunks). These are camera-coverage bounds, not measured production memory or performance budgets; they must be revisited using representative desktop and Android results before local-map dimensions grow.

On each player-centred plan update, overlapping resident geometry is retained, prefetch chunks entering the active square are promoted, active chunks leaving it are demoted when still resident, and chunks outside the bounded window are evicted. Newly requested chunks reconstruct their 17 × 17 heightfield once. A partial edge chunk remains resident even when its bounded source map cannot provide a complete heightfield; no missing geometry is fabricated. Residency diagnostics report active/prefetch/resident counts, geometry coverage, estimated cached payload bytes, and load/evict/promote/demote deltas.

Only active chunks contribute outdoor tile, wall, prop, passage, discovered-point, encounter, NPC, and corpse scene entities. Tile-to-chunk assignment uses global horizontal X/Z independently of elevation, so water tiles remain renderable even while ocean bathymetry is unknown. If the player's current local position cannot be resolved to calibrated global surface coordinates, the renderer falls back to the legacy full-map presentation rather than hiding the scene. NPC/corpse activation uses the saved global position where available and the established local tile placement for legacy records. Prefetch currently retains CPU-side heightfield data; it does not upload meshes or instantiate renderer entities. A changed active window currently refreshes the active scene subset as a group rather than incrementally patching individual Bevy chunk entities. The Benchmark Lab now measures residency-window movement and the normal outdoor spatial-scene renderer.

The world-owned local map and actor records remain intact when a chunk is evicted. This is runtime geometry/presentation residency inside the existing bounded outdoor map, not seamless traversal between multiple local areas. Interiors and underground maps remain on their existing full local-scene path until their vertical mappings are calibrated.

## Geography and current boundaries

Macro-geography retains its own signed sample lattice and 256 × 256 region partition, now calibrated at 32 metres per horizontal sample cell. A sample coordinate identifies a 32 × 32 metre cell; its centre maps to global X/Z after a 16-metre offset from the cell's lower corner. Macro Y maps to spatial Z. A RegionCoordinate partition spans 8.192 km on each horizontal axis. MacroSpatialAddress resolves a global surface position to its containing sample cell and exact non-negative millimetre offsets, preserving global vertical height without treating height as a geography coordinate.

The mapping is independent from the 16-metre cubic spatial-chunk layout and from GEOGRAPHY_RULESET_VERSION; changing physical calibration does not reroll deterministic terrain. Surface elevation now has its own `SURFACE_ELEVATION_SCALE_VERSION`: normalized Q16 `+1.0` maps to 5,000,000 mm (5,000 m) above sea level, with positive values scaled linearly and rounded to the nearest millimetre. Zero maps exactly to sea level; negative values remain ocean classification and have no physical height until bathymetry is calibrated. `MacroCoordinate::surface_position_at_elevation` combines the sample-centre X/Z with this calibrated Y and rejects below-sea-level values, invalid normalized values, underground strata, and horizontal overflow. Underground strata remain layer identifiers, not calibrated depths. This calibration does not change deterministic terrain samples or the geography ruleset.

The current implementation provides global/local coordinate frames, chunk addressing, macro-to-metric addressing, a fixed-metric transform for transitional outdoor local surfaces, one-metre surface heightfields, bounded 3D and horizontal chunk planners, an active/prefetch geometry cache, active-chunk culling in the outdoor Bevy renderer, and global-position-aware NPC/corpse activation within the current local map. It still does not provide continuous traversal across multiple local areas, global actor simulation or movement between locations, chunk-owned persistent modifications, or GPU mesh residency. Existing local maps remain the source projection for heightfield reconstruction and are not yet replaced by a continuous streamed world. The old one-map-per-location layout remains transitional and must not become the target world architecture.

The reconstruction and residency workloads measure CPU-side geometry creation and cache lifecycle; the spatial-scene workload measures frame pacing with active outdoor chunk culling. None substitutes for profiling GPU mesh upload, global actor counts, continuous traversal, or unload/reload behavior on representative devices.

## Validation coverage

The unit tests cover metric constants, 3D chunk addressing, positive and negative half-open boundaries, global-position round-trips, invalid offsets, checked chunk origins/neighbors, exact local rebasing, origin changes without identity changes, overflow rejection, guarded f32 conversion, serde round-trips, local-surface metric extents and continuous sub-tile transforms, shared heightfield seams, source-map bounds, deterministic 3D and horizontal active/prefetch ordering, capacity validation, bounded prefetch truncation, residency overlap reuse, promotion/demotion, eviction, partial map-edge coverage, active scene culling, and global actor-position precedence.
