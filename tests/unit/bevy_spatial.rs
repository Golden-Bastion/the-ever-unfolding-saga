use super::*;
use crate::geography::local_surface::LocalSurfaceMap;
use crate::geography::{terrain, MacroCoordinate, GEOGRAPHY_RULESET_VERSION};
use crate::spatial::{configure_map_exits, generate_local_map};
use crate::spatial_streaming::SurfaceHeightfieldVertex;

fn positive_elevation_test_surface() -> LocalSurfaceMap {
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

    LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48)
        .expect("the fixture should produce an outdoor surface")
}

#[test]
fn player_global_surface_position_round_trips_continuous_local_offsets() {
    let surface = positive_elevation_test_surface();
    let local_position = Vec2::new(32.09375, 24.15625);

    let global_position = global_surface_position_at_local_position(&surface, local_position)
        .expect("the in-bounds land position should have a calibrated global position");

    assert_eq!(
        surface.map_offset_mm_at_global_position(global_position),
        Some((128_375, 96_625))
    );
    assert_eq!(
        local_exploration_position_at_global_surface_position(&surface, global_position),
        Some(local_position)
    );
}

#[test]
fn player_global_surface_projection_rejects_invalid_or_mismatched_positions() {
    let surface = positive_elevation_test_surface();

    for position in [
        Vec2::new(-0.25, 24.0),
        Vec2::new(64.1, 24.0),
        Vec2::new(32.0, f32::NAN),
        Vec2::new(f32::INFINITY, 24.0),
    ] {
        assert!(global_surface_position_at_local_position(&surface, position).is_none());
    }

    let global_position =
        global_surface_position_at_local_position(&surface, Vec2::new(32.0, 24.0))
            .expect("the surface centre should have a calibrated position");
    let elevated_position = GlobalSpatialPosition::from_millimetres(
        global_position.x_mm,
        global_position.y_mm + 1,
        global_position.z_mm,
    );
    assert!(
        local_exploration_position_at_global_surface_position(&surface, elevated_position)
            .is_none()
    );

    let outside_position = GlobalSpatialPosition::from_millimetres(
        global_position.x_mm + 1_000_000,
        global_position.y_mm,
        global_position.z_mm,
    );
    assert!(
        local_exploration_position_at_global_surface_position(&surface, outside_position).is_none()
    );
}

#[test]
fn footstep_stride_distance_is_direction_independent_in_screen_space() {
    let horizontal = screen_direction_to_world(Vec2::X);
    let vertical = screen_direction_to_world(Vec2::Y);

    assert!((projected_screen_delta(horizontal).length() - 1.0).abs() < 0.000_1);
    assert!((projected_screen_delta(vertical).length() - 1.0).abs() < 0.000_1);
}

#[test]
fn realistic_footsteps_follow_ground_material_and_biome() {
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Sand, Some(Biome::Desert), false),
        FootstepSurface::Dirt
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Rubble, Some(Biome::Alpine), false),
        FootstepSurface::Gravel
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Floor, Some(Biome::Grassland), false),
        FootstepSurface::Grass
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Floor, Some(Biome::Tundra), false),
        FootstepSurface::Snow
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Ford, Some(Biome::Grassland), false),
        FootstepSurface::ShallowWater
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Bridge, None, false),
        FootstepSurface::Wood
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Floor, None, true),
        FootstepSurface::Stone
    );
    assert_eq!(
        footstep_surface_for_terrain(Terrain::Floor, None, false),
        FootstepSurface::Stone
    );
}

#[test]
fn looted_corpses_keep_spatial_actor_placements_without_becoming_searchable() {
    let mut game = crate::model::create_new_state(
        "Looted Corpse",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let location_id = game.character.location_id;
    game.corpses.push(crate::model::Corpse {
        id: 807,
        former_name: "A Fallen Traveller".into(),
        former_title: "Wanderer".into(),
        location_id,
        scavenged: true,
        ..Default::default()
    });
    let mut map = generate_local_map(
        807,
        format!("location.{location_id}"),
        LocalMapConfig::default(),
    );

    sync_map_interactable_placements(&mut map, &game, location_id, None);

    assert!(map.interactables.iter().any(|placement| {
        placement.entity_id == 807 && placement.kind == SpatialEntityKind::Corpse
    }));
    assert!(
        crate::interaction_actions::discover_available_interactions(
            &map,
            &game,
            (f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5)
        )
        .iter()
        .all(|interaction| interaction.target
            != crate::interaction_actions::InteractionTarget::Corpse(807)),
        "looted corpses remain visible but cannot be searched again"
    );
}

#[test]
fn spatial_hud_condition_summary_has_a_clear_empty_state() {
    assert_eq!(format_condition_summary(&[]), "Conditions: none");
    let conditions = vec![
        Condition::new("Wounded", 3, 1),
        Condition::new("Exhausted", 1, 1),
    ];
    assert_eq!(
        format_condition_summary(&conditions),
        "Conditions: Wounded, Exhausted"
    );
}

#[test]
fn expanded_spatial_health_header_is_reserved_in_the_camera_viewport() {
    assert_eq!(SPATIAL_HEADER_HEIGHT_PX, 88.0);
    assert_eq!(SPATIAL_HEADER_ROW_HEIGHT_PX, 64.0);
    assert_eq!(SPATIAL_HEALTH_GAUGE_HEIGHT_PX, 20.0);
    assert_eq!(spatial_camera_viewport_top(1.0), 104);
    assert_eq!(spatial_camera_viewport_top(2.0), 208);
}

#[test]
fn local_map_dimensions_preserve_compact_shrine_interiors() {
    assert_eq!(
        local_map_config_for_layout(Some("shrine_chamber")),
        LocalMapConfig {
            width: 32,
            height: 24,
        }
    );
    assert_eq!(
        local_map_config_for_layout(Some("ashen_gate_causeway")),
        LocalMapConfig::default()
    );
}

#[test]
fn spatial_world_update_initializes_with_disjoint_sprite_queries() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default())
        .init_resource::<SpatialExplorationState>()
        .init_resource::<NavigationState>()
        .init_resource::<crate::bevy_gameplay::GameplayRuntimeState>()
        .init_resource::<SpatialRenderAssets>()
        .add_systems(Update, update_spatial_world);

    // Bevy validates query access during system initialization/execution. This
    // smoke test catches mutable Sprite query overlaps before platform startup.
    app.update();
}

#[test]
fn moving_sprite_depth_tracks_continuous_ground_position() {
    let center = Vec2::new(7.5, 8.5);
    let behind = Vec2::new(7.1, 8.2);
    let ahead = Vec2::new(7.9, 8.8);
    assert!(depth_for_position(behind) < depth_for_position(center));
    assert!(depth_for_position(center) < depth_for_position(ahead));
    assert!(depth_for_position(center) + PLAYER_DEPTH_OFFSET > depth_for(center));
}

#[test]
fn ground_terrain_never_occludes_actors_at_different_map_depths() {
    for terrain in [
        Terrain::Floor,
        Terrain::Ash,
        Terrain::Rubble,
        Terrain::Sand,
        Terrain::Water,
        Terrain::Ford,
        Terrain::Bridge,
    ] {
        for actor_position in [
            Vec2::new(0.5, 0.5),
            Vec2::new(6.5, 7.5),
            Vec2::new(22.5, 14.5),
        ] {
            let terrain_center = actor_position + Vec2::new(0.5, 0.5);
            assert!(
                terrain_depth(terrain, terrain_center)
                    < depth_for_position(actor_position) + PLAYER_DEPTH_OFFSET,
                "{terrain:?} terrain must render behind actor at {actor_position:?}"
            );
        }
    }
}

#[test]
fn wall_tops_and_faces_keep_depth_based_occlusion() {
    let wall_center = Vec2::new(6.5, 7.5);
    let top_depth = terrain_depth(Terrain::Wall, wall_center);
    let face_depth = wall_face_depth(wall_center);
    let actor_behind_top = wall_center - Vec2::splat(0.1);
    let actor_in_front_of_top = wall_center + Vec2::splat(0.1);
    let actor_behind_face = wall_center + Vec2::splat(0.4);
    let actor_in_front_of_face = wall_center + Vec2::splat(0.6);

    assert!(depth_for_position(actor_behind_top) + PLAYER_DEPTH_OFFSET < top_depth);
    assert!(depth_for_position(actor_in_front_of_top) + PLAYER_DEPTH_OFFSET > top_depth);
    assert!(
        top_depth < depth_for_position(wall_center) + PLAYER_DEPTH_OFFSET,
        "an actor and wall top at equal ground depth must render with the actor in front"
    );
    assert!(depth_for_position(actor_behind_face) + PLAYER_DEPTH_OFFSET < face_depth);
    assert!(depth_for_position(actor_in_front_of_face) + PLAYER_DEPTH_OFFSET > face_depth);
}

#[test]
fn spatial_actor_visual_roles_use_distinct_mod_ready_asset_candidates() {
    assert_eq!(
        SpatialActorVisualKind::Npc.asset_candidates(),
        &[
            "spatial/actors/npc.png",
            "spatial/player_oathbound.png",
            "icons/ui/character.png",
        ][..]
    );
    assert_eq!(
        SpatialActorVisualKind::HostileEncounter.asset_candidates(),
        &[
            "spatial/actors/hostile.png",
            "spatial/player_oathbound.png",
            "icons/ui/character.png",
        ][..]
    );
    assert_eq!(
        SpatialActorVisualKind::Corpse.asset_candidates(),
        &["spatial/actors/corpse.png", "icons/ui/remains.png"][..]
    );
    assert_eq!(
        SpatialActorVisualKind::DefeatedEncounter.asset_candidates(),
        SpatialActorVisualKind::Corpse.asset_candidates()
    );
}

#[test]
fn spatial_actor_visual_roles_preserve_distinct_world_readability() {
    assert_ne!(
        SpatialActorVisualKind::Npc.tint(),
        SpatialActorVisualKind::HostileEncounter.tint()
    );
    assert_eq!(
        SpatialActorVisualKind::Npc.sprite_size(),
        SpatialActorVisualKind::HostileEncounter.sprite_size()
    );
    assert_eq!(
        SpatialActorVisualKind::Corpse.sprite_size(),
        SpatialActorVisualKind::DefeatedEncounter.sprite_size()
    );
    assert_eq!(SpatialActorVisualKind::Npc.ground_contact_offset(), 11.0);
    assert_eq!(SpatialActorVisualKind::Corpse.ground_contact_offset(), 5.0);
}

#[test]
fn cave_exit_visual_roles_select_only_the_three_authored_atlas_cells() {
    assert_eq!(
        cave_exit_atlas_index(MapExitVisualKind::CaveEntrance),
        Some(2)
    );
    assert_eq!(
        cave_exit_atlas_index(MapExitVisualKind::VerticalShaft),
        Some(3)
    );
    assert_eq!(
        cave_exit_atlas_index(MapExitVisualKind::CavePassage),
        Some(5)
    );
    assert_eq!(cave_exit_atlas_index(MapExitVisualKind::Trail), None);
    assert!(cave_entrance_atlas_has_expected_size(UVec2::new(96, 96)));
    assert!(!cave_entrance_atlas_has_expected_size(UVec2::new(96, 95)));
}

#[test]
fn selected_folder_spatial_pngs_decode_with_expected_dimensions() {
    for (reference, width, height) in [
        ("spatial/terrain_floor.png", 48, 24),
        ("spatial/terrain_ash.png", 48, 24),
        ("spatial/terrain_rubble.png", 48, 24),
        ("spatial/terrain_wall_top.png", 48, 24),
        ("spatial/geology_tiles.png", 144, 48),
        ("spatial/cave_entrances.png", 96, 96),
        ("spatial/player_oathbound.png", 16, 24),
        ("spatial/actors/npc.png", 32, 48),
        ("spatial/actors/hostile.png", 32, 48),
        ("spatial/actors/corpse.png", 48, 32),
        ("spatial/passage.png", 24, 32),
        ("spatial/wall_face_left.png", 24, 36),
        ("spatial/wall_face_right.png", 24, 36),
        ("spatial/prop_pillar.png", 32, 40),
        ("spatial/prop_table.png", 72, 48),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/assets")
            .join(reference);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("asset {} should exist: {error}", path.display()));
        let image = Image::from_buffer(
            &bytes,
            bevy::image::ImageType::Extension("png"),
            bevy::image::CompressedImageFormats::NONE,
            true,
            bevy::image::ImageSampler::nearest(),
            bevy::asset::RenderAssetUsages::default(),
        )
        .unwrap_or_else(|error| panic!("asset {} should decode: {error}", path.display()));
        assert_eq!(
            image.texture_descriptor.size.width, width,
            "{reference} width"
        );
        assert_eq!(
            image.texture_descriptor.size.height, height,
            "{reference} height"
        );

        if reference.starts_with("spatial/actors/") || reference == "spatial/cave_entrances.png" {
            let rgba = image
                .data
                .as_deref()
                .unwrap_or_else(|| panic!("{reference} should retain decoded pixel data"));
            assert_eq!(
                rgba.len(),
                width as usize * height as usize * 4,
                "{reference} should decode to 8-bit RGBA pixels"
            );
            let pixels = rgba.as_chunks::<4>().0;
            assert!(
                pixels.iter().any(|pixel| pixel[3] == 0),
                "{reference} should contain transparent background pixels"
            );
            assert!(
                pixels.iter().any(|pixel| pixel[3] == 255),
                "{reference} should contain opaque sprite pixels"
            );
            if reference == "spatial/cave_entrances.png" {
                for cell in 0..6 {
                    let cell_x = (cell % 3) * 32;
                    let cell_y = (cell / 3) * 48;
                    let mut has_transparent_pixel = false;
                    let mut has_opaque_pixel = false;
                    for y in cell_y..cell_y + 48 {
                        for x in cell_x..cell_x + 32 {
                            let alpha = rgba[((y * width + x) * 4 + 3) as usize];
                            has_transparent_pixel |= alpha == 0;
                            has_opaque_pixel |= alpha == 255;
                        }
                    }
                    assert!(
                        has_transparent_pixel,
                        "cave atlas cell {cell} should have transparency"
                    );
                    assert!(
                        has_opaque_pixel,
                        "cave atlas cell {cell} should contain visible artwork"
                    );
                }
            }
        }
    }
}

#[test]
fn prop_depth_occludes_actors_behind_but_not_ahead_or_at_equal_depth() {
    let prop_position = Vec2::new(8.5, 8.5);
    let prop_z = prop_depth(prop_position);
    let behind = prop_position - Vec2::splat(0.2);
    let ahead = prop_position + Vec2::splat(0.2);

    assert!(depth_for_position(behind) + PLAYER_DEPTH_OFFSET < prop_z);
    assert!(depth_for_position(ahead) + PLAYER_DEPTH_OFFSET > prop_z);
    assert!(depth_for_position(prop_position) + PLAYER_DEPTH_OFFSET > prop_z);
}

#[test]
fn prop_footprints_block_interaction_line_of_sight() {
    let mut map = generate_local_map(4, "location.prop_los_test", LocalMapConfig::default());
    map.props.clear();
    for x in 5..=9 {
        assert!(map.set_terrain(GridPosition { x, y: 7 }, Terrain::Floor));
    }
    map.props.push(crate::spatial::SpatialProp {
        id: "test.pillar".to_string(),
        kind: SpatialPropKind::Pillar,
        position: GridPosition { x: 7, y: 7 },
    });

    let start = Vec2::new(5.5, 7.5);
    let target = Vec2::new(9.5, 7.5);
    assert!(!has_line_of_sight(&map, start, target));

    map.props.clear();
    assert!(has_line_of_sight(&map, start, target));
}

#[test]
fn angled_projection_offsets_neighboring_tiles_consistently() {
    let map = generate_local_map(4, "location.test", LocalMapConfig::default());
    let origin = map_to_world(Vec2::new(5.5, 5.5), Some(&map));
    let x_neighbor = map_to_world(Vec2::new(6.5, 5.5), Some(&map));
    let y_neighbor = map_to_world(Vec2::new(5.5, 6.5), Some(&map));
    assert!((x_neighbor.x - origin.x - TILE_HALF_WIDTH).abs() < 0.001);
    assert!((x_neighbor.y - origin.y + TILE_HALF_HEIGHT).abs() < 0.001);
    assert!((y_neighbor.x - origin.x + TILE_HALF_WIDTH).abs() < 0.001);
    assert!((y_neighbor.y - origin.y + TILE_HALF_HEIGHT).abs() < 0.001);
}

#[test]
fn projected_input_axes_match_screen_directions() {
    for screen_direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
        let world = screen_direction_to_world(screen_direction);
        let projected = Vec2::new(
            (world.x - world.y) * TILE_HALF_WIDTH,
            -(world.x + world.y) * TILE_HALF_HEIGHT,
        );
        assert!((projected - screen_direction).length() < 0.001);
    }
}

#[test]
fn camera_dead_zone_does_not_follow_small_player_movements() {
    let camera = Vec2::new(20.0, -10.0);
    let viewport = Vec2::new(800.0, 450.0);
    let player = camera + Vec2::new(40.0, -20.0);
    assert_eq!(
        camera_target_with_dead_zone(player, camera, viewport),
        camera
    );
}

#[test]
fn camera_dead_zone_moves_only_by_the_excess_offset() {
    let camera = Vec2::ZERO;
    let viewport = Vec2::new(800.0, 450.0);
    let player = Vec2::new(200.0, -100.0);
    let target = camera_target_with_dead_zone(player, camera, viewport);
    assert!((target.x - 140.0).abs() < 0.001);
    assert!((target.y + 66.25).abs() < 0.001);
}

#[test]
fn camera_follow_is_consistent_across_frame_rates() {
    let map = generate_local_map(4, "location.camera_follow_test", LocalMapConfig::default());
    let player = Vec2::new(200.0, 100.0);
    let viewport = Vec2::new(320.0, 180.0);

    let mut camera_30 = Vec2::ZERO;
    for _ in 0..30 {
        camera_30 =
            camera_follow_position(player, Vec2::ZERO, camera_30, viewport, &map, 1.0 / 30.0);
    }

    let mut camera_60 = Vec2::ZERO;
    for _ in 0..60 {
        camera_60 =
            camera_follow_position(player, Vec2::ZERO, camera_60, viewport, &map, 1.0 / 60.0);
    }

    assert!(
        camera_30.distance(camera_60) < 0.001,
        "30 FPS and 60 FPS camera paths should converge identically: {camera_30:?} vs {camera_60:?}"
    );
}

#[test]
fn camera_follow_clamps_the_smoothed_position_to_map_bounds() {
    let map = generate_local_map(4, "location.camera_bounds_test", LocalMapConfig::default());
    let viewport = Vec2::new(320.0, 180.0);
    let camera = Vec2::new(10_000.0, -10_000.0);
    let followed = camera_follow_position(Vec2::ZERO, Vec2::ZERO, camera, viewport, &map, 0.0);

    assert_eq!(followed, clamp_camera_target(camera, &map, viewport));
}

#[test]
fn room_camera_follow_transitions_between_authored_rooms_smoothly() {
    let map = crate::spatial::generate_local_map_with_layout(
        42,
        "location.ashen_gate",
        LocalMapConfig::default(),
        Some("ashen_gate_causeway"),
    );
    let viewport = Vec2::new(240.0, 140.0);
    let west_position = Vec2::new(2.5, 24.5);
    let east_position = Vec2::new(40.5, 24.5);
    let west_world = map_to_world(west_position, Some(&map));
    let east_world = map_to_world(east_position, Some(&map));

    let west_focus = camera_target_in_current_room(west_world, west_position, &map, viewport);
    let east_focus = camera_target_in_current_room(east_world, east_position, &map, viewport);
    assert!(
        west_focus.distance(east_focus) > 100.0,
        "the two authored rooms should have distinct camera framing regions"
    );

    let first_transition_frame =
        camera_follow_position(east_world, east_position, west_focus, viewport, &map, 0.05);
    assert_ne!(first_transition_frame, west_focus);
    assert!(
        first_transition_frame.distance(east_focus) < west_focus.distance(east_focus),
        "camera motion should move toward the destination room without snapping"
    );
}

#[test]
fn camera_bounds_center_maps_smaller_than_the_viewport() {
    let map = generate_local_map(
        4,
        "location.test",
        LocalMapConfig {
            width: 8,
            height: 8,
        },
    );
    let target = clamp_camera_target(Vec2::new(200.0, -100.0), &map, Vec2::new(2000.0, 1200.0));
    assert_eq!(target, Vec2::new(0.0, -6.0));
}

#[test]
fn camera_bounds_keep_the_viewport_inside_large_map_extents() {
    let map = generate_local_map(4, "location.test", LocalMapConfig::default());
    let viewport = Vec2::new(320.0, 180.0);
    let target = clamp_camera_target(Vec2::new(10000.0, -10000.0), &map, viewport);
    let half_width = (f32::from(map.width) + f32::from(map.height)) * TILE_HALF_WIDTH * 0.5;
    let half_height = (f32::from(map.width) + f32::from(map.height)) * TILE_HALF_HEIGHT * 0.5;
    assert!(target.x <= half_width - viewport.x * 0.5 + 0.001);
    assert!(target.x >= -half_width + viewport.x * 0.5 - 0.001);
    assert!(target.y <= half_height - viewport.y * 0.5 + 0.001);
    assert!(target.y >= -half_height - (WALL_HEIGHT - TILE_HALF_HEIGHT) + viewport.y * 0.5 - 0.001);
}

#[test]
fn contextual_interaction_requires_range_and_clear_approach() {
    let mut map = generate_local_map(4, "location.test", LocalMapConfig::default());
    map.points_of_interest[0].discovered = true;
    let poi = &map.points_of_interest[0];
    let near = Vec2::new(
        f32::from(poi.position.x) + 0.5,
        f32::from(poi.position.y) + 0.5,
    );
    assert!(poi_interaction_available_for(&map, near, poi));
    assert!(!poi_interaction_available_for(
        &map,
        near + Vec2::new(3.0, 0.0),
        poi,
    ));
}

#[test]
fn contextual_interaction_prefers_a_closer_point_of_interest() {
    let mut map = generate_local_map(4, "location.test", LocalMapConfig::default());
    configure_map_exits(&mut map, &[99]);
    let exit_position = map.exits[0].position;
    map.points_of_interest[0].position = GridPosition {
        x: map.width - 2,
        y: exit_position.y,
    };
    map.points_of_interest[0].discovered = true;
    let poi_position = map.points_of_interest[0].position;
    let player_position = Vec2::new(
        f32::from(poi_position.x) + 0.5,
        f32::from(poi_position.y) + 0.5,
    );
    let exit = &map.exits[0];

    assert!(poi_interaction_available_for(
        &map,
        player_position,
        &map.points_of_interest[0],
    ));
    assert!(exit_interaction_available(&map, player_position, exit));
    let game = crate::model::create_new_state(
        "Test World",
        crate::model::WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    assert_eq!(
        nearest_interaction_target(&map, &game, player_position)
            .map(|interaction| interaction.action),
        Some(InteractionActionKind::Examine)
    );
}

#[test]
fn eligible_interactions_preserve_multiple_nearby_targets_and_bindings() {
    let mut map = generate_local_map(4, "location.interaction_choices", LocalMapConfig::default());
    map.props.clear();
    map.points_of_interest[0].position = map.entry;
    map.points_of_interest[0].discovered = true;
    let poi_id = map.points_of_interest[0].id.clone();
    map.exits = vec![MapExit {
        id: "exit.test".into(),
        route_id: None,
        route_profile: None,
        frontier: None,
        cave_target: None,
        position: map.entry,
        target_location_id: 999,
    }];

    let mut game = crate::model::create_new_state(
        "Interaction Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let location_id = game.character.location_id;
    let source_location = game.world.location_by_id(location_id).unwrap().clone();
    let destination_id = game.world.allocate_id();
    game.world.locations.push(crate::model::Location {
        id: destination_id,
        name: "Passage Destination".into(),
        description: "A connected place.".into(),
        region_id: source_location.region_id,
        dangerous: false,
        corpse_ids: Vec::new(),
        exits: vec![location_id],
        spatial_layout: None,
        spatial_environment: None,
    });
    assert!(game.world.add_route(crate::model::WorldRoute::new(
        "route.test.passage",
        location_id,
        destination_id,
        crate::model::RouteDirection::Bidirectional,
    )));
    map.exits[0].route_id = Some("route.test.passage".into());
    map.exits[0].target_location_id = destination_id;

    game.npcs.push(crate::model::Npc::new(
        70,
        "Mira",
        "Scout",
        location_id,
        None,
    ));
    game.npcs.push(crate::model::Npc::new(
        71,
        "Bram",
        "Keeper",
        location_id,
        None,
    ));
    game.corpses.push(crate::model::Corpse {
        id: 80,
        former_name: "Unknown Wanderer".into(),
        former_title: "Pilgrim".into(),
        location_id,
        turn_of_death: 0,
        inventory: vec![crate::model::Item {
            id: 81,
            name: "Rusty Key".into(),
            description: "A key darkened by age.".into(),
        }],
        epitaph: String::new(),
        scavenged: false,
        ..Default::default()
    });
    for (entity_id, kind) in [
        (70, SpatialEntityKind::Npc),
        (71, SpatialEntityKind::Npc),
        (80, SpatialEntityKind::Corpse),
    ] {
        map.interactables
            .push(crate::spatial::SpatialEntityPlacement {
                entity_id,
                kind,
                position: map.entry,
            });
    }

    let position = Vec2::new(f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5);
    let items = available_interactions(&map, &game, position);
    assert_eq!(
        items
            .iter()
            .filter(|item| item.action == InteractionActionKind::Talk)
            .count(),
        2
    );
    assert!(items
        .iter()
        .any(|item| item.target == InteractionTarget::Npc(70)));
    assert!(items
        .iter()
        .any(|item| item.target == InteractionTarget::Npc(71)));
    assert!(items
        .iter()
        .any(|item| item.target == InteractionTarget::Corpse(80)));
    assert!(items
        .iter()
        .any(|item| item.target == InteractionTarget::PointOfInterest(poi_id.clone())));
    assert!(items.iter().any(|item| {
        item.target
            == InteractionTarget::Passage {
                id: "exit.test".into(),
                destination_id,
            }
    }));
    for (index, item) in items.iter().enumerate() {
        assert!(
            !items[..index]
                .iter()
                .any(|previous| previous.stable_key() == item.stable_key()),
            "each wheel entry must keep a unique action/target identity",
        );
    }
}

#[test]
fn passage_interaction_requires_approach_and_range() {
    let mut map = generate_local_map(4, "location.test", LocalMapConfig::default());
    configure_map_exits(&mut map, &[99]);
    let exit = &map.exits[0];
    let at_passage = Vec2::new(
        f32::from(exit.position.x) + 0.5,
        f32::from(exit.position.y) + 0.5,
    );
    assert!(exit_interaction_available(&map, at_passage, exit));

    let entry = Vec2::new(f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5);
    assert!(!exit_interaction_available(&map, entry, exit));
}

#[test]
fn passage_targets_are_independent_of_destination_danger() {
    // Danger belongs to the target world location; LocalMap stores only its
    // stable world ID, so both dangerous and safe destinations use the
    // same physical-exit representation.
    let mut map = generate_local_map(4, "location.test", LocalMapConfig::default());
    configure_map_exits(&mut map, &[99, 100]);
    assert_eq!(map.exits.len(), 2);
    assert_eq!(map.exits[0].target_location_id, 99);
    assert_eq!(map.exits[1].target_location_id, 100);
}

#[test]
fn virtual_joystick_dead_zone_suppresses_small_drift() {
    assert_eq!(virtual_joystick_direction(Vec2::new(5.0, 5.0)), Vec2::ZERO);
}

#[test]
fn virtual_joystick_scales_partial_deflection() {
    let direction = virtual_joystick_direction(Vec2::new(JOYSTICK_RADIUS_PX * 0.5, 0.0));
    assert!(direction.length() > 0.0);
    assert!(direction.length() < 1.0);
}

#[test]
fn virtual_joystick_direction_is_normalized_at_full_diagonal_deflection() {
    let direction = virtual_joystick_direction(Vec2::new(50.0, -50.0));
    assert!((direction.length() - 1.0).abs() < 0.001);
    assert!(direction.x > 0.0);
    assert!(direction.y > 0.0);
}

#[test]
fn virtual_joystick_vertical_touch_motion_matches_game_direction() {
    let upward = virtual_joystick_direction(Vec2::new(0.0, -JOYSTICK_RADIUS_PX));
    let downward = virtual_joystick_direction(Vec2::new(0.0, JOYSTICK_RADIUS_PX));
    assert!(upward.y > 0.99);
    assert!(downward.y < -0.99);
}

#[test]
fn movement_is_continuous_within_walkable_tiles() {
    let map = generate_local_map(4, "location.test", LocalMapConfig::default());
    let start = Vec2::new(f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5);
    // Supply a local-world-units-per-pixel scale, not a raw tile-sized vector.
    let world_units_per_pixel = Vec2::X / 45.0;
    let moved = advance_position(&map, start, world_units_per_pixel, 0.1, PLAYER_SPEED);
    assert!(moved.x > start.x);
    assert!((moved.x - start.x - 0.4).abs() < 0.001);
}

#[test]
fn movement_catches_up_through_short_frame_drops() {
    let mut map = generate_local_map(
        4,
        "location.movement_stutter_test",
        LocalMapConfig::default(),
    );
    map.props.clear();
    for x in map.entry.x..=map.entry.x + 2 {
        map.set_terrain(GridPosition { x, y: map.entry.y }, Terrain::Floor);
    }

    let start = Vec2::new(f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5);
    let world_units_per_pixel = Vec2::X / 45.0;
    let moved = advance_position(&map, start, world_units_per_pixel, 0.2, PLAYER_SPEED);

    assert!((moved.x - start.x - 0.8).abs() < 0.001);
    assert_eq!(moved.y, start.y);
}

#[test]
fn movement_substeps_do_not_allow_crossing_blocked_terrain_after_a_slow_frame() {
    let mut map = generate_local_map(
        4,
        "location.movement_collision_stutter_test",
        LocalMapConfig::default(),
    );
    map.props.clear();
    let start = Vec2::new(f32::from(map.entry.x) + 0.8, f32::from(map.entry.y) + 0.5);
    let wall = GridPosition {
        x: map.entry.x + 1,
        y: map.entry.y,
    };
    map.set_terrain(wall, Terrain::Wall);
    let world_units_per_pixel = Vec2::X / 45.0;
    let moved = advance_position(&map, start, world_units_per_pixel, 0.2, PLAYER_SPEED);

    assert!(moved.x <= start.x);
    assert_eq!(moved.y, start.y);
}

#[test]
fn movement_does_not_cross_blocked_terrain() {
    let mut map = generate_local_map(4, "location.test", LocalMapConfig::default());
    let start = Vec2::new(f32::from(map.entry.x) + 0.8, f32::from(map.entry.y) + 0.5);
    let wall = GridPosition {
        x: map.entry.x + 1,
        y: map.entry.y,
    };
    map.set_terrain(wall, Terrain::Wall);
    // One screen-space pixel must map to a small local displacement; a raw
    // Vec2::X would represent 18 whole tiles at this speed and timestep.
    let world_units_per_pixel = Vec2::X / 45.0;
    let moved = advance_position(&map, start, world_units_per_pixel, 0.1, PLAYER_SPEED);
    assert_eq!(moved, start);
}

#[test]
fn radial_wheel_directional_selection_uses_the_closest_entry() {
    assert_eq!(interaction_wheel_index_for_direction(0, Vec2::Y), None);
    assert_eq!(interaction_wheel_index_for_direction(4, Vec2::Y), Some(0));
    assert_eq!(interaction_wheel_index_for_direction(4, Vec2::X), Some(1));
    assert_eq!(
        interaction_wheel_index_for_direction(4, Vec2::NEG_Y),
        Some(2)
    );
    assert_eq!(
        interaction_wheel_index_for_direction(4, Vec2::NEG_X),
        Some(3)
    );
    assert_eq!(interaction_wheel_index_for_direction(1, Vec2::X), Some(0));
}

#[test]
fn radial_wheel_scale_eases_between_open_and_closed_states() {
    let opening = SpatialInteractionWheel {
        entries: Vec::new(),
        selected: 0,
        phase: InteractionWheelPhase::Opening,
        elapsed: 0.0,
        selection_elapsed: INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS,
        pending: None,
    };
    assert!((interaction_wheel_scale(&opening) - 0.78).abs() < 0.001);

    let open = SpatialInteractionWheel {
        phase: InteractionWheelPhase::Open,
        ..opening
    };
    assert_eq!(interaction_wheel_scale(&open), 1.0);
}

#[test]
fn same_target_actions_have_distinct_wheel_identities() {
    let talk = AvailableInteraction {
        action: InteractionActionKind::Talk,
        target: InteractionTarget::Npc(70),
        label: "Talk — Mira".into(),
    };
    let examine = AvailableInteraction {
        action: InteractionActionKind::Examine,
        target: InteractionTarget::Npc(70),
        label: "Examine — Mira".into(),
    };
    assert_ne!(talk.stable_key(), examine.stable_key());
}

#[test]
fn radial_wheel_selection_feedback_pulses_smoothly() {
    assert_eq!(interaction_wheel_entry_scale(false, 0.0), 1.0);
    assert_eq!(interaction_wheel_entry_scale(true, 0.0), 1.0);

    let midpoint =
        interaction_wheel_entry_scale(true, INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS * 0.5);
    assert!(midpoint > 1.0);
    assert!(midpoint <= 1.091);

    let settled =
        interaction_wheel_entry_scale(true, INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS);
    assert!((settled - 1.0).abs() < 0.001);
}

#[test]
fn radial_wheel_size_and_anchor_adapt_to_landscape_viewports() {
    assert_eq!(interaction_wheel_size(Vec2::new(1280.0, 720.0)), 300.0);
    assert_eq!(interaction_wheel_size(Vec2::new(800.0, 360.0)), 300.0);
    assert_eq!(interaction_wheel_size(Vec2::new(320.0, 260.0)), 244.0);

    let viewport = Vec2::new(320.0, 260.0);
    let size = interaction_wheel_size(viewport);
    let top_left = interaction_wheel_root_position(Vec2::ZERO, viewport, size);
    let bottom_right = interaction_wheel_root_position(viewport, viewport, size);

    assert_eq!(top_left, Vec2::splat(8.0));
    assert!(bottom_right.x + size <= viewport.x - 8.0);
    assert!(bottom_right.y + size <= viewport.y - 8.0);
}

#[test]
fn crowded_radial_wheels_use_two_rings_without_clipping_entries() {
    for count in 9..=14 {
        for size in [INTERACTION_WHEEL_SIZE_PX, 244.0] {
            for index in 0..count {
                let layout = interaction_wheel_entry_layout(index, count, size);
                assert!(
                    layout.position.x >= 0.0,
                    "entry {index} of {count} clips left at {size}"
                );
                assert!(
                    layout.position.y >= 0.0,
                    "entry {index} of {count} clips top at {size}"
                );
                assert!(
                    layout.position.x + layout.width <= size,
                    "entry {index} of {count} clips right at {size}"
                );
                assert!(
                    layout.position.y + INTERACTION_WHEEL_BUTTON_HEIGHT_PX <= size,
                    "entry {index} of {count} clips bottom at {size}"
                );

                let expected_radius = if index < INTERACTION_WHEEL_OUTER_RING_ENTRIES {
                    INTERACTION_WHEEL_OUTER_RING_RADIUS_PX * size / INTERACTION_WHEEL_SIZE_PX
                } else {
                    INTERACTION_WHEEL_INNER_RING_RADIUS_PX * size / INTERACTION_WHEEL_SIZE_PX
                };
                assert!((layout.center_offset.length() - expected_radius).abs() < 0.01);
            }
        }
    }
}
#[test]
fn crowded_wheel_directional_selection_matches_visible_cardinal_entries() {
    assert_eq!(interaction_wheel_index_for_direction(9, Vec2::Y), Some(0));
    assert_eq!(interaction_wheel_index_for_direction(9, Vec2::X), Some(2));
    assert_eq!(
        interaction_wheel_index_for_direction(9, Vec2::NEG_Y),
        Some(4)
    );
    assert_eq!(
        interaction_wheel_index_for_direction(9, Vec2::NEG_X),
        Some(6)
    );
}

#[test]
fn points_of_interest_reveal_when_their_tiles_enter_the_explored_area() {
    let mut map = generate_local_map(17, "location.poi_reveal", LocalMapConfig::default());
    let entry = map.entry;
    let near = GridPosition {
        x: entry.x.saturating_add(2),
        y: entry.y,
    };
    let far = GridPosition {
        x: map.width.saturating_sub(2),
        y: map.height.saturating_sub(2),
    };
    map.points_of_interest = vec![
        crate::spatial::PointOfInterest {
            id: "poi.near".into(),
            position: near,
            title: "Near clue".into(),
            description: "Close enough to notice.".into(),
            discovered: false,
            interacted: false,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        },
        crate::spatial::PointOfInterest {
            id: "poi.far".into(),
            position: far,
            title: "Far clue".into(),
            description: "Still beyond the explored area.".into(),
            discovered: false,
            interacted: false,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        },
    ];
    let location_id = map.location_id.clone();
    let position = Vec2::new(f32::from(entry.x) + 0.5, f32::from(entry.y) + 0.5);
    let mut state = SpatialExplorationState {
        maps: HashMap::from([(location_id.clone(), map)]),
        session: Some(ExplorationSession {
            location_id,
            area_id: crate::spatial::SpatialArea::default_id_for_location_key(&location_id),
            position: entry,
        }),
        position,
        ..default()
    };

    assert_eq!(map_mark_discovered(&mut state, position), vec!["Near clue"]);
    let map = state.maps.values().next().expect("map should be present");
    assert!(map.point_of_interest("poi.near").unwrap().discovered);
    assert!(!map.point_of_interest("poi.far").unwrap().discovered);
    assert!(map_mark_discovered(&mut state, position).is_empty());
}

#[test]
fn examining_shared_clues_records_character_knowledge_and_advances_quests() {
    let mut game = crate::model::create_new_state(
        "Evidence Examination",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let location_id = game.character.location_id;
    let location_key = format!("location.{location_id}");
    let mut map = generate_local_map(71, &location_key, LocalMapConfig::default());
    map.props.clear();
    let first_position = map.entry;
    let second_position = GridPosition {
        x: first_position.x + 1,
        y: first_position.y,
    };
    map.set_terrain(first_position, Terrain::Floor);
    map.set_terrain(second_position, Terrain::Floor);
    map.points_of_interest = vec![
        crate::spatial::PointOfInterest {
            id: "evidence.first".into(),
            position: first_position,
            title: "First Mark".into(),
            description: "A deliberate mark in the stone.".into(),
            discovered: true,
            interacted: true,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        },
        crate::spatial::PointOfInterest {
            id: "evidence.second".into(),
            position: second_position,
            title: "Second Mark".into(),
            description: "A second mark follows the first.".into(),
            discovered: true,
            interacted: true,
            prerequisites: vec!["evidence.first".into()],
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        },
    ];
    game.quests.push(crate::model::Quest {
        id: 900,
        title: "Read the marks".into(),
        offered: true,
        objectives: vec![crate::model::QuestObjective::discover_evidence(
            "evidence.first",
            "First Mark",
        )],
        ..Default::default()
    });

    let mut lifecycle = LifecycleState::default();
    lifecycle.phase = LifecyclePhase::Complete;
    lifecycle.session = Some(crate::bevy_lifecycle::GameSession {
        state: game,
        save_path: std::path::PathBuf::new(),
    });
    let position = Vec2::new(
        f32::from(first_position.x) + 0.5,
        f32::from(first_position.y) + 0.5,
    );
    let mut spatial = SpatialExplorationState {
        maps: HashMap::from([(location_key.clone(), map)]),
        session: Some(ExplorationSession {
            location_id: location_key,
            area_id: crate::spatial::SpatialArea::default_id_for_location_key(&location_key),
            position: first_position,
        }),
        position,
        ..default()
    };

    // The world remembers that these sites were examined in another life,
    // but the current character must still earn the knowledge.
    interact_with_poi(&mut spatial, &mut lifecycle, "evidence.second");
    {
        let state = &lifecycle.session.as_ref().unwrap().state;
        assert!(!state.character.knows_evidence("evidence.second"));
        assert!(!state.character.knows_evidence("evidence.first"));
    }

    interact_with_poi(&mut spatial, &mut lifecycle, "evidence.first");
    {
        let state = &lifecycle.session.as_ref().unwrap().state;
        assert!(state.character.knows_evidence("evidence.first"));
        assert!(state.quests[0].objectives[0].completed);
    }
    assert!(
        spatial.maps[&format!(
            "location.{}",
            lifecycle
                .session
                .as_ref()
                .unwrap()
                .state
                .character
                .location_id
        )]
            .point_of_interest("evidence.first")
            .unwrap()
            .interacted
    );

    interact_with_poi(&mut spatial, &mut lifecycle, "evidence.second");
    let state = &lifecycle.session.as_ref().unwrap().state;
    assert!(state.character.knows_evidence("evidence.second"));
    assert!(state
        .world
        .history
        .iter()
        .any(|entry| entry.text.contains("examined Second Mark")));
}

fn connected_spatial_fixture() -> (
    LifecycleState,
    SpatialExplorationState,
    NavigationState,
    EntityId,
    String,
) {
    let mut game = crate::model::create_new_state(
        "Passage Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    // Spatial travel tests cover passage and map behavior, not random arrival events.
    game.campaign_content
        .as_mut()
        .expect("campaign content should be loaded")
        .events
        .retain(|event| event.trigger != "travel_arrival");

    let source_location_id = game.character.location_id;
    let source_location = game
        .world
        .location_by_id(source_location_id)
        .expect("starting location should exist")
        .clone();
    let destination_id = game.world.allocate_id();
    game.world.locations.push(crate::model::Location {
        id: destination_id,
        name: "Connected Clearing".into(),
        description: "A quiet place beyond the passage.".into(),
        region_id: source_location.region_id,
        dangerous: false,
        corpse_ids: Vec::new(),
        exits: vec![source_location_id],
        spatial_layout: None,
        spatial_environment: None,
    });
    assert!(game.world.add_route(crate::model::WorldRoute::new(
        "route.test.connected",
        source_location_id,
        destination_id,
        crate::model::RouteDirection::Bidirectional,
    )));
    if let Some(region) = game
        .world
        .regions
        .iter_mut()
        .find(|region| region.id == source_location.region_id)
    {
        region.location_ids.push(destination_id);
    }

    let destination_key = format!("location.{destination_id}");
    let mut destination_map = generate_local_map(91, destination_key, LocalMapConfig::default());
    destination_map.set_terrain(destination_map.entry, Terrain::Rubble);
    destination_map
        .points_of_interest
        .push(crate::spatial::PointOfInterest {
            id: "poi.destination.persisted".into(),
            position: destination_map.entry,
            title: "Old Waystone".into(),
            description: "A waystone left by an earlier traveller.".into(),
            discovered: true,
            interacted: false,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        });
    game.world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(destination_map));

    let mut lifecycle = LifecycleState::default();
    lifecycle.phase = LifecyclePhase::Complete;
    lifecycle.session = Some(crate::bevy_lifecycle::GameSession {
        state: game,
        save_path: std::path::PathBuf::new(),
    });
    let mut spatial = SpatialExplorationState::default();
    let mut navigation = NavigationState::default();
    enter(
        &mut spatial,
        &lifecycle
            .session
            .as_ref()
            .expect("game session should exist")
            .state,
        &mut navigation,
    );
    (
        lifecycle,
        spatial,
        navigation,
        destination_id,
        format!("location.{source_location_id}"),
    )
}

fn extend_known_spatial_route(
    lifecycle: &mut LifecycleState,
    middle_id: EntityId,
    dangerous_middle: bool,
) -> EntityId {
    let game = &mut lifecycle.session.as_mut().unwrap().state;
    let middle = game
        .world
        .location_by_id_mut(middle_id)
        .expect("known intermediate location should exist");
    middle.dangerous = dangerous_middle;
    let region_id = middle.region_id;
    let destination_id = game.world.allocate_id();
    game.world.locations.push(crate::model::Location {
        id: destination_id,
        name: "Remote Hollow".into(),
        description: "A familiar place farther along the old road.".into(),
        region_id,
        dangerous: false,
        corpse_ids: Vec::new(),
        exits: vec![middle_id],
        spatial_layout: None,
        spatial_environment: None,
    });
    assert!(game.world.add_route(crate::model::WorldRoute::new(
        format!("route.test.middle.{destination_id}"),
        middle_id,
        destination_id,
        crate::model::RouteDirection::Bidirectional,
    )));
    game.world
        .mark_route_discovered(format!("route.test.middle.{destination_id}"));
    if let Some(region) = game
        .world
        .regions
        .iter_mut()
        .find(|region| region.id == region_id)
    {
        region.location_ids.push(destination_id);
    }
    let map = generate_local_map(
        92,
        format!("location.{destination_id}"),
        LocalMapConfig::default(),
    );
    game.world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(map));
    destination_id
}

#[test]
fn map_fast_travel_follows_multiple_known_route_steps_and_restores_the_final_map() {
    let (mut lifecycle, mut spatial, mut navigation, middle_id, _) = connected_spatial_fixture();
    lifecycle
        .session
        .as_mut()
        .unwrap()
        .state
        .world
        .mark_route_discovered("route.test.connected");
    let target_id = extend_known_spatial_route(&mut lifecycle, middle_id, false);
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;
    let before_time = lifecycle.session.as_ref().unwrap().state.world.time_points;

    fast_travel_to_known_location(&mut spatial, &mut lifecycle, &mut navigation, target_id)
        .expect("known destinations should be reachable through the visited route graph");

    let game = &lifecycle.session.as_ref().unwrap().state;
    let target_key = format!("location.{target_id}");
    assert_eq!(game.character.location_id, target_id);
    assert_eq!(game.character.turn, before_turn + 2);
    assert_eq!(game.world.time_points, before_time + 4);
    assert_eq!(spatial.session.as_ref().unwrap().location_id, target_key);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert!(spatial
        .location_notice
        .as_deref()
        .is_some_and(|message| message.contains("Remote Hollow")));
    assert!(game
        .world
        .spatial_areas
        .iter()
        .any(|map| map.location_id == target_key));
}

#[test]
fn map_fast_travel_stops_at_an_intermediate_dangerous_location() {
    let (mut lifecycle, mut spatial, mut navigation, middle_id, _) = connected_spatial_fixture();
    lifecycle
        .session
        .as_mut()
        .unwrap()
        .state
        .world
        .mark_route_discovered("route.test.connected");
    let target_id = extend_known_spatial_route(&mut lifecycle, middle_id, true);
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;
    let before_time = lifecycle.session.as_ref().unwrap().state.world.time_points;

    fast_travel_to_known_location(&mut spatial, &mut lifecycle, &mut navigation, target_id)
        .expect("the route should stop safely at the dangerous intermediate location");

    let game = &lifecycle.session.as_ref().unwrap().state;
    assert_eq!(game.character.location_id, middle_id);
    assert_eq!(game.character.turn, before_turn + 1);
    assert_eq!(game.world.time_points, before_time + 2);
    assert!(game.threat.active);
    assert!(spatial
        .message
        .as_deref()
        .is_some_and(|message| message.contains("interrupted")));
    assert_eq!(
        spatial.session.as_ref().unwrap().location_id,
        format!("location.{middle_id}")
    );
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
}

#[test]
fn spatial_entry_announces_location_without_persisting_it_in_the_header() {
    let game = crate::model::create_new_state(
        "Location Notice Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let location_name = game
        .world
        .location_by_id(game.character.location_id)
        .expect("starting location should exist")
        .name
        .clone();
    let mut spatial = SpatialExplorationState::default();
    let mut navigation = NavigationState::default();

    enter(&mut spatial, &game, &mut navigation);

    let expected_notice = format!("You arrive at {location_name}.");
    assert_eq!(
        spatial.location_notice.as_deref(),
        Some(expected_notice.as_str())
    );
    assert_eq!(
        spatial.message.as_deref(),
        Some("Explore the area. Move close to people or objects to interact.")
    );
    assert_eq!(navigation.return_screen, Some(ScreenId::SpatialExploration));
    assert_eq!(spatial_header_label(false, 0), None);
}

#[test]
fn spatial_location_notice_expires_without_erasing_regular_feedback() {
    let mut spatial = SpatialExplorationState::default();
    announce_location(&mut spatial, "Connected Clearing");
    spatial.message = Some("A distant bell rings.".to_string());

    advance_location_notice(&mut spatial, LOCATION_NOTICE_DURATION_SECONDS - 0.5);
    assert!(spatial.location_notice.is_some());

    advance_location_notice(&mut spatial, 0.5);
    assert_eq!(spatial.location_notice, None);
    assert_eq!(spatial.location_notice_remaining_seconds, 0.0);
    assert_eq!(spatial.message.as_deref(), Some("A distant bell rings."));
}

#[test]
fn sandbox_header_keeps_its_world_lab_identity() {
    assert_eq!(
        spatial_header_label(true, 91).as_deref(),
        Some("WORLD LAB - PLAY TEST / SEED 91")
    );
}

#[test]
fn physical_passage_travel_keeps_spatial_mode_and_restores_destination_map() {
    let (mut lifecycle, mut spatial, mut navigation, destination_id, source_key) =
        connected_spatial_fixture();
    let exit = spatial
        .maps
        .get(&source_key)
        .expect("source map should be loaded")
        .exits
        .iter()
        .find(|exit| exit.target_location_id == destination_id)
        .expect("source map should contain the connected passage")
        .clone();
    let source_location_id = lifecycle
        .session
        .as_ref()
        .unwrap()
        .state
        .character
        .location_id;
    let source_entry = spatial.maps[&source_key].entry;
    spatial
        .maps
        .get_mut(&source_key)
        .unwrap()
        .set_terrain(source_entry, Terrain::Rubble);
    spatial.position = Vec2::new(
        f32::from(exit.position.x) + 0.5,
        f32::from(exit.position.y) + 0.5,
    );
    spatial.session.as_mut().unwrap().position = exit.position;
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;

    use_map_exit(
        &mut spatial,
        &mut lifecycle,
        &mut navigation,
        &exit.id,
        destination_id,
    );

    let game = &lifecycle.session.as_ref().unwrap().state;
    let destination_key = format!("location.{destination_id}");
    assert_eq!(game.character.location_id, destination_id);
    assert_eq!(game.character.turn, before_turn + 1);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert_eq!(
        spatial.session.as_ref().unwrap().location_id,
        destination_key
    );
    let destination_map = &spatial.maps[&destination_key];
    let route_id = exit
        .route_id
        .as_deref()
        .expect("physical passage should identify its route");
    let expected_arrival = destination_map
        .route_arrival_position(route_id, source_location_id, None, None)
        .unwrap_or(destination_map.entry);
    assert_eq!(
        spatial.position,
        Vec2::new(
            f32::from(expected_arrival.x) + 0.5,
            f32::from(expected_arrival.y) + 0.5,
        )
    );
    assert!(spatial.maps[&destination_key]
        .point_of_interest("poi.destination.persisted")
        .is_some_and(|poi| poi.discovered));
    assert!(game.world.spatial_areas.iter().any(|map| {
        map.location_id == source_key && map.terrain_at(source_entry) == Some(Terrain::Rubble)
    }));
    assert!(game.world.spatial_areas.iter().any(|map| {
        map.location_id == destination_key
            && map
                .point_of_interest("poi.destination.persisted")
                .is_some_and(|poi| poi.discovered)
    }));
    let character_session = game.character.exploration_session.as_ref().unwrap();
    assert_eq!(character_session.location_id, destination_key);
    assert_eq!(
        game.character.exploration_position,
        Some(ExplorationPosition {
            x: spatial.position.x,
            y: spatial.position.y,
        })
    );
    assert!(spatial
        .location_notice
        .as_deref()
        .is_some_and(|message| message.contains("Connected Clearing")));
    assert!(!spatial
        .message
        .as_deref()
        .is_some_and(|message| message.contains("Connected Clearing")));
}

#[test]
fn physical_passage_rejects_a_stale_world_connection_without_traveling() {
    let (mut lifecycle, mut spatial, mut navigation, destination_id, source_key) =
        connected_spatial_fixture();
    let exit = spatial
        .maps
        .get(&source_key)
        .unwrap()
        .exits
        .iter()
        .find(|exit| exit.target_location_id == destination_id)
        .unwrap()
        .clone();
    spatial.position = Vec2::new(
        f32::from(exit.position.x) + 0.5,
        f32::from(exit.position.y) + 0.5,
    );
    spatial.session.as_mut().unwrap().position = exit.position;
    let source_location_id = lifecycle
        .session
        .as_ref()
        .unwrap()
        .state
        .character
        .location_id;
    lifecycle
        .session
        .as_mut()
        .unwrap()
        .state
        .world
        .remove_route(
            exit.route_id
                .as_deref()
                .expect("passage should identify its route"),
        );
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;

    use_map_exit(
        &mut spatial,
        &mut lifecycle,
        &mut navigation,
        &exit.id,
        destination_id,
    );

    let game = &lifecycle.session.as_ref().unwrap().state;
    assert_eq!(game.character.location_id, source_location_id);
    assert_eq!(game.character.turn, before_turn);
    assert_eq!(spatial.session.as_ref().unwrap().location_id, source_key);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert!(spatial
        .message
        .as_deref()
        .is_some_and(|message| message.contains("no longer leads")));
}

#[test]
fn physical_passage_allows_a_one_way_route_in_its_permitted_direction() {
    let (mut lifecycle, mut spatial, mut navigation, destination_id, source_key) =
        connected_spatial_fixture();
    let exit = spatial
        .maps
        .get(&source_key)
        .unwrap()
        .exits
        .iter()
        .find(|exit| exit.target_location_id == destination_id)
        .unwrap()
        .clone();
    let source_location_id = lifecycle
        .session
        .as_ref()
        .unwrap()
        .state
        .character
        .location_id;
    {
        let world = &mut lifecycle.session.as_mut().unwrap().state.world;
        world.remove_route(
            exit.route_id
                .as_deref()
                .expect("passage should identify its route"),
        );
        assert!(world.add_route(crate::model::WorldRoute::new(
            "route.test.connected",
            source_location_id,
            destination_id,
            crate::model::RouteDirection::AtoB,
        )));
    }
    spatial.position = Vec2::new(
        f32::from(exit.position.x) + 0.5,
        f32::from(exit.position.y) + 0.5,
    );
    spatial.session.as_mut().unwrap().position = exit.position;
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;

    use_map_exit(
        &mut spatial,
        &mut lifecycle,
        &mut navigation,
        &exit.id,
        destination_id,
    );

    let game = &lifecycle.session.as_ref().unwrap().state;
    assert_eq!(game.character.location_id, destination_id);
    assert_eq!(game.character.turn, before_turn + 1);
    assert_ne!(spatial.session.as_ref().unwrap().location_id, source_key);
}

#[test]
fn physical_passage_generates_a_destination_map_on_first_arrival() {
    let (mut lifecycle, mut spatial, mut navigation, destination_id, source_key) =
        connected_spatial_fixture();
    let destination_key = format!("location.{destination_id}");
    lifecycle
        .session
        .as_mut()
        .unwrap()
        .state
        .world
        .spatial_areas
        .retain(|map| map.location_id != destination_key);
    let exit = spatial
        .maps
        .get(&source_key)
        .unwrap()
        .exits
        .iter()
        .find(|exit| exit.target_location_id == destination_id)
        .unwrap()
        .clone();
    spatial.position = Vec2::new(
        f32::from(exit.position.x) + 0.5,
        f32::from(exit.position.y) + 0.5,
    );
    spatial.session.as_mut().unwrap().position = exit.position;
    let source_location_id = lifecycle
        .session
        .as_ref()
        .unwrap()
        .state
        .character
        .location_id;

    use_map_exit(
        &mut spatial,
        &mut lifecycle,
        &mut navigation,
        &exit.id,
        destination_id,
    );

    let game = &lifecycle.session.as_ref().unwrap().state;
    let destination_map = spatial
        .maps
        .get(&destination_key)
        .expect("first arrival should create the destination map");
    assert!(destination_map
        .exits
        .iter()
        .any(|map_exit| { map_exit.target_location_id == source_location_id }));
    assert!(game
        .world
        .spatial_areas
        .iter()
        .any(|map| map.location_id == destination_key));
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
}

#[test]
fn known_location_fast_travel_saves_the_source_map_and_restores_the_destination_map() {
    let (mut lifecycle, mut spatial, mut navigation, destination_id, source_key) =
        connected_spatial_fixture();
    lifecycle
        .session
        .as_mut()
        .unwrap()
        .state
        .world
        .mark_route_discovered("route.test.connected");
    let source_entry = spatial.maps[&source_key].entry;
    spatial
        .maps
        .get_mut(&source_key)
        .unwrap()
        .set_terrain(source_entry, Terrain::Rubble);
    spatial.position = Vec2::new(
        f32::from(source_entry.x) + 0.5,
        f32::from(source_entry.y) + 0.5,
    );
    spatial.session.as_mut().unwrap().position = source_entry;
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;

    fast_travel_to_known_location(
        &mut spatial,
        &mut lifecycle,
        &mut navigation,
        destination_id,
    )
    .expect("connected destinations should use the normal world travel action");

    let game = &lifecycle.session.as_ref().unwrap().state;
    let destination_key = format!("location.{destination_id}");
    assert_eq!(game.character.location_id, destination_id);
    assert!(game.character.turn > before_turn);
    assert!(game.world.spatial_areas.iter().any(|map| {
        map.location_id == source_key && map.terrain_at(source_entry) == Some(Terrain::Rubble)
    }));
    assert_eq!(
        spatial.session.as_ref().unwrap().location_id,
        destination_key
    );
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert!(spatial
        .location_notice
        .as_deref()
        .is_some_and(|message| message.contains("Connected Clearing")));
    assert!(!spatial
        .message
        .as_deref()
        .is_some_and(|message| message.contains("Connected Clearing")));
}

#[test]
fn known_location_fast_travel_rejects_a_stale_connection_without_leaving_spatial_play() {
    let (mut lifecycle, mut spatial, mut navigation, destination_id, source_key) =
        connected_spatial_fixture();
    let source_location_id = lifecycle
        .session
        .as_ref()
        .unwrap()
        .state
        .character
        .location_id;
    lifecycle
        .session
        .as_mut()
        .unwrap()
        .state
        .world
        .remove_routes_between(source_location_id, destination_id);
    let before_turn = lifecycle.session.as_ref().unwrap().state.character.turn;

    let result = fast_travel_to_known_location(
        &mut spatial,
        &mut lifecycle,
        &mut navigation,
        destination_id,
    );

    assert_eq!(
        result,
        Err("That location is not reachable through known routes.")
    );
    let game = &lifecycle.session.as_ref().unwrap().state;
    assert_eq!(game.character.location_id, source_location_id);
    assert_eq!(game.character.turn, before_turn);
    assert_eq!(spatial.session.as_ref().unwrap().location_id, source_key);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
}

#[test]
fn world_lab_playtest_is_disposable_and_returns_updated_map_to_editor() {
    let map = generate_local_map(123, "developer.world_lab", LocalMapConfig::default());
    let mut state = SpatialExplorationState::default();
    set_sandbox_map(&mut state, map);
    let mut navigation = NavigationState::default();

    assert!(start_sandbox_playtest(&mut state, &mut navigation));
    assert!(state.sandbox_mode);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert!(state.session.is_some());

    // The normal synchronization path must be a no-op: sandbox playtests do not
    // create a campaign or write their temporary map into world state.
    let mut lifecycle = LifecycleState::default();
    let game = crate::model::create_new_state(
        "Sandbox Isolation Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    lifecycle.session = Some(crate::bevy_lifecycle::GameSession {
        state: game,
        save_path: std::path::PathBuf::new(),
    });
    let original_spatial_areas = lifecycle
        .session
        .as_ref()
        .expect("campaign fixture should exist")
        .state
        .world
        .spatial_areas
        .clone();
    let original_exploration = lifecycle
        .session
        .as_ref()
        .expect("campaign fixture should exist")
        .state
        .character
        .exploration_session
        .clone();

    sync_spatial_to_game(&state, &mut lifecycle);

    let game_after_sync = &lifecycle.session.as_ref().unwrap().state;
    assert_eq!(game_after_sync.world.spatial_areas, original_spatial_areas);
    assert_eq!(
        game_after_sync.character.exploration_session,
        original_exploration
    );

    let current_position = state.position;
    map_mark_discovered(&mut state, current_position);
    let discovered_before_exit = state
        .maps
        .values()
        .next()
        .expect("playtest map should exist")
        .discovered_tiles
        .clone();
    assert!(discovered_before_exit.iter().any(|discovered| *discovered));

    exit_spatial(&mut state, &mut navigation);

    assert!(!state.sandbox_mode);
    assert!(state.session.is_none());
    assert!(state.maps.is_empty());
    assert_eq!(navigation.current_screen, Some(ScreenId::WorldLab));
    assert_eq!(
        sandbox_map(&state)
            .expect("updated map should return to the editor")
            .discovered_tiles,
        discovered_before_exit
    );
}

#[test]
fn sandbox_map_cannot_be_replaced_during_an_active_playtest() {
    let original = generate_local_map(123, "developer.world_lab", LocalMapConfig::default());
    let replacement = generate_local_map(456, "developer.world_lab", LocalMapConfig::default());
    let mut state = SpatialExplorationState::default();
    set_sandbox_map(&mut state, original.clone());
    let mut navigation = NavigationState::default();
    assert!(start_sandbox_playtest(&mut state, &mut navigation));

    set_sandbox_map(&mut state, replacement);

    let active_map = state
        .maps
        .values()
        .next()
        .expect("playtest map should remain mounted");
    assert_eq!(active_map.location_id, original.location_id);
    assert_eq!(active_map.seed, original.seed);
    assert_eq!(active_map.terrain, original.terrain);
    assert_eq!(active_map.props, original.props);
}

#[test]
fn contextual_prompt_names_each_target_instead_of_showing_an_action() {
    let mut game = crate::model::create_new_state(
        "Prompt Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let npc_id = game.world.allocate_id();
    game.npcs.push(crate::model::Npc::new(
        npc_id,
        "Mara",
        "Keeper",
        game.character.location_id,
        None,
    ));
    let corpse_id = game.world.allocate_id();
    game.corpses.push(crate::model::Corpse {
        id: corpse_id,
        former_name: "The Fallen Guard".into(),
        location_id: game.character.location_id,
        ..Default::default()
    });
    let destination_id = game
        .world
        .locations
        .iter()
        .find(|location| location.id != game.character.location_id)
        .expect("generated world should contain another location")
        .id;
    let mut map = generate_local_map(42, "location.prompt_test", LocalMapConfig::default());
    map.points_of_interest.clear();
    map.points_of_interest
        .push(crate::spatial::PointOfInterest {
            id: "test.black_altar".into(),
            position: map.entry,
            title: "Black Altar".into(),
            description: "A dark stone altar.".into(),
            discovered: true,
            interacted: false,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        });

    let interaction = |target, label: &str| AvailableInteraction {
        action: InteractionActionKind::Examine,
        target,
        label: label.into(),
    };
    assert_eq!(
        interaction_prompt_label(
            &[interaction(InteractionTarget::Npc(npc_id), "Talk — Mara")],
            &game,
            &map,
        ),
        "Mara"
    );
    assert_eq!(
        interaction_prompt_label(
            &[interaction(
                InteractionTarget::Corpse(corpse_id),
                "Search — The Fallen Guard"
            )],
            &game,
            &map,
        ),
        "The Fallen Guard"
    );
    assert_eq!(
        interaction_prompt_label(
            &[interaction(
                InteractionTarget::PointOfInterest("test.black_altar".into()),
                "Examine — Black Altar"
            )],
            &game,
            &map,
        ),
        "Black Altar"
    );
    let destination_name = game
        .world
        .location_by_id(destination_id)
        .unwrap()
        .name
        .clone();
    assert_eq!(
        interaction_prompt_label(
            &[interaction(
                InteractionTarget::Passage {
                    id: "test.passage".into(),
                    destination_id
                },
                "Enter — elsewhere"
            )],
            &game,
            &map,
        ),
        destination_name
    );
}

#[test]
fn contextual_prompt_counts_distinct_targets_not_action_entries() {
    let mut game = crate::model::create_new_state(
        "Prompt Count Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let npc_id = game.world.allocate_id();
    game.npcs.push(crate::model::Npc::new(
        npc_id,
        "Mara",
        "Keeper",
        game.character.location_id,
        None,
    ));
    let map = generate_local_map(43, "location.prompt_count_test", LocalMapConfig::default());
    let interactions = vec![
        AvailableInteraction {
            action: InteractionActionKind::Talk,
            target: InteractionTarget::Npc(npc_id),
            label: "Talk — Mara".into(),
        },
        AvailableInteraction {
            action: InteractionActionKind::Examine,
            target: InteractionTarget::Npc(npc_id),
            label: "Examine — Mara".into(),
        },
    ];
    assert_eq!(interaction_prompt_label(&interactions, &game, &map), "Mara");
}

#[test]
fn returning_to_spatial_exploration_requests_a_scene_rebuild() {
    assert!(should_refresh_spatial_scene(
        Some(ScreenId::Character),
        Some(ScreenId::SpatialExploration)
    ));
    assert!(should_refresh_spatial_scene(
        Some(ScreenId::Options),
        Some(ScreenId::SpatialExploration)
    ));
    assert!(!should_refresh_spatial_scene(
        Some(ScreenId::SpatialExploration),
        Some(ScreenId::SpatialExploration)
    ));
    assert!(!should_refresh_spatial_scene(
        Some(ScreenId::SpatialExploration),
        Some(ScreenId::Character)
    ));
}

#[test]
fn spatial_confront_control_requires_a_nearby_encounter_at_the_current_location() {
    let mut game = crate::model::create_new_state(
        "Investigation Test",
        crate::model::WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    let current_location = game.character.location_id;
    let mut map = crate::spatial::generate_local_map(
        17,
        format!("location.{current_location}"),
        crate::spatial::LocalMapConfig::default(),
    );
    map.props.clear();
    map.points_of_interest.clear();
    map.exits.clear();
    map.interactables.clear();
    assert!(crate::spatial::ensure_spatial_encounter(
        &mut map,
        "encounter.test.1".into(),
        "Ash Marauder".into(),
        "A hostile figure watches the road.".into(),
        18,
        3,
        "Marauder Token".into(),
    ));
    let encounter_position = map.encounters[0].position;
    let nearby = Vec2::new(
        f32::from(encounter_position.x) + 0.5,
        f32::from(encounter_position.y) + 0.5,
    );
    let distant = Vec2::new(f32::from(map.width) - 1.5, f32::from(map.height) - 1.5);

    assert!(spatial_investigation_available(&game, Some(&map), nearby));
    assert!(!spatial_investigation_available(&game, Some(&map), distant));

    let other_location = game
        .world
        .locations
        .iter()
        .find(|location| location.id != current_location)
        .expect("generated world should contain another location")
        .id;
    game.threat.activate(
        other_location,
        "A distant threat".to_string(),
        "Something stirs elsewhere.".to_string(),
    );
    assert!(spatial_investigation_available(&game, Some(&map), nearby));
}

#[test]
fn spatial_clock_formats_the_existing_two_hour_world_time_steps() {
    for (slot, expected) in [
        (0, "02:00"),
        (1, "04:00"),
        (2, "06:00"),
        (3, "08:00"),
        (4, "10:00"),
        (5, "12:00"),
        (6, "14:00"),
        (7, "16:00"),
        (8, "18:00"),
        (9, "20:00"),
        (10, "22:00"),
        (11, "00:00"),
        (12, "02:00"),
    ] {
        assert_eq!(crate::game::time::clock_display(slot, 0), expected);
    }
    assert_eq!(crate::game::time::clock_display(3, 1), "08:01");
    assert_eq!(crate::game::time::clock_display(3, 119), "09:59");
    assert_eq!(crate::game::time::clock_display(11, 119), "01:59");
}

#[test]
fn spatial_sky_positions_interpolate_within_each_two_hour_slot() {
    let start = sky_visual_at(3, 0);
    let middle = sky_visual_at(3, 60);
    let end = sky_visual_at(3, 119);

    assert_eq!(start.celestial, CelestialBody::Sun);
    assert!((middle.celestial_x - 40.0).abs() < 0.001);
    assert!((middle.celestial_y - 11.0).abs() < 0.001);
    assert!(end.celestial_x > middle.celestial_x);
    assert!(end.celestial_x < 46.0);
    assert_eq!(sky_visual_at(1, 60).celestial, CelestialBody::Moon);
    assert_eq!(sky_visual_at(1, 60).celestial_x, 82.0);
}

#[test]
fn spatial_environment_tint_tracks_dawn_day_dusk_and_night() {
    assert!(spatial_environment_tint(1).is_some());
    assert!(spatial_environment_tint(2).is_some());
    assert!(spatial_environment_tint(3).is_none());
    assert!(spatial_environment_tint(6).is_none());
    assert!(spatial_environment_tint(7).is_some());
    assert!(spatial_environment_tint(8).is_some());
    assert!(spatial_environment_tint(9).is_some());
    assert!(spatial_environment_tint(0).is_some());
    assert!(spatial_environment_tint(21).is_some());
}

#[test]
fn spatial_clock_advances_one_world_minute_per_three_real_seconds() {
    let mut spatial = SpatialExplorationState::default();
    let mut game = crate::model::create_new_state(
        "Clock Test",
        crate::model::WorldMode::New,
        "Traveller".into(),
        "Wanderer".into(),
    );
    let initial_points = game.world.time_points;

    // No movement input is involved: simply remaining on the map advances time.
    for _ in 0..2 {
        advance_spatial_clock(&mut spatial, &mut game, 1.0);
    }
    assert_eq!(game.world.minutes_into_time_point, 0);

    advance_spatial_clock(&mut spatial, &mut game, 1.0);
    assert_eq!(game.world.minutes_into_time_point, 1);
    assert_eq!(game.world.time_points, initial_points);
    assert_eq!(
        crate::game::time::clock_display(
            game.world.time_points,
            game.world.minutes_into_time_point,
        ),
        "08:01"
    );

    for _ in 0..357 {
        advance_spatial_clock(&mut spatial, &mut game, 1.0);
    }
    assert_eq!(game.world.time_points, initial_points + 1);
    assert_eq!(game.world.minutes_into_time_point, 0);
    assert_eq!(
        crate::game::time::clock_display(
            game.world.time_points,
            game.world.minutes_into_time_point,
        ),
        "10:00"
    );
}

#[test]
fn spatial_clock_requires_active_unpaused_campaign_exploration() {
    let active = || {
        should_advance_spatial_clock(
            Some(ScreenId::SpatialExploration),
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            false,
        )
    };
    assert!(active());
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::Character),
        true,
        true,
        false,
        false,
        false,
        false,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        false,
        true,
        false,
        false,
        false,
        false,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        true,
        true,
        false,
        false,
        false,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        true,
        false,
        true,
        false,
        false,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        true,
        false,
        false,
        true,
        false,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        true,
        false,
        false,
        false,
        true,
        false,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        true,
        false,
        false,
        false,
        false,
        true,
        false,
    ));
    assert!(!should_advance_spatial_clock(
        Some(ScreenId::SpatialExploration),
        true,
        true,
        false,
        false,
        false,
        false,
        false,
        true,
    ));
}

#[test]
fn spatial_pause_button_long_press_opens_console_with_spatial_return_context() {
    let mut state = SpatialExplorationState::default();
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::SpatialExploration),
        ..default()
    };

    open_spatial_developer_console(&mut state, &mut navigation);

    assert_eq!(navigation.current_screen, Some(ScreenId::Console));
    assert_eq!(navigation.return_screen, Some(ScreenId::SpatialExploration));
}

#[test]
fn celestial_art_regions_select_separate_sun_and_moon_panels() {
    let (sun, moon) = celestial_source_rects(UVec2::new(1_672, 941))
        .expect("landscape celestial atlas should be accepted");

    assert!(sun.min.x >= 0.0);
    assert!(sun.max.x < moon.min.x);
    assert!(moon.max.x <= 1_672.0);
    assert!(sun.min.y >= 0.0);
    assert_eq!(sun.min.y, moon.min.y);
    assert_eq!(sun.max.y, moon.max.y);
    assert!(moon.max.y <= 941.0);
}

#[test]
fn celestial_art_regions_reject_non_landscape_images() {
    assert!(celestial_source_rects(UVec2::new(512, 1024)).is_none());
    assert!(celestial_source_rects(UVec2::new(1, 512)).is_none());
}

#[test]
fn sky_visual_uses_dedicated_celestial_art_instead_of_icon_names() {
    assert_eq!(sky_visual_at(3, 0).celestial, CelestialBody::Sun);
    assert_eq!(sky_visual_at(10, 0).celestial, CelestialBody::Moon);
}

#[test]
fn sky_visual_keeps_distinct_night_dawn_day_and_dusk_states() {
    let night = sky_visual_at(0, 0);
    let dawn = sky_visual_at(1, 0);
    let day = sky_visual_at(4, 0);
    let dusk = sky_visual_at(7, 0);

    assert!(matches!(night.celestial, CelestialBody::Moon));
    assert!(!night.warm_horizon);
    assert!(dawn.warm_horizon);
    assert!(matches!(dawn.celestial, CelestialBody::Moon));
    assert!(!day.warm_horizon);
    assert!(matches!(day.celestial, CelestialBody::Sun));
    assert!(dusk.warm_horizon);
    assert!(matches!(dusk.celestial, CelestialBody::Sun));
    assert_ne!(night.background, day.background);
}

#[test]
fn spatial_time_visuals_cycle_across_the_full_world_clock() {
    for time_points in 0..12 {
        let sky = sky_visual_at(time_points, 0);
        assert!(sky.celestial_x.is_finite());
        assert!(sky.celestial_y.is_finite());
        assert!((0.0..=100.0).contains(&sky.celestial_x));
        assert!((0.0..=100.0).contains(&sky.celestial_y));
    }
    assert_eq!(
        sky_visual_at(0, 0).background,
        sky_visual_at(12, 0).background
    );
    assert_eq!(
        sky_visual_at(3, 0).celestial_x,
        sky_visual_at(15, 0).celestial_x
    );
}

#[test]
fn interior_door_state_blocks_and_allows_continuous_grid_edge_crossing() {
    let mut map = crate::spatial::generate_local_map_with_layout(
        42,
        "location.door_collision",
        crate::spatial::LocalMapConfig::default(),
        Some("shrine_chamber"),
    );
    let door = map.doors[0].clone();
    let from = Vec2::new(5.5, 7.5);
    let to = Vec2::new(5.5, 8.5);

    map.set_door_state(&door.id, crate::spatial::DoorState::Closed);
    assert!(!can_cross_position_edge(&map, from, to));
    map.set_door_state(&door.id, crate::spatial::DoorState::Open);
    assert!(can_cross_position_edge(&map, from, to));
    map.set_door_state(&door.id, crate::spatial::DoorState::Locked);
    assert!(!can_cross_position_edge(&map, from, to));
}

#[test]
fn underground_generic_fallback_uses_broken_stone_art_and_keeps_wall_tops() {
    assert_eq!(underground_terrain_image_index(Terrain::Floor), 2);
    assert_eq!(underground_terrain_image_index(Terrain::Ash), 2);
    assert_eq!(underground_terrain_image_index(Terrain::Rubble), 2);
    assert_eq!(underground_terrain_image_index(Terrain::Ford), 2);
    assert_eq!(underground_terrain_image_index(Terrain::Wall), 3);
    assert_eq!(underground_terrain_image_index(Terrain::Water), 0);
    assert_eq!(underground_terrain_image_index(Terrain::Sand), 0);
    assert_eq!(underground_terrain_image_index(Terrain::Bridge), 0);
}

#[test]
fn underground_geology_atlas_maps_each_material_floor_and_ledge() {
    for (material, floor_index, ledge_index) in [
        (GeologicalMaterial::PaleGranite, 0, 3),
        (GeologicalMaterial::VeilSlate, 1, 4),
        (GeologicalMaterial::CinderBasalt, 2, 5),
    ] {
        for terrain in [Terrain::Floor, Terrain::Ash, Terrain::Rubble, Terrain::Ford] {
            assert_eq!(
                underground_geology_tile_index(terrain, material),
                Some(floor_index)
            );
        }
        assert_eq!(
            underground_geology_tile_index(Terrain::Wall, material),
            Some(ledge_index)
        );
    }
    for terrain in [Terrain::Sand, Terrain::Water, Terrain::Bridge] {
        assert_eq!(
            underground_geology_tile_index(terrain, GeologicalMaterial::PaleGranite),
            None
        );
    }
}

#[test]
fn geological_texture_discovery_tint_preserves_art_and_shades_unknown_tiles() {
    assert_eq!(geological_texture_discovery_tint(true), Color::WHITE);
    assert_eq!(
        geological_texture_discovery_tint(false),
        Color::srgb(0.48, 0.48, 0.48)
    );
}

#[test]
fn underground_geology_palette_distinguishes_materials_and_discovery() {
    let materials = [
        GeologicalMaterial::PaleGranite,
        GeologicalMaterial::VeilSlate,
        GeologicalMaterial::CinderBasalt,
    ];
    for terrain in [Terrain::Wall, Terrain::Floor, Terrain::Rubble] {
        let colors = materials.map(|material| geological_terrain_tint(terrain, material, true));
        for (index, color) in colors.iter().enumerate() {
            assert!(colors[index + 1..].iter().all(|other| other != color));
        }
    }
    let wall_faces = materials.map(|material| geological_wall_face_tint(material, true));
    for (index, color) in wall_faces.iter().enumerate() {
        assert!(wall_faces[index + 1..].iter().all(|other| other != color));
    }
    for material in materials {
        assert_ne!(
            geological_terrain_tint(Terrain::Wall, material, true),
            geological_terrain_tint(Terrain::Wall, material, false)
        );
        assert_ne!(
            geological_wall_face_tint(material, true),
            geological_wall_face_tint(material, false)
        );
    }
}

#[test]
fn geological_detail_hash_is_deterministic_and_location_specific() {
    let position = GridPosition { x: 17, y: 23 };
    let anchor = crate::geography::MacroCoordinate::in_stratum(640, -320, -2);
    let hash = geological_detail_hash(position, anchor, GeologicalMaterial::VeilSlate);
    assert_eq!(
        hash,
        geological_detail_hash(position, anchor, GeologicalMaterial::VeilSlate)
    );
    assert_ne!(
        hash,
        geological_detail_hash(
            GridPosition { x: 18, y: 23 },
            anchor,
            GeologicalMaterial::VeilSlate
        )
    );
    assert_ne!(
        hash,
        geological_detail_hash(
            position,
            crate::geography::MacroCoordinate::in_stratum(641, -320, -2),
            GeologicalMaterial::VeilSlate
        )
    );
    assert_ne!(
        hash,
        geological_detail_hash(position, anchor, GeologicalMaterial::PaleGranite)
    );
}

#[test]
fn spatial_material_palette_distinguishes_terrain_and_crossing_types() {
    let discovered = [
        terrain_tint(Terrain::Floor, true, None),
        terrain_tint(Terrain::Ash, true, None),
        terrain_tint(Terrain::Rubble, true, None),
        terrain_tint(Terrain::Sand, true, None),
        terrain_tint(Terrain::Water, true, None),
        terrain_tint(Terrain::Ford, true, None),
        terrain_tint(Terrain::Bridge, true, None),
        terrain_tint(Terrain::Wall, true, None),
    ];
    for (index, color) in discovered.iter().enumerate() {
        assert!(discovered[index + 1..].iter().all(|other| other != color));
    }

    let undiscovered = [
        terrain_tint(Terrain::Floor, false, None),
        terrain_tint(Terrain::Ash, false, None),
        terrain_tint(Terrain::Rubble, false, None),
        terrain_tint(Terrain::Sand, false, None),
        terrain_tint(Terrain::Water, false, None),
        terrain_tint(Terrain::Ford, false, None),
        terrain_tint(Terrain::Bridge, false, None),
        terrain_tint(Terrain::Wall, false, None),
    ];
    for (index, color) in undiscovered.iter().enumerate() {
        assert!(undiscovered[index + 1..].iter().all(|other| other != color));
    }

    for (visible, obscured) in discovered.iter().zip(undiscovered.iter()) {
        assert_ne!(visible, obscured);
    }
}

#[test]
fn biome_context_changes_visible_floor_palette_without_changing_other_materials() {
    let biome_colors = [
        Biome::Ocean,
        Biome::Coast,
        Biome::Desert,
        Biome::Grassland,
        Biome::TemperateForest,
        Biome::Taiga,
        Biome::Tundra,
        Biome::Alpine,
    ]
    .map(|biome| terrain_tint(Terrain::Floor, true, Some(biome)));
    for (index, color) in biome_colors.iter().enumerate() {
        assert!(
            biome_colors[index + 1..].iter().all(|other| other != color),
            "each biome should have a distinct provisional floor tint"
        );
    }

    assert_eq!(
        terrain_tint(Terrain::Wall, true, Some(Biome::Desert)),
        terrain_tint(Terrain::Wall, true, None)
    );
    assert_ne!(
        terrain_tint(Terrain::Floor, true, Some(Biome::Desert)),
        terrain_tint(Terrain::Floor, false, Some(Biome::Desert))
    );
}

#[test]
fn spatial_material_palette_distinguishes_stone_and_wood_props() {
    assert_ne!(
        spatial_prop_tint(SpatialPropKind::Pillar, true),
        spatial_prop_tint(SpatialPropKind::Table, true)
    );
    assert_ne!(
        spatial_prop_tint(SpatialPropKind::Pillar, false),
        spatial_prop_tint(SpatialPropKind::Table, false)
    );
    assert_ne!(
        spatial_prop_tint(SpatialPropKind::Pillar, true),
        spatial_prop_tint(SpatialPropKind::Pillar, false)
    );
    assert_ne!(
        spatial_prop_tint(SpatialPropKind::Table, true),
        spatial_prop_tint(SpatialPropKind::Table, false)
    );
}

#[test]
fn water_and_sand_reuse_the_existing_ground_art_with_distinct_material_tints() {
    assert_eq!(
        terrain_image_index(Terrain::Sand),
        terrain_image_index(Terrain::Floor)
    );
    assert_eq!(
        terrain_image_index(Terrain::Water),
        terrain_image_index(Terrain::Floor)
    );
    assert_eq!(
        terrain_image_index(Terrain::Ford),
        terrain_image_index(Terrain::Rubble)
    );
    assert_eq!(
        terrain_image_index(Terrain::Bridge),
        terrain_image_index(Terrain::Floor)
    );
    assert_ne!(
        terrain_tint(Terrain::Sand, true, None),
        terrain_tint(Terrain::Water, true, None)
    );
    assert_ne!(
        terrain_tint(Terrain::Sand, false, None),
        terrain_tint(Terrain::Water, false, None)
    );
    assert_eq!(
        terrain_depth(Terrain::Water, Vec2::new(2.5, 3.5)),
        GROUND_TERRAIN_DEPTH
    );
}

#[test]
fn route_landscape_placeholder_palette_distinguishes_every_environment() {
    let kinds = [
        RouteLandscapeKind::Water,
        RouteLandscapeKind::Mountain,
        RouteLandscapeKind::Forest,
        RouteLandscapeKind::Valley,
        RouteLandscapeKind::Desert,
        RouteLandscapeKind::Coast,
        RouteLandscapeKind::Tundra,
        RouteLandscapeKind::Grassland,
    ];
    let colors = kinds.map(route_landscape_color);
    for (index, color) in colors.iter().enumerate() {
        assert!(
            colors[index + 1..].iter().all(|other| other != color),
            "route landscape categories must remain visually distinguishable"
        );
    }
    assert_eq!(
        route_landscape_summary(&[
            RouteLandscapeSample {
                coordinate: crate::geography::MacroCoordinate::ORIGIN,
                kind: RouteLandscapeKind::Forest,
                elevation_q16: 0,
            },
            RouteLandscapeSample {
                coordinate: crate::geography::MacroCoordinate::new(32, 0),
                kind: RouteLandscapeKind::Forest,
                elevation_q16: 0,
            },
            RouteLandscapeSample {
                coordinate: crate::geography::MacroCoordinate::new(64, 0),
                kind: RouteLandscapeKind::Valley,
                elevation_q16: -1_000,
            },
            RouteLandscapeSample {
                coordinate: crate::geography::MacroCoordinate::new(96, 0),
                kind: RouteLandscapeKind::Water,
                elevation_q16: -2_000,
            },
        ]),
        "Forest / Valley / Water"
    );
}

#[test]
fn surface_detail_variation_is_stable_for_a_tile_and_changes_with_position() {
    let anchor = crate::geography::MacroCoordinate::new(1_237, -842);
    let surface = LocalSurfaceMap::sample_location(
        41,
        crate::geography::GEOGRAPHY_RULESET_VERSION,
        anchor,
        64,
        48,
    )
    .unwrap();
    let sample = surface.sample_at_tile(32, 24).unwrap();
    let position = GridPosition { x: 32, y: 24 };

    assert_eq!(
        surface_detail_hash(position, sample),
        surface_detail_hash(position, sample)
    );
    assert_ne!(
        surface_detail_hash(position, sample),
        surface_detail_hash(GridPosition { x: 33, y: 24 }, sample)
    );
}

#[test]
fn spatial_character_cache_keys_are_stable_and_include_layer_contracts() {
    let layer = CharacterSpatialLayer {
        id: "body.base".into(),
        slot: "body".into(),
        asset: None,
        layer: 10,
        placeholder_color: [70, 80, 90, 255],
    };
    let config = PlayerAnimationConfig::default();
    let first = spatial_character_cache_key(std::slice::from_ref(&layer), config);
    let second = spatial_character_cache_key(std::slice::from_ref(&layer), config);
    assert_eq!(first, second);

    let mut changed = layer.clone();
    changed.placeholder_color = [71, 80, 90, 255];
    assert_ne!(first, spatial_character_cache_key(&[changed], config));

    let mut authored = layer;
    authored.asset = Some("spatial/characters/body/base.png".into());
    assert_ne!(first, spatial_character_cache_key(&[authored], config));
}

#[test]
fn benchmark_scene_is_transient_and_restores_the_previous_player_position() {
    let mut state = SpatialExplorationState::default();
    let previous_position = Vec2::new(7.5, 9.5);
    let previous_surface = positive_elevation_test_surface();
    state.position = previous_position;
    state.surface = Some(previous_surface.clone());
    let map = crate::spatial::generate_local_map_with_layout(
        0x5445_5553,
        "benchmark.spatial.test",
        crate::spatial::LocalMapConfig {
            width: 32,
            height: 24,
        },
        None,
    );
    start_benchmark_scene(&mut state, map);

    assert!(state.benchmark_mode);
    assert!(state.benchmark_map.is_some());
    assert!(state.surface.is_some());
    assert_ne!(state.surface, Some(previous_surface.clone()));
    assert!(state.surface.as_ref().is_some_and(|surface| {
        global_surface_position_at_local_position(surface, state.position).is_some()
    }));
    assert_eq!(
        state.benchmark_previous_surface,
        Some(previous_surface.clone())
    );
    assert!(state.dirty);

    let second_map = crate::spatial::generate_local_map_with_layout(
        0x5445_5554,
        "benchmark.spatial.test.second",
        crate::spatial::LocalMapConfig {
            width: 32,
            height: 24,
        },
        None,
    );
    start_benchmark_scene(&mut state, second_map);
    assert_eq!(
        state.benchmark_previous_surface,
        Some(previous_surface.clone())
    );

    stop_benchmark_scene(&mut state);

    assert!(!state.benchmark_mode);
    assert!(state.benchmark_map.is_none());
    assert_eq!(state.surface, Some(previous_surface));
    assert_eq!(state.surface_chunk_residency.resident_count(), 0);
    assert_eq!(state.position, previous_position);
    assert!(state.benchmark_cleanup_pending);
}

#[test]
fn surface_chunk_residency_radius_tracks_viewport_and_stays_bounded() {
    let default = surface_chunk_streaming_config(None);
    assert_eq!(default.active_radius, 3);
    assert_eq!(default.prefetch_radius, 4);
    assert_eq!(default.max_resident_chunks, 81);
    assert_eq!(SURFACE_CHUNK_ACTIVE_TILE_SPAN, 56);

    let landscape = surface_chunk_streaming_config(Some((Vec2::new(1_280.0, 720.0), 1.0)));
    assert_eq!(landscape.active_radius, 4);
    assert_eq!(landscape.prefetch_radius, 5);
    assert_eq!(landscape.max_resident_chunks, 121);

    let portrait = surface_chunk_streaming_config(Some((Vec2::new(720.0, 1_600.0), 1.0)));
    assert_eq!(
        portrait.active_radius,
        SurfaceChunkStreamingConfig::MAX_RADIUS
    );
    assert_eq!(
        portrait.prefetch_radius,
        SurfaceChunkStreamingConfig::MAX_RADIUS
    );
    assert_eq!(portrait.max_resident_chunks, 289);
}

#[test]
fn outdoor_scene_chunk_filter_uses_active_residency_and_preserves_interior_fallback() {
    let surface = positive_elevation_test_surface();
    let player_global = global_surface_position_at_local_position(&surface, Vec2::new(32.5, 24.5))
        .expect("the fixture centre should be calibrated");
    let plan = SurfaceChunkStreamingPlan::around(
        player_global,
        SurfaceChunkStreamingConfig {
            active_radius: SURFACE_CHUNK_ACTIVE_RADIUS,
            prefetch_radius: SURFACE_CHUNK_PREFETCH_RADIUS,
            max_resident_chunks: SURFACE_CHUNK_MAX_RESIDENT,
        },
    )
    .unwrap();
    let mut state = SpatialExplorationState {
        surface: Some(surface.clone()),
        ..Default::default()
    };
    state
        .surface_chunk_residency
        .reconcile(&surface, &plan, &[], 0);

    assert!(surface_tile_is_active(
        &state,
        GridPosition { x: 32, y: 24 },
        true,
    ));
    assert!(!surface_tile_is_active(
        &state,
        GridPosition { x: 63, y: 47 },
        true,
    ));

    state.surface = None;
    assert!(surface_tile_is_active(
        &state,
        GridPosition { x: 63, y: 47 },
        false,
    ));
}

#[test]
fn outdoor_chunk_filter_keeps_water_tiles_without_calibrated_elevation() {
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
                .is_some_and(|sample| !sample.is_land() && sample.elevation_q16() < 0)
        })
        .expect("the fixture should contain an ocean anchor");
    let surface = LocalSurfaceMap::sample_location(seed, GEOGRAPHY_RULESET_VERSION, anchor, 64, 48)
        .expect("the water fixture should produce a local projection");
    let water_tile = (0..surface.dimensions().1)
        .flat_map(|y| (0..surface.dimensions().0).map(move |x| GridPosition { x, y }))
        .find(|position| {
            surface
                .sample_at_tile(position.x, position.y)
                .is_some_and(|sample| sample.height_above_sea_level_mm().is_none())
        })
        .expect("the ocean-centred fixture should contain uncalibrated water tiles");
    assert!(surface
        .global_position_at_tile_center(water_tile.x, water_tile.y)
        .is_none());
    let (x_mm, z_mm) = surface
        .global_horizontal_position_at_tile_center(water_tile.x, water_tile.y)
        .expect("water still has calibrated horizontal coordinates");
    let plan = SurfaceChunkStreamingPlan::around(
        GlobalSpatialPosition::from_millimetres(x_mm, 0, z_mm),
        SurfaceChunkStreamingConfig {
            active_radius: 0,
            prefetch_radius: 0,
            max_resident_chunks: 1,
        },
    )
    .unwrap();
    let mut state = SpatialExplorationState {
        surface: Some(surface.clone()),
        ..Default::default()
    };
    state
        .surface_chunk_residency
        .reconcile(&surface, &plan, &[], 0);

    assert!(surface_tile_is_active(&state, water_tile, true));
}

#[test]
fn outdoor_actor_chunk_activation_prefers_authoritative_global_position() {
    let surface = positive_elevation_test_surface();
    let player_global = global_surface_position_at_local_position(&surface, Vec2::new(32.5, 24.5))
        .expect("the fixture centre should be calibrated");
    let plan = SurfaceChunkStreamingPlan::around(
        player_global,
        SurfaceChunkStreamingConfig {
            active_radius: SURFACE_CHUNK_ACTIVE_RADIUS,
            prefetch_radius: SURFACE_CHUNK_PREFETCH_RADIUS,
            max_resident_chunks: SURFACE_CHUNK_MAX_RESIDENT,
        },
    )
    .unwrap();
    let mut state = SpatialExplorationState {
        surface: Some(surface.clone()),
        ..Default::default()
    };
    state
        .surface_chunk_residency
        .reconcile(&surface, &plan, &[], 0);

    let distant_global = GlobalSpatialPosition::from_millimetres(
        player_global.x_mm + 8 * crate::spatial_chunks::SPATIAL_CHUNK_EDGE_MM,
        player_global.y_mm,
        player_global.z_mm,
    );
    assert!(!surface_actor_is_active(
        &state,
        GridPosition { x: 32, y: 24 },
        Some(distant_global),
        true,
    ));
    assert!(surface_actor_is_active(
        &state,
        GridPosition { x: 63, y: 47 },
        Some(player_global),
        true,
    ));
    assert!(surface_actor_is_active(
        &state,
        GridPosition { x: 32, y: 24 },
        None,
        true,
    ));
    assert!(!surface_actor_is_active(
        &state,
        GridPosition { x: 63, y: 47 },
        None,
        true,
    ));
}

#[test]
fn outdoor_scene_falls_back_to_legacy_tiles_outside_surface_projection_bounds() {
    let surface = positive_elevation_test_surface();
    let player_global = global_surface_position_at_local_position(&surface, Vec2::new(32.5, 24.5))
        .expect("the fixture centre should be calibrated");
    let plan = SurfaceChunkStreamingPlan::around(
        player_global,
        SurfaceChunkStreamingConfig {
            active_radius: SURFACE_CHUNK_ACTIVE_RADIUS,
            prefetch_radius: SURFACE_CHUNK_PREFETCH_RADIUS,
            max_resident_chunks: SURFACE_CHUNK_MAX_RESIDENT,
        },
    )
    .unwrap();
    let mut state = SpatialExplorationState {
        surface: Some(surface.clone()),
        ..Default::default()
    };
    state
        .surface_chunk_residency
        .reconcile(&surface, &plan, &[], 0);

    assert!(surface_tile_is_active(
        &state,
        GridPosition { x: 32, y: 24 },
        true,
    ));
    assert!(surface_tile_is_active(
        &state,
        GridPosition { x: 100, y: 100 },
        true,
    ));
    assert!(surface_actor_is_active(
        &state,
        GridPosition { x: 100, y: 100 },
        None,
        true,
    ));
}

#[test]
fn outdoor_heightfield_mesh_preserves_shared_projected_chunk_edges() {
    let surface = positive_elevation_test_surface();
    let map = generate_local_map(7_321, "location.surface_mesh.test", Default::default());
    let centre = SurfaceChunkCoordinate::from_global_position(
        surface
            .anchor()
            .surface_reference_position()
            .expect("anchor maps globally"),
    );
    let make_chunk = |coordinate: SurfaceChunkCoordinate| {
        let vertices = (0..17_u16)
            .flat_map(|z| {
                (0..17_u16).map(move |x| SurfaceHeightfieldVertex {
                    x_mm: x * 1_000,
                    z_mm: z * 1_000,
                    elevation_mm: Some(125_000),
                    biome: Biome::Grassland,
                    water: SurfaceWaterFeature::Land,
                    river_width: None,
                })
            })
            .collect::<Vec<_>>();
        let mut triangles = Vec::with_capacity(16 * 16 * 2);
        for row in 0..16_u16 {
            for column in 0..16_u16 {
                let top_left = row * 17 + column;
                let top_right = top_left + 1;
                let bottom_left = (row + 1) * 17 + column;
                let bottom_right = bottom_left + 1;
                triangles.push([top_left, bottom_left, top_right]);
                triangles.push([top_right, bottom_left, bottom_right]);
            }
        }
        SurfaceHeightfieldChunk {
            coordinate,
            vertices,
            triangles,
        }
    };
    let first = make_chunk(centre);
    let second = make_chunk(SurfaceChunkCoordinate {
        x: centre.x + 1,
        z: centre.z,
    });

    let first_mesh = surface_heightfield_mesh(&surface, &map, &first)
        .expect("first land chunk should produce a mesh");
    let second_mesh = surface_heightfield_mesh(&surface, &map, &second)
        .expect("second land chunk should produce a mesh");
    let first_positions = match first_mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(values)) => values,
        other => panic!("expected float3 positions, got {other:?}"),
    };
    let second_positions = match second_mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(values)) => values,
        other => panic!("expected float3 positions, got {other:?}"),
    };
    assert_eq!(first_positions.len(), 17 * 17);
    assert_eq!(second_positions.len(), 17 * 17);
    assert!(matches!(
        first_mesh.attribute(Mesh::ATTRIBUTE_UV_0),
        Some(bevy::mesh::VertexAttributeValues::Float32x2(values)) if values.len() == 17 * 17
    ));
    assert!(first_mesh.indices().is_some());
    assert!(second_mesh.indices().is_some());
    for row in 0..17 {
        assert_eq!(
            first_positions[row * 17 + 16],
            second_positions[row * 17],
            "shared boundary row {row} must use the exact same projected vertex"
        );
    }

    let (surface_width, _) = surface.dimensions();
    let east_chunk_offset = (i64::from(surface_width) * LOCAL_SURFACE_TILE_SIZE_MM / 2)
        .div_euclid(SPATIAL_CHUNK_EDGE_MM)
        + 1;
    let first_outside_coordinate = SurfaceChunkCoordinate {
        x: centre.x + east_chunk_offset,
        z: centre.z,
    };
    let second_outside_coordinate = SurfaceChunkCoordinate {
        x: first_outside_coordinate.x + 1,
        z: first_outside_coordinate.z,
    };
    let (outside_x_mm, outside_z_mm) = first_outside_coordinate
        .origin_xz_mm()
        .expect("outside chunk should have a representable global origin");
    assert!(surface
        .map_offset_mm_at_global_position(GlobalSpatialPosition::from_millimetres(
            outside_x_mm,
            0,
            outside_z_mm,
        ))
        .is_none());
    let outside_first =
        surface_heightfield_mesh(&surface, &map, &make_chunk(first_outside_coordinate))
            .expect("global chunk geometry beyond the local map should still render");
    let outside_second =
        surface_heightfield_mesh(&surface, &map, &make_chunk(second_outside_coordinate))
            .expect("the adjacent outside chunk should still render");
    let outside_first_positions = match outside_first.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(values)) => values,
        other => panic!("expected float3 positions, got {other:?}"),
    };
    let outside_second_positions = match outside_second.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(values)) => values,
        other => panic!("expected float3 positions, got {other:?}"),
    };
    assert_eq!(outside_first_positions.len(), 17 * 17);
    assert_eq!(outside_second_positions.len(), 17 * 17);
    for row in 0..17 {
        assert_eq!(
            outside_first_positions[row * 17 + 16],
            outside_second_positions[row * 17],
            "outside shared boundary row {row} must remain exactly coincident"
        );
    }
}

#[test]
fn outdoor_actor_projection_uses_the_same_surface_elevation_as_terrain() {
    let surface = positive_elevation_test_surface();
    let map = generate_local_map(
        7_321,
        "location.surface_projection.test",
        Default::default(),
    );
    let local_position = Vec2::new(32.0, 24.0);
    let flat = map_to_world(local_position, Some(&map));
    let elevated = map_to_world_on_surface(local_position, &map, Some(&surface));
    assert!(elevated.y > flat.y);
    assert_eq!(elevated.x, flat.x);
}
