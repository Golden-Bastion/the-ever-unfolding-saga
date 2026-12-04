# Spatial coordinates and chunks

## Responsibility

`spatial_chunks.rs` owns the renderer-independent global coordinate, local-origin, and technical chunk-addressing contracts. It does not own gameplay entities, geography, generated geometry, simulation activity, Bevy residency, or persistence partitioning.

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

Persistent NPC and corpse domain records now support an optional `global_spatial_position` using this exact signed-millimetre 3D representation. When present, it is an absolute world position, not a local-origin offset or chunk identity. When absent, older entities keep their current location/local-map placement; no automatic conversion is made from `GridPosition` because local tile dimensions and the horizontal mapping into global X/Z have not been established as a migration rule. Surface Y can now be derived from the calibrated macro elevation field, but that alone is not a complete actor position. The current local-scene renderer and interaction path still consume `SpatialEntityPlacement` grid positions. They do not yet stream or render actors from their global positions.

## Geography and current boundaries

Macro-geography retains its own signed sample lattice and 256 × 256 region partition, now calibrated at 32 metres per horizontal sample cell. A sample coordinate identifies a 32 × 32 metre cell; its centre maps to global X/Z after a 16-metre offset from the cell's lower corner. Macro Y maps to spatial Z. A RegionCoordinate partition spans 8.192 km on each horizontal axis. MacroSpatialAddress resolves a global surface position to its containing sample cell and exact non-negative millimetre offsets, preserving global vertical height without treating height as a geography coordinate.

The mapping is independent from the 16-metre cubic spatial-chunk layout and from GEOGRAPHY_RULESET_VERSION; changing physical calibration does not reroll deterministic terrain. Surface elevation now has its own `SURFACE_ELEVATION_SCALE_VERSION`: normalized Q16 `+1.0` maps to 5,000,000 mm (5,000 m) above sea level, with positive values scaled linearly and rounded to the nearest millimetre. Zero maps exactly to sea level; negative values remain ocean classification and have no physical height until bathymetry is calibrated. `MacroCoordinate::surface_position_at_elevation` combines the sample-centre X/Z with this calibrated Y and rejects below-sea-level values, invalid normalized values, underground strata, and horizontal overflow. Underground strata remain layer identifiers, not calibrated depths. This calibration does not change deterministic terrain samples or the geography ruleset.

The current implementation provides global/local coordinate frames, chunk addressing, and macro-to-metric addressing. It does not yet generate chunk geometry, persist chunk-owned changes, schedule loading/unloading, manage Bevy entities by chunk, or connect existing location-owned local maps to global 3D positions. Those require authoritative world-entity placement and geometry reconstruction; they must not be inferred from the old one-map-per-location layout.

## Validation coverage

The unit tests cover metric constants, 3D chunk addressing, positive and negative half-open boundaries, global-position round-trips, invalid offsets, checked chunk origins/neighbors, exact local rebasing, origin changes without identity changes, overflow rejection, guarded f32 conversion, and serde round-trips for persisted global/chunk coordinate values.
