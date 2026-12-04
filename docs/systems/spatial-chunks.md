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

## Geography and current boundaries

Macro-geography uses its own signed sample lattice and 256 × 256 sample region partition. Macro samples are not metres, local playable tiles, or spatial chunks. There is not yet a physical metres-per-macro-sample mapping, so this module does not derive macro-geography samples or terrain geometry from a spatial chunk coordinate.

The current implementation provides coordinate addressing and rebasing only. It does not yet generate chunk geometry, persist chunk-owned changes, schedule loading/unloading, manage Bevy entities by chunk, or connect existing location-owned local maps to global 3D positions. Those require the authoritative world-entity placement and macro-scale contracts; they must not be inferred from the old one-map-per-location layout.

## Validation coverage

The unit tests cover metric constants, 3D chunk addressing, positive and negative half-open boundaries, global-position round-trips, invalid offsets, checked chunk origins/neighbors, exact local rebasing, origin changes without identity changes, overflow rejection, guarded f32 conversion, and serde round-trips for persisted global/chunk coordinate values.
