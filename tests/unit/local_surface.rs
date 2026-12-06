use super::*;

use crate::geography::river_geometry::RiverPosition;
use crate::geography::{climate, terrain, MacroCoordinate, GEOGRAPHY_RULESET_VERSION};

#[test]
fn location_projection_is_deterministic_and_keeps_macro_and_tile_resolutions_separate() {
    let seed = 41;
    let anchor = MacroCoordinate::new(1_237, -842);
    let first =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();
    let second =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();

    assert_eq!(first, second);
    assert_eq!(first.dimensions(), (64, 48));
    assert_eq!(first.sample_dimensions(), (9, 7));

    let center = first.sample_at_tile(32, 24).unwrap();
    assert_eq!(
        center.biome(),
        climate::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, anchor)
            .unwrap()
            .biome()
    );
    assert!(first.sample_at_tile(64, 24).is_none());
}

#[test]
fn map_dimensions_define_fixed_four_metre_tiles_and_exact_global_positions() {
    let seed = 7_321;
    let anchor = (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, *coordinate)
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
        })
        .expect("the fixture should contain a surface-land anchor");
    let anchor_position = anchor.surface_reference_position().unwrap();
    let cases = [
        (64, 48, (9, 7)),
        (80, 56, (11, 9)),
        (96, 64, (13, 9)),
        (32, 24, (5, 5)),
    ];

    for (width, height, expected_samples) in cases {
        let surface = LocalSurfaceMap::sample_location(
            seed,
            GEOGRAPHY_RULESET_VERSION,
            anchor,
            width,
            height,
        )
        .unwrap();
        assert_eq!(
            surface.physical_extent_mm(),
            (
                i64::from(width) * LOCAL_SURFACE_TILE_SIZE_MM,
                i64::from(height) * LOCAL_SURFACE_TILE_SIZE_MM,
            )
        );
        assert_eq!(surface.sample_dimensions(), expected_samples);

        let centre = surface
            .global_position_at_map_offset_mm(
                i64::from(width) * LOCAL_SURFACE_TILE_SIZE_MM / 2,
                i64::from(height) * LOCAL_SURFACE_TILE_SIZE_MM / 2,
            )
            .unwrap();
        assert_eq!(centre.x_mm, anchor_position.x_mm);
        assert_eq!(centre.z_mm, anchor_position.z_mm);
        assert_eq!(
            centre.y_mm,
            terrain::surface_height_above_sea_level_mm(
                terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, anchor)
                    .unwrap()
                    .elevation_q16()
            )
            .unwrap()
        );

        let east_south_tile = surface
            .global_position_at_tile_center(width / 2, height / 2)
            .unwrap();
        assert_eq!(
            east_south_tile.x_mm,
            anchor_position.x_mm + LOCAL_SURFACE_TILE_SIZE_MM / 2
        );
        assert_eq!(
            east_south_tile.z_mm,
            anchor_position.z_mm + LOCAL_SURFACE_TILE_SIZE_MM / 2
        );
        assert!(surface
            .global_position_at_tile_center(width, height / 2)
            .is_none());
        assert!(surface.global_position_at_map_offset_mm(-1, 0).is_none());
    }
}

#[test]
fn global_horizontal_positions_remain_available_without_surface_elevation() {
    let seed = 7_321;
    let water_anchor = (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, *coordinate)
                .is_some_and(|sample| !sample.is_land() && sample.elevation_q16() < 0)
        })
        .expect("the fixture should contain an ocean anchor");
    let anchor_position = water_anchor.surface_reference_position().unwrap();
    let surface =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, water_anchor, 64, 48)
            .unwrap();
    let center_offset = (
        64 * LOCAL_SURFACE_TILE_SIZE_MM / 2,
        48 * LOCAL_SURFACE_TILE_SIZE_MM / 2,
    );

    assert!(surface
        .global_position_at_map_offset_mm(center_offset.0, center_offset.1)
        .is_none());
    assert_eq!(
        surface.global_horizontal_position_at_map_offset_mm(center_offset.0, center_offset.1),
        Some((anchor_position.x_mm, anchor_position.z_mm))
    );
    assert!(surface
        .global_horizontal_position_at_tile_center(32, 24)
        .is_some());
    assert!(surface
        .global_horizontal_position_at_tile_center(64, 24)
        .is_none());
}

#[test]
fn continuous_local_offsets_preserve_sub_tile_global_movement() {
    let seed = 7_321;
    let anchor = (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, *coordinate)
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
        })
        .expect("the fixture should contain a surface-land anchor");
    let surface =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();
    let first = surface
        .global_position_at_map_offset_mm(128_000, 96_000)
        .unwrap();
    let second = surface
        .global_position_at_map_offset_mm(128_375, 96_625)
        .unwrap();

    assert_eq!(second.x_mm - first.x_mm, 375);
    assert_eq!(second.z_mm - first.z_mm, 625);
}

#[test]
fn global_surface_positions_resolve_back_to_their_local_tiles() {
    let seed = 7_321;
    let anchor = (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, *coordinate)
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
        })
        .expect("the fixture should contain a positive-elevation land anchor");

    for (width, height) in [(64, 48), (80, 56), (96, 64), (32, 24)] {
        let surface = LocalSurfaceMap::sample_location(
            seed,
            GEOGRAPHY_RULESET_VERSION,
            anchor,
            width,
            height,
        )
        .unwrap();
        for (tile_x, tile_y) in [(width / 2, height / 2), (width / 2 + 1, height / 2 + 1)] {
            let global = surface
                .global_position_at_tile_center(tile_x, tile_y)
                .expect("interior surface tile should have a calibrated ground height");
            let expected_offset = (
                i64::from(tile_x) * LOCAL_SURFACE_TILE_SIZE_MM + LOCAL_SURFACE_TILE_SIZE_MM / 2,
                i64::from(tile_y) * LOCAL_SURFACE_TILE_SIZE_MM + LOCAL_SURFACE_TILE_SIZE_MM / 2,
            );
            assert_eq!(
                surface.map_offset_mm_at_global_position(global),
                Some(expected_offset)
            );
            assert_eq!(
                surface.tile_for_global_position(global),
                Some(crate::geography::local_surface::LocalSurfaceTile {
                    x: tile_x,
                    y: tile_y,
                })
            );
        }

        let anchor_position = anchor.surface_reference_position().unwrap();
        let outside = crate::spatial_chunks::GlobalSpatialPosition::from_millimetres(
            anchor_position.x_mm + i64::from(width) * LOCAL_SURFACE_TILE_SIZE_MM / 2 + 1,
            0,
            anchor_position.z_mm,
        );
        assert!(surface.map_offset_mm_at_global_position(outside).is_none());
        assert!(surface.tile_for_global_position(outside).is_none());
    }
}

#[test]
fn route_edge_projection_uses_the_exact_metric_map_boundary() {
    use crate::geography::local_surface::LocalSurfaceEdgeSide;

    let anchor = MacroCoordinate::new(1_237, -842);
    let surface =
        LocalSurfaceMap::sample_location(41, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();

    let east = surface
        .route_edge(
            &[anchor, MacroCoordinate::new(anchor.x + 32, anchor.y + 8)],
            true,
        )
        .unwrap();
    assert_eq!(east.side, LocalSurfaceEdgeSide::East);
    assert_eq!(east.offset_q16, 43_690);

    // A 64×48 map is wider than it is tall, so this diagonal leaves the south edge first.
    let south = surface
        .route_edge(
            &[anchor, MacroCoordinate::new(anchor.x + 32, anchor.y + 32)],
            true,
        )
        .unwrap();
    assert_eq!(south.side, LocalSurfaceEdgeSide::South);
    assert_eq!(south.offset_q16, 57_343);

    // At endpoint B, the first segment is followed in reverse travel direction.
    let west = surface
        .route_edge(
            &[MacroCoordinate::new(anchor.x - 32, anchor.y - 8), anchor],
            false,
        )
        .unwrap();
    assert_eq!(west.side, LocalSurfaceEdgeSide::West);
    assert_eq!(west.offset_q16, 21_845);

    assert!(surface
        .route_edge(
            &[MacroCoordinate::new(anchor.x - 32, anchor.y), anchor],
            true,
        )
        .is_none());
}

#[test]
fn exact_macro_positions_project_to_local_tiles_and_reject_outside_points() {
    let anchor = MacroCoordinate::new(-17, 23);
    let surface =
        LocalSurfaceMap::sample_location(41, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();
    let center = RiverPosition {
        x_q16: anchor.x * crate::geography::river_geometry::RIVER_POSITION_SCALE,
        y_q16: anchor.y * crate::geography::river_geometry::RIVER_POSITION_SCALE,
    };
    assert_eq!(
        surface.tile_for_position(center),
        Some(crate::geography::local_surface::LocalSurfaceTile { x: 32, y: 24 })
    );
    assert!(surface
        .tile_for_position(RiverPosition {
            x_q16: center.x_q16 + 5 * crate::geography::river_geometry::RIVER_POSITION_SCALE,
            y_q16: center.y_q16,
        })
        .is_none());
}

#[test]
fn generated_river_channels_occupy_only_their_local_tile_footprint() {
    use crate::geography::hydrology::{self, SurfaceWaterKind};
    use crate::geography::watershed;

    let fixture = [8_211, 42, 1_701, 7_321, 12_345, 1, 2, 3]
        .into_iter()
        .find_map(|seed| {
            for coarse_y in -48..=48 {
                for coarse_x in -48..=48 {
                    let coordinate = watershed::cell_center(coarse_x, coarse_y)?;
                    let Some(sample) =
                        hydrology::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, coordinate)
                    else {
                        continue;
                    };
                    if let SurfaceWaterKind::River(river) = sample.kind() {
                        if river.network_id(seed, GEOGRAPHY_RULESET_VERSION).is_some()
                            && river
                                .flow_direction(seed, GEOGRAPHY_RULESET_VERSION)
                                .is_some()
                        {
                            return Some((seed, coordinate));
                        }
                    }
                }
            }
            None
        })
        .expect("expected a deterministic river suitable for local projection");

    let (seed, anchor) = fixture;
    let surface =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();

    let center = surface.sample_at_tile(32, 24).unwrap();
    assert!(center.is_river());
    assert!(matches!(center.water(), SurfaceWaterFeature::Lake));
    assert!(center.river_width().is_some());

    let mut global_sampler = GlobalSurfaceSampler::new(seed, GEOGRAPHY_RULESET_VERSION);
    let (global_x_mm, global_z_mm) = surface
        .global_horizontal_position_at_tile_center(32, 24)
        .unwrap();
    assert_eq!(
        global_sampler.sample_at_global_position(global_x_mm, global_z_mm),
        Some(center),
        "global sampling should preserve river classification and width"
    );

    let river_tiles = (0..48)
        .flat_map(|y| (0..64).map(move |x| (x, y)))
        .filter(|(x, y)| {
            surface
                .sample_at_tile(*x, *y)
                .is_some_and(|sample| sample.is_river())
        })
        .count();
    assert!(river_tiles > 0);
    assert!(river_tiles < 64 * 48);
}

#[test]
fn macro_sample_axis_covers_fractional_metric_bounds_with_integer_samples() {
    let scale = crate::geography::river_geometry::RIVER_POSITION_SCALE;
    let samples = sample_axis(-17, 4 * scale).unwrap();
    assert_eq!(samples.len(), 9);
    assert_eq!(samples.first(), Some(&-21));
    assert_eq!(samples.get(4), Some(&-17));
    assert_eq!(samples.last(), Some(&-13));

    let half_sample = sample_axis(-17, 3 * scale + scale / 2).unwrap();
    assert_eq!(half_sample.len(), 9);
    assert_eq!(half_sample.first(), Some(&-21));
    assert_eq!(half_sample.last(), Some(&-13));

    let maximum = sample_axis(10, 8 * scale).unwrap();
    assert_eq!(maximum.len(), 17);
    assert_eq!(maximum.first(), Some(&2));
    assert_eq!(maximum.last(), Some(&18));
    assert!(sample_axis(10, 9 * scale).is_none());
}

#[test]
fn projection_rejects_underground_and_invalid_local_dimensions() {
    assert!(LocalSurfaceMap::sample_location(
        1,
        GEOGRAPHY_RULESET_VERSION,
        MacroCoordinate::in_stratum(0, 0, -1),
        64,
        48,
    )
    .is_none());
    assert!(LocalSurfaceMap::sample_location(
        1,
        GEOGRAPHY_RULESET_VERSION,
        MacroCoordinate::ORIGIN,
        0,
        48,
    )
    .is_none());
    assert!(LocalSurfaceMap::sample_location(
        1,
        GEOGRAPHY_RULESET_VERSION,
        MacroCoordinate::ORIGIN,
        129,
        48,
    )
    .is_none());
}

#[test]
fn sample_axis_rejects_coordinate_overflow() {
    let scale = crate::geography::river_geometry::RIVER_POSITION_SCALE;
    assert!(sample_axis(i64::MAX, scale).is_none());
    assert!(sample_axis(i64::MIN, scale).is_none());
}

#[test]
fn surface_samples_retain_elevation_shoreline_and_moisture_for_presentation() {
    use crate::geography::{coast, terrain};

    let seed = 41;
    let anchor = MacroCoordinate::new(1_237, -842);
    let surface =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();
    let sample = surface.grid_sample(4, 3).unwrap();
    let terrain = terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, anchor).unwrap();
    let climate = climate::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, anchor).unwrap();
    let shoreline = coast::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, anchor).unwrap();

    assert_eq!(sample.elevation_q16(), terrain.elevation_q16());
    assert_eq!(
        sample.mountain_ridge_strength_q16(),
        terrain.mountain_ridge_strength_q16()
    );
    assert_eq!(sample.moisture_q16(), climate.moisture_q16());
    assert_eq!(sample.shoreline_mask(), shoreline.opposite_terrain_mask());
    assert_eq!(sample.is_shoreline(), shoreline.is_shoreline());
    assert_eq!(
        sample.shoreline_strength_q16(),
        if shoreline.is_shoreline() {
            u16::MAX
        } else {
            0
        }
    );
}

#[test]
fn continuous_surface_fields_are_bilinearly_interpolated_but_categories_remain_nearest() {
    let sample = |biome, elevation, ridge, moisture, shoreline| LocalSurfaceSample {
        biome,
        water: SurfaceWaterFeature::Land,
        elevation_q16: elevation,
        mountain_ridge_strength_q16: ridge,
        moisture_q16: moisture,
        shoreline_mask: if shoreline == 0 { 0 } else { 1 },
        shoreline_strength_q16: shoreline,
        mountain_barrier: false,
        river_width: None,
    };
    let surface = LocalSurfaceMap {
        anchor: MacroCoordinate::ORIGIN,
        world_seed: 0,
        ruleset_version: GEOGRAPHY_RULESET_VERSION,
        radius_x_q16: 15 * 4_096,
        radius_y_q16: 15 * 4_096,
        sample_origin_x: -1,
        sample_origin_y: -1,
        tile_width: 15,
        tile_height: 15,
        sample_width: 2,
        sample_height: 2,
        samples: vec![
            sample(Biome::Grassland, 0, 0, 0, 0),
            sample(Biome::Desert, 100, 1_000, 10_000, u16::MAX),
            sample(Biome::Tundra, 200, 2_000, 20_000, u16::MAX),
            sample(Biome::Alpine, 300, 3_000, 30_000, 0),
        ],
        river_tiles: vec![None; 15 * 15],
    };

    // Tile (1, 1) lies one quarter of the way between the four sample centers.
    let projected = surface.sample_at_tile(1, 1).unwrap();
    assert_eq!(projected.elevation_q16(), 75);
    assert_eq!(projected.mountain_ridge_strength_q16(), 750);
    assert_eq!(projected.moisture_q16(), 7_500);
    assert_eq!(projected.shoreline_strength_q16(), 24_575);

    // Discrete world classifications and the directional mask still come
    // from the nearest authoritative macro sample.
    assert_eq!(projected.biome(), Biome::Grassland);
    assert_eq!(projected.water(), SurfaceWaterFeature::Land);
    assert_eq!(projected.shoreline_mask(), 0);
    assert!(!projected.is_shoreline());
}

#[test]
fn interpolation_is_symmetric_around_the_location_anchor() {
    let seed = 41;
    let anchor = MacroCoordinate::new(1_237, -842);
    let surface =
        LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48).unwrap();
    let anchor_sample = surface.grid_sample(4, 3).unwrap();
    let surrounding = [
        surface.sample_at_tile(31, 23).unwrap(),
        surface.sample_at_tile(32, 23).unwrap(),
        surface.sample_at_tile(31, 24).unwrap(),
        surface.sample_at_tile(32, 24).unwrap(),
    ];

    let average_elevation = surrounding
        .iter()
        .map(|sample| i64::from(sample.elevation_q16()))
        .sum::<i64>()
        / 4;
    let average_ridge = surrounding
        .iter()
        .map(|sample| i64::from(sample.mountain_ridge_strength_q16()))
        .sum::<i64>()
        / 4;
    let average_moisture = surrounding
        .iter()
        .map(|sample| i64::from(sample.moisture_q16()))
        .sum::<i64>()
        / 4;

    assert!((average_elevation - i64::from(anchor_sample.elevation_q16())).abs() <= 2);
    assert!((average_ridge - i64::from(anchor_sample.mountain_ridge_strength_q16())).abs() <= 2);
    assert!((average_moisture - i64::from(anchor_sample.moisture_q16())).abs() <= 2);
}

#[test]
fn global_surface_sampler_matches_even_sized_local_projections_and_extends_beyond_them() {
    let seed = 41;
    let anchor = MacroCoordinate::new(1_237, -842);
    let surface = LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48)
        .expect("the bounded local projection should be available");
    let mut sampler = GlobalSurfaceSampler::new(seed, GEOGRAPHY_RULESET_VERSION);

    for (tile_x, tile_y) in [(0, 0), (1, 1), (17, 31), (32, 24), (55, 12), (63, 47)] {
        let (x_mm, z_mm) = surface
            .global_horizontal_position_at_tile_center(tile_x, tile_y)
            .expect("selected tile should have a global position");
        assert_eq!(
            sampler.sample_at_global_position(x_mm, z_mm),
            surface.sample_at_tile(tile_x, tile_y),
            "global sampling should preserve the established even-sized local projection"
        );
    }

    let anchor_position = anchor.surface_reference_position().unwrap();
    let outside_x = anchor_position.x_mm + 64 * LOCAL_SURFACE_TILE_SIZE_MM / 2 + 32_000;
    let outside = crate::spatial_chunks::GlobalSpatialPosition::from_millimetres(
        outside_x,
        0,
        anchor_position.z_mm,
    );
    assert!(
        surface.map_offset_mm_at_global_position(outside).is_none(),
        "the test position must lie beyond the bounded local map"
    );
    assert_eq!(
        surface.unbounded_map_offset_mm_at_global_position(outside),
        Some((
            i64::from(64) * LOCAL_SURFACE_TILE_SIZE_MM + 32_000,
            i64::from(48) * LOCAL_SURFACE_TILE_SIZE_MM / 2,
        )),
        "the unbounded projection should preserve the anchor-relative map frame"
    );
    let outside_west = crate::spatial_chunks::GlobalSpatialPosition::from_millimetres(
        anchor_position.x_mm - 64 * LOCAL_SURFACE_TILE_SIZE_MM / 2 - 32_000,
        0,
        anchor_position.z_mm,
    );
    assert!(surface
        .map_offset_mm_at_global_position(outside_west)
        .is_none());
    assert_eq!(
        surface.unbounded_map_offset_mm_at_global_position(outside_west),
        Some((-32_000, i64::from(48) * LOCAL_SURFACE_TILE_SIZE_MM / 2)),
        "the unbounded projection should preserve negative offsets west of the map"
    );
    assert!(
        sampler
            .sample_at_global_position(outside.x_mm, outside.z_mm)
            .is_some(),
        "global geography should remain sampleable outside the old map rectangle"
    );
}

#[test]
fn global_surface_sampling_is_order_independent_at_negative_coordinates() {
    let coordinates = [
        (-2_400_001, -1_600_003),
        (-2_368_000, -1_568_000),
        (-2_352_000, -1_552_000),
        (-2_336_000, -1_536_000),
    ];
    let mut forward = GlobalSurfaceSampler::new(7_321, GEOGRAPHY_RULESET_VERSION);
    let mut reverse = GlobalSurfaceSampler::new(7_321, GEOGRAPHY_RULESET_VERSION);
    let expected = coordinates
        .iter()
        .map(|(x, z)| forward.sample_at_global_position(*x, *z))
        .collect::<Vec<_>>();
    let mut actual = vec![None; coordinates.len()];
    for index in (0..coordinates.len()).rev() {
        let (x, z) = coordinates[index];
        actual[index] = reverse.sample_at_global_position(x, z);
    }
    assert_eq!(actual, expected);
}
