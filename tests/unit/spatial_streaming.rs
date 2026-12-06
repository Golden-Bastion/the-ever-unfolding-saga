use super::*;
use crate::geography::MacroCoordinate;

#[test]
fn surface_chunk_coordinates_follow_negative_euclidean_boundaries() {
    let coordinate = SurfaceChunkCoordinate::from_global_position(
        GlobalSpatialPosition::from_millimetres(-1, 0, 16_000),
    );
    assert_eq!(coordinate, SurfaceChunkCoordinate { x: -1, z: 1 });
    assert_eq!(coordinate.origin_xz_mm(), Some((-16_000, 16_000)));
}

#[test]
fn planner_keeps_the_active_cube_and_bounds_prefetch_candidates() {
    let position = GlobalSpatialPosition::from_millimetres(0, 0, 0);
    let plan = ChunkStreamingPlan::around(
        position,
        ChunkStreamingConfig {
            active_radius: 1,
            prefetch_radius: 2,
            max_loaded_chunks: 40,
        },
    )
    .unwrap();

    assert_eq!(plan.origin, SpatialChunkCoordinate::ORIGIN);
    assert_eq!(plan.active_count(), 27);
    assert_eq!(plan.requests.len(), 40);
    assert_eq!(plan.omitted_prefetch_chunks, 85);
    assert!(plan.requests[..27]
        .iter()
        .all(|request| request.tier == ChunkLoadTier::Active));
    assert!(plan.requests[27..]
        .iter()
        .all(|request| request.tier == ChunkLoadTier::Prefetch));
}

#[test]
fn planner_is_deterministic_and_uses_negative_euclidean_chunk_addresses() {
    let position = GlobalSpatialPosition::from_millimetres(-1, -16_001, 15_999);
    let config = ChunkStreamingConfig {
        active_radius: 0,
        prefetch_radius: 1,
        max_loaded_chunks: 27,
    };
    let first = ChunkStreamingPlan::around(position, config).unwrap();
    let second = ChunkStreamingPlan::around(position, config).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.origin, SpatialChunkCoordinate { x: -1, y: -2, z: 0 });
    assert_eq!(first.active_count(), 1);
}

#[test]
fn planner_rejects_invalid_or_unbounded_configuration() {
    assert_eq!(
        ChunkStreamingPlan::around(
            GlobalSpatialPosition::ORIGIN,
            ChunkStreamingConfig {
                active_radius: 2,
                prefetch_radius: 1,
                max_loaded_chunks: 125,
            },
        ),
        Err(ChunkStreamingError::InvalidRadius)
    );
    assert_eq!(
        ChunkStreamingPlan::around(
            GlobalSpatialPosition::ORIGIN,
            ChunkStreamingConfig {
                active_radius: 1,
                prefetch_radius: 2,
                max_loaded_chunks: 26,
            },
        ),
        Err(ChunkStreamingError::InsufficientActiveCapacity {
            required: 27,
            supplied: 26,
        })
    );
    assert_eq!(
        ChunkStreamingPlan::around(
            GlobalSpatialPosition::ORIGIN,
            ChunkStreamingConfig {
                active_radius: 0,
                prefetch_radius: 9,
                max_loaded_chunks: 1,
            },
        ),
        Err(ChunkStreamingError::InvalidRadius)
    );
}

#[test]
fn heightfield_uses_shared_one_metre_boundary_samples() {
    let surface = LocalSurfaceMap::sample_location(1234, 2, MacroCoordinate::ORIGIN, 8, 8)
        .expect("bounded surface projection should be available");
    let first = SurfaceHeightfieldChunk::from_local_surface_map(
        &surface,
        SurfaceChunkCoordinate { x: 0, z: 0 },
    )
    .expect("the source map covers the complete chunk");
    let second = SurfaceHeightfieldChunk::from_local_surface_map(
        &surface,
        SurfaceChunkCoordinate { x: 1, z: 0 },
    )
    .expect("the source map covers the adjacent chunk");

    assert_eq!(first.vertices.len(), SURFACE_CHUNK_VERTEX_COUNT);
    assert_eq!(second.vertices.len(), SURFACE_CHUNK_VERTEX_COUNT);
    for row in 0..=usize::from(SURFACE_CHUNK_INTERVALS) {
        let left = &first.vertices[row * 17 + 16];
        let right = &second.vertices[row * 17];
        assert_eq!(left.elevation_mm, right.elevation_mm);
        assert_eq!(left.biome, right.biome);
        assert_eq!(left.water, right.water);
        assert_eq!(left.river_width, right.river_width);
    }
}

#[test]
fn heightfield_rejects_chunks_not_fully_covered_by_the_source_map() {
    let surface = LocalSurfaceMap::sample_location(1234, 2, MacroCoordinate::ORIGIN, 4, 4)
        .expect("bounded surface projection should be available");
    assert!(SurfaceHeightfieldChunk::from_local_surface_map(
        &surface,
        SurfaceChunkCoordinate { x: 0, z: 0 },
    )
    .is_none());
}

#[test]
fn surface_streaming_plan_bounds_active_and_prefetch_sets() {
    let plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::from_millimetres(-1, 0, 16_000),
        SurfaceChunkStreamingConfig {
            active_radius: 1,
            prefetch_radius: 2,
            max_resident_chunks: 25,
        },
    )
    .unwrap();

    assert_eq!(plan.origin, SurfaceChunkCoordinate { x: -1, z: 1 });
    assert_eq!(plan.active.len(), 9);
    assert_eq!(plan.prefetch.len(), 16);
    assert_eq!(plan.omitted_prefetch_chunks, 0);
    assert!(plan.active.contains(&plan.origin));
    assert!(!plan.prefetch.contains(&plan.origin));
}

#[test]
fn surface_streaming_plan_truncates_only_far_prefetch_chunks() {
    let plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::ORIGIN,
        SurfaceChunkStreamingConfig {
            active_radius: 1,
            prefetch_radius: 3,
            max_resident_chunks: 20,
        },
    )
    .unwrap();

    assert_eq!(plan.active.len(), 9);
    assert_eq!(plan.prefetch.len(), 11);
    assert_eq!(plan.omitted_prefetch_chunks, 29);
    assert!(plan
        .prefetch
        .iter()
        .all(|coordinate| { coordinate.x.abs() <= 3 && coordinate.z.abs() <= 3 }));
}

#[test]
fn surface_streaming_plan_rejects_capacity_below_active_square() {
    assert_eq!(
        SurfaceChunkStreamingPlan::around(
            GlobalSpatialPosition::ORIGIN,
            SurfaceChunkStreamingConfig {
                active_radius: 1,
                prefetch_radius: 2,
                max_resident_chunks: 8,
            },
        ),
        Err(ChunkStreamingError::InsufficientActiveCapacity {
            required: 9,
            supplied: 8,
        })
    );
}

#[test]
fn surface_streaming_plan_rejects_invalid_radius_bounds() {
    assert_eq!(
        SurfaceChunkStreamingPlan::around(
            GlobalSpatialPosition::ORIGIN,
            SurfaceChunkStreamingConfig {
                active_radius: 2,
                prefetch_radius: 1,
                max_resident_chunks: 25,
            },
        ),
        Err(ChunkStreamingError::InvalidRadius)
    );
    assert_eq!(
        SurfaceChunkStreamingPlan::around(
            GlobalSpatialPosition::ORIGIN,
            SurfaceChunkStreamingConfig {
                active_radius: 0,
                prefetch_radius: SurfaceChunkStreamingConfig::MAX_RADIUS + 1,
                max_resident_chunks: 1,
            },
        ),
        Err(ChunkStreamingError::InvalidRadius)
    );
}

#[test]
fn residency_cache_reuses_overlapping_chunks_and_evicts_departed_chunks() {
    let surface = LocalSurfaceMap::sample_location(1234, 2, MacroCoordinate::ORIGIN, 64, 48)
        .expect("bounded surface projection should be available");
    let config = SurfaceChunkStreamingConfig {
        active_radius: 0,
        prefetch_radius: 1,
        max_resident_chunks: 9,
    };
    let first_plan =
        SurfaceChunkStreamingPlan::around(GlobalSpatialPosition::ORIGIN, config).unwrap();
    let mut residency = SurfaceChunkResidency::default();

    let first = residency.reconcile(&surface, &first_plan);
    assert_eq!(first.loaded, 9);
    assert_eq!(first.evicted, 0);
    assert!(first.plan_changed);
    assert_eq!(residency.active_count(), 1);
    assert_eq!(residency.prefetch_count(), 8);
    assert_eq!(residency.resident_count(), 9);
    assert_eq!(residency.geometry_count(), 9);

    let unchanged = residency.reconcile(&surface, &first_plan);
    assert_eq!(unchanged.loaded, 0);
    assert_eq!(unchanged.evicted, 0);
    assert!(!unchanged.plan_changed);

    let next_plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::from_millimetres(16_000, 0, 0),
        config,
    )
    .unwrap();
    let shifted = residency.reconcile(&surface, &next_plan);
    assert_eq!(shifted.loaded, 3);
    assert_eq!(shifted.evicted, 3);
    assert_eq!(shifted.promoted, 1);
    assert_eq!(shifted.demoted, 1);
    assert_eq!(residency.resident_count(), 9);
    assert!(residency.is_active(SurfaceChunkCoordinate { x: 1, z: 0 }));
    assert!(!residency.is_active(SurfaceChunkCoordinate { x: 0, z: 0 }));
}

#[test]
fn residency_cache_keeps_partial_map_edge_chunks_without_fabricating_geometry() {
    let surface = LocalSurfaceMap::sample_location(1234, 2, MacroCoordinate::ORIGIN, 64, 48)
        .expect("bounded surface projection should be available");
    let plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::from_millimetres(144_000, 0, 0),
        SurfaceChunkStreamingConfig {
            active_radius: 0,
            prefetch_radius: 0,
            max_resident_chunks: 1,
        },
    )
    .unwrap();
    let mut residency = SurfaceChunkResidency::default();

    residency.reconcile(&surface, &plan);

    let edge = residency
        .chunk(SurfaceChunkCoordinate { x: 9, z: 0 })
        .expect("the active edge chunk remains resident");
    assert_eq!(edge.tier, ChunkLoadTier::Active);
    assert!(edge.geometry.is_none());
    assert_eq!(residency.missing_geometry_count(), 1);
}

#[test]
fn residency_exposes_stable_active_and_resident_coordinate_sets() {
    let surface = LocalSurfaceMap::sample_location(1234, 2, MacroCoordinate::ORIGIN, 64, 48)
        .expect("bounded surface projection should be available");
    let plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::ORIGIN,
        SurfaceChunkStreamingConfig {
            active_radius: 0,
            prefetch_radius: 1,
            max_resident_chunks: 9,
        },
    )
    .unwrap();
    let mut residency = SurfaceChunkResidency::default();
    residency.reconcile(&surface, &plan);
    let active = residency.active_coordinates().collect::<Vec<_>>();
    let resident = residency.resident_coordinates().collect::<Vec<_>>();
    assert_eq!(active, plan.active);
    assert_eq!(resident.len(), 9);
    assert!(active
        .iter()
        .all(|coordinate| resident.contains(coordinate)));
    assert!(resident.windows(2).all(|pair| pair[0] < pair[1]));
}
