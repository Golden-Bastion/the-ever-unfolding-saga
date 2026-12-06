use super::*;
use crate::geography::local_surface::GlobalSurfaceSampler;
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

    let first = residency.reconcile(&surface, &first_plan, &[], 0);
    assert_eq!(first.loaded, 9);
    assert_eq!(first.evicted, 0);
    assert!(first.plan_changed);
    assert_eq!(residency.active_count(), 1);
    assert_eq!(residency.prefetch_count(), 8);
    assert_eq!(residency.resident_count(), 9);
    assert_eq!(residency.geometry_count(), 9);

    let unchanged = residency.reconcile(&surface, &first_plan, &[], 0);
    assert_eq!(unchanged.loaded, 0);
    assert_eq!(unchanged.evicted, 0);
    assert!(!unchanged.plan_changed);

    let next_plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::from_millimetres(16_000, 0, 0),
        config,
    )
    .unwrap();
    let shifted = residency.reconcile(&surface, &next_plan, &[], 0);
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

    residency.reconcile(&surface, &plan, &[], 0);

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
    residency.reconcile(&surface, &plan, &[], 0);
    let active = residency.active_coordinates().collect::<Vec<_>>();
    let resident = residency.resident_coordinates().collect::<Vec<_>>();
    assert_eq!(active, plan.active);
    assert_eq!(resident.len(), 9);
    assert!(active
        .iter()
        .all(|coordinate| resident.contains(coordinate)));
    assert!(resident.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn sparse_vertex_modifications_apply_identically_on_shared_chunk_boundaries() {
    let seed = 7_321;
    let anchor = (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            let ruleset = crate::geography::GEOGRAPHY_RULESET_VERSION;
            crate::geography::terrain::sample_surface(seed, ruleset, *coordinate)
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
                && crate::geography::terrain::sample_surface(
                    seed,
                    ruleset,
                    MacroCoordinate::new(coordinate.x + 1, coordinate.y),
                )
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
        })
        .expect("the fixture should contain a positive-elevation anchor");
    let surface = LocalSurfaceMap::sample_location(
        seed,
        crate::geography::GEOGRAPHY_RULESET_VERSION,
        anchor,
        64,
        48,
    )
    .expect("the fixture should produce an outdoor surface");
    let anchor_position = anchor
        .surface_reference_position()
        .expect("the anchor should resolve globally");
    let centre = SurfaceChunkCoordinate::from_global_position(anchor_position);

    let mut seam = None;
    'search: for z in (centre.z - 5)..=(centre.z + 5) {
        for x in (centre.x - 6)..=(centre.x + 6) {
            let left_coordinate = SurfaceChunkCoordinate { x, z };
            let right_coordinate = SurfaceChunkCoordinate { x: x + 1, z };
            let Some(left) =
                SurfaceHeightfieldChunk::from_local_surface_map(&surface, left_coordinate)
            else {
                continue;
            };
            let Some(right) =
                SurfaceHeightfieldChunk::from_local_surface_map(&surface, right_coordinate)
            else {
                continue;
            };
            for row in 0..=usize::from(SURFACE_CHUNK_INTERVALS) {
                let left_vertex = &left.vertices[row * 17 + 16];
                let right_vertex = &right.vertices[row * 17];
                if left_vertex.water == SurfaceWaterFeature::Land
                    && right_vertex.water == SurfaceWaterFeature::Land
                {
                    if let (Some(base_elevation), Some(_)) =
                        (left_vertex.elevation_mm, right_vertex.elevation_mm)
                    {
                        seam = Some((left_coordinate, right_coordinate, row, base_elevation));
                        break 'search;
                    }
                }
            }
        }
    }
    let (left_coordinate, right_coordinate, row, base_elevation) =
        seam.expect("the fixture should contain an adjacent land seam");

    let (origin_x_mm, origin_z_mm) = left_coordinate.origin_xz_mm().unwrap();
    let x_mm = origin_x_mm + SPATIAL_CHUNK_EDGE_MM;
    let z_mm = origin_z_mm + row as i64 * 1_000;
    let modification = SurfaceVertexModification {
        x_mm,
        z_mm,
        elevation_delta_mm: 1_375,
    };
    let modifications = [modification];

    let left = SurfaceHeightfieldChunk::from_local_surface_map_with_modifications(
        &surface,
        left_coordinate,
        &modifications,
    )
    .expect("modified left chunk should reconstruct");
    let right = SurfaceHeightfieldChunk::from_local_surface_map_with_modifications(
        &surface,
        right_coordinate,
        &modifications,
    )
    .expect("modified right chunk should reconstruct");

    let left_vertex = &left.vertices[row * 17 + 16];
    let right_vertex = &right.vertices[row * 17];
    assert_eq!(left_vertex.elevation_mm, Some(base_elevation + 1_375));
    assert_eq!(left_vertex.elevation_mm, right_vertex.elevation_mm);
    assert_eq!(left_vertex.water, right_vertex.water);
}

#[test]
fn residency_refreshes_changed_geometry_and_reconstructs_it_after_eviction() {
    let surface = LocalSurfaceMap::sample_location(1234, 2, MacroCoordinate::ORIGIN, 64, 48)
        .expect("bounded surface projection should be available");
    let coordinate = SurfaceChunkCoordinate { x: 0, z: 0 };
    let base = SurfaceHeightfieldChunk::from_local_surface_map(&surface, coordinate)
        .expect("the origin chunk should be covered");
    let (origin_x_mm, origin_z_mm) = coordinate.origin_xz_mm().unwrap();
    let (vertex_index, vertex) = base
        .vertices
        .iter()
        .enumerate()
        .find(|(_, vertex)| {
            vertex.water == SurfaceWaterFeature::Land
                && vertex.elevation_mm.is_some()
                && vertex.x_mm > 0
                && i64::from(vertex.x_mm) < SPATIAL_CHUNK_EDGE_MM
                && vertex.z_mm > 0
                && i64::from(vertex.z_mm) < SPATIAL_CHUNK_EDGE_MM
        })
        .expect("the origin chunk should contain at least one land vertex");
    let x_mm = origin_x_mm + i64::from(vertex.x_mm);
    let z_mm = origin_z_mm + i64::from(vertex.z_mm);
    let base_elevation = vertex.elevation_mm.unwrap();
    let modifications = [SurfaceVertexModification {
        x_mm,
        z_mm,
        elevation_delta_mm: 640,
    }];

    let config = SurfaceChunkStreamingConfig {
        active_radius: 1,
        prefetch_radius: 1,
        max_resident_chunks: 9,
    };
    let origin_plan = SurfaceChunkStreamingPlan::around(GlobalSpatialPosition::ORIGIN, config)
        .expect("origin residency plan should be valid");
    let mut residency = SurfaceChunkResidency::default();
    residency.reconcile(&surface, &origin_plan, &[], 0);
    let changed = residency.reconcile(&surface, &origin_plan, &modifications, 1);
    assert!(changed.modifications_changed);
    assert_eq!(changed.geometry_rebuilt, 1);
    assert_eq!(changed.active_geometry_rebuilt, 1);
    let modified = residency
        .chunk(coordinate)
        .and_then(|chunk| chunk.geometry.as_ref())
        .expect("the changed resident chunk should retain geometry");
    assert_eq!(
        modified.vertices[vertex_index].elevation_mm,
        Some(base_elevation + 640)
    );

    let away_plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::from_millimetres(48_000, 0, 0),
        config,
    )
    .expect("adjacent residency plan should be valid");
    let away = residency.reconcile(&surface, &away_plan, &modifications, 1);
    assert_eq!(away.evicted, 9);
    assert!(residency.chunk(coordinate).is_none());

    residency.reconcile(&surface, &origin_plan, &modifications, 1);
    let reconstructed = residency
        .chunk(coordinate)
        .and_then(|chunk| chunk.geometry.as_ref())
        .expect("the evicted chunk should reconstruct from persistent modifications");
    assert_eq!(
        reconstructed.vertices[vertex_index].elevation_mm,
        Some(base_elevation + 640)
    );
}

#[test]
fn terrain_edit_signatures_invalidate_only_intersecting_chunks_and_shared_edges() {
    let interior = [SurfaceVertexModification {
        x_mm: 8_000,
        z_mm: 8_000,
        elevation_delta_mm: 500,
    }];
    let origin = SurfaceChunkCoordinate { x: 0, z: 0 };
    let east = SurfaceChunkCoordinate { x: 1, z: 0 };
    let empty_origin = surface_vertex_modification_signature(origin, &[]);
    let empty_east = surface_vertex_modification_signature(east, &[]);

    assert_ne!(
        surface_vertex_modification_signature(origin, &interior),
        empty_origin
    );
    assert_eq!(
        surface_vertex_modification_signature(east, &interior),
        empty_east,
        "an edit inside one chunk must not invalidate an unrelated neighbor"
    );

    let shared_edge = [SurfaceVertexModification {
        x_mm: SPATIAL_CHUNK_EDGE_MM,
        z_mm: 8_000,
        elevation_delta_mm: -750,
    }];
    assert_ne!(
        surface_vertex_modification_signature(origin, &shared_edge),
        empty_origin
    );
    assert_ne!(
        surface_vertex_modification_signature(east, &shared_edge),
        empty_east,
        "a shared-edge edit must invalidate both chunks that sample the vertex"
    );
}

#[test]
fn global_surface_reconstruction_completes_chunks_outside_local_map_bounds() {
    let seed = 7_321;
    let anchor = (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            let ruleset = crate::geography::GEOGRAPHY_RULESET_VERSION;
            crate::geography::terrain::sample_surface(seed, ruleset, *coordinate)
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
                && crate::geography::terrain::sample_surface(
                    seed,
                    ruleset,
                    MacroCoordinate::new(coordinate.x + 1, coordinate.y),
                )
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
        })
        .expect("the fixture should contain a stable land anchor");
    let surface = LocalSurfaceMap::sample_location(seed, 2, anchor, 8, 8)
        .expect("small bounded surface projection should be available");
    let anchor_position = anchor.surface_reference_position().unwrap();
    let coordinate = SurfaceChunkCoordinate {
        x: anchor_position.x_mm.div_euclid(SPATIAL_CHUNK_EDGE_MM) + 1,
        z: anchor_position.z_mm.div_euclid(SPATIAL_CHUNK_EDGE_MM),
    };

    assert!(
        SurfaceHeightfieldChunk::from_local_surface_map(&surface, coordinate).is_none(),
        "the chunk must extend beyond the local map's east boundary"
    );

    let (origin_x_mm, origin_z_mm) = coordinate.origin_xz_mm().unwrap();
    let mut sampler = GlobalSurfaceSampler::new(seed, 2);
    let base = sampler
        .sample_at_global_position(origin_x_mm, origin_z_mm)
        .and_then(|sample| sample.height_above_sea_level_mm())
        .expect("the selected adjacent chunk vertex should remain calibrated land");
    let modifications = [SurfaceVertexModification {
        x_mm: origin_x_mm,
        z_mm: origin_z_mm,
        elevation_delta_mm: 420,
    }];
    let chunk = SurfaceHeightfieldChunk::from_global_surface_sampler_with_modifications(
        &mut sampler,
        coordinate,
        &modifications,
    )
    .expect("global reconstruction should not depend on local map coverage");
    assert_eq!(chunk.vertices.len(), SURFACE_CHUNK_VERTEX_COUNT);
    assert_eq!(chunk.vertices[0].elevation_mm, Some(base + 420));
}

#[test]
fn global_surface_residency_reconciles_chunks_outside_the_local_projection() {
    let surface = LocalSurfaceMap::sample_location(1_234, 2, MacroCoordinate::ORIGIN, 8, 8)
        .expect("bounded surface projection should be available");
    let player_position = GlobalSpatialPosition::from_millimetres(40_000, 0, 8_000);
    let plan = SurfaceChunkStreamingPlan::around(
        player_position,
        SurfaceChunkStreamingConfig {
            active_radius: 0,
            prefetch_radius: 0,
            max_resident_chunks: 1,
        },
    )
    .expect("single-chunk plan should be valid");
    let mut sampler = GlobalSurfaceSampler::new(1_234, 2);
    let mut residency = SurfaceChunkResidency::default();

    assert!(SurfaceHeightfieldChunk::from_local_surface_map(
        &surface,
        plan.active[0]
    )
    .is_none());
    let delta = residency.reconcile_global(&mut sampler, &plan, &[], 0);
    assert_eq!(delta.loaded, 1);
    assert_eq!(residency.geometry_count(), 1);
    assert!(residency
        .chunk(plan.active[0])
        .is_some_and(|chunk| chunk.geometry.is_some()));
}

