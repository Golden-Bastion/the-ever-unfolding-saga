use super::*;
use crate::content::{EventConditionContent, EventEffectContent};
use crate::model::{create_new_state, EventCooldown, WorldMode};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be valid")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("ever_unfolding_saga_save_tests_{}", stamp));
    fs::create_dir_all(&path).expect("temporary directory should be created");
    path
}

#[test]
fn compressed_save_round_trips() {
    let dir = temp_dir();
    let path = character_save_path(&dir, "Ash Walker");
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "Ash Walker".to_string(),
    );
    state.character.turn = 7;
    state.world.event_cooldowns.push(EventCooldown {
        event_id: "travel.ruined-road".to_string(),
        ready_at_turn: 11,
    });
    let mut map = crate::spatial::generate_local_map(
        77,
        "location.1",
        crate::spatial::LocalMapConfig::default(),
    );
    map.mark_tile_discovered(map.entry);
    map.points_of_interest[0].discovered = true;
    map.points_of_interest[0].interacted = true;
    map.set_terrain(map.entry, crate::spatial::Terrain::Rubble);
    state.world.spatial_areas.push(crate::spatial::SpatialArea::from(map.clone()));
    state.world.discovered_route_ids = state
        .world
        .routes
        .first()
        .map(|route| vec![route.id.clone()])
        .unwrap_or_default();
    state.world.surveyed_region_ids = state.world.regions.iter().map(|region| region.id).collect();
    state.character.exploration_session = Some(crate::spatial::ExplorationSession {
        location_id: map.location_id.clone(),
        area_id: crate::spatial::SpatialArea::default_id_for_location_key(&map.location_id),
        position: map.entry,
    });
    state.character.exploration_position = Some(crate::model::ExplorationPosition {
        x: f32::from(map.entry.x) + 0.73,
        y: f32::from(map.entry.y) + 0.29,
    });

    let generation = state.world.generation;
    let original_region_coordinates = state
        .world
        .regions
        .iter()
        .map(|region| region.coordinate)
        .collect::<Vec<_>>();
    let original_description = state.world.locations[0].description.clone();
    let original_exits = state.world.locations[0].exits.clone();
    state.world.locations[0].description = "A scar left by the first warden.".to_string();
    state.world.locations[0].dangerous = !state.world.locations[0].dangerous;
    state
        .world
        .record_history(7, "The world has changed.".to_string());
    state
        .world
        .set_waterbody_property("lake.12.34.abcd", "name", "Mirror Lake");
    state
        .world
        .set_surface_vertex_elevation_delta(-16_000, 32_000, -2_500);
    state
        .world
        .set_surface_vertex_elevation_delta(48_000, -64_000, 5_000);
    let mutated_description = state.world.locations[0].description.clone();
    let history_len = state.world.history.len();

    save_game(&path, &state).expect("save should succeed");
    let bytes = fs::read(&path).expect("save should exist");
    assert!(is_gzip(&bytes));

    let loaded = load_game(&path).expect("load should succeed");
    assert_eq!(loaded.character.turn, 7);
    assert_eq!(loaded.character.name, "Tester");
    assert_eq!(loaded.world.event_cooldowns, state.world.event_cooldowns);
    assert_eq!(
        loaded.world.discovered_route_ids,
        state.world.discovered_route_ids
    );
    assert_eq!(
        loaded.world.surveyed_region_ids,
        state.world.surveyed_region_ids
    );
    assert_eq!(loaded.world.spatial_areas[0].geometry, map.clone());
    assert!(loaded.world.spatial_areas[0].points_of_interest[0].interacted);
    assert!(loaded.world.spatial_areas[0].is_tile_discovered(map.entry));
    assert_eq!(
        loaded.character.exploration_session,
        state.character.exploration_session
    );
    assert_eq!(
        loaded.character.exploration_position,
        state.character.exploration_position
    );
    assert_eq!(loaded.rng_state, state.rng_state);
    assert_eq!(loaded.world.generation, generation);
    assert_eq!(
        loaded
            .world
            .regions
            .iter()
            .map(|region| region.coordinate)
            .collect::<Vec<_>>(),
        original_region_coordinates
    );
    assert_eq!(loaded.world.locations[0].description, mutated_description);
    assert_ne!(loaded.world.locations[0].description, original_description);
    assert_eq!(loaded.world.locations[0].exits, original_exits);
    assert_eq!(loaded.world.history.len(), history_len);
    assert_eq!(
        loaded
            .world
            .waterbody_modification("lake.12.34.abcd")
            .unwrap()
            .properties["name"],
        "Mirror Lake"
    );
    assert_eq!(
        loaded.world.surface_vertex_modifications(),
        state.world.surface_vertex_modifications()
    );
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn legacy_cartography_migration_preserves_known_travel_between_visited_locations() {
    let mut state = create_new_state(
        "Legacy Cartography",
        WorldMode::New,
        "Tester".to_string(),
        "Cartographer".to_string(),
    );
    state.world.cartography_version = 0;
    let source_id = state.character.location_id;
    let source = state.world.location_by_id(source_id).unwrap().clone();
    let destination_id = state.world.allocate_id();
    state.world.locations.push(crate::model::Location {
        id: destination_id,
        name: "Old Watch".into(),
        description: "A remembered destination.".into(),
        region_id: source.region_id,
        dangerous: false,
        corpse_ids: Vec::new(),
        exits: Vec::new(),
        spatial_layout: None,
        spatial_environment: None,
    });
    state
        .world
        .location_by_id_mut(source_id)
        .unwrap()
        .exits
        .push(destination_id);
    state.world.migrate_legacy_exits();
    state
        .world
        .spatial_areas
        .push(crate::spatial::generate_local_map(
            7,
            format!("location.{source_id}"),
            crate::spatial::LocalMapConfig::default(),
        )));
    let route_id = format!(
        "route.compat.legacy.{}.{}",
        source_id.min(destination_id),
        source_id.max(destination_id)
    );

    let migrated = normalize_loaded_game(state, SAVE_FILE_VERSION);

    assert_eq!(migrated.world.cartography_version, 1);
    assert!(migrated.world.is_route_discovered(&route_id));
    assert!(migrated.world.is_region_surveyed(source.region_id));
}

#[test]
fn exclusive_save_creation_never_overwrites_an_existing_file() {
    let dir = temp_dir();
    let path = dir.join("existing.save");
    fs::write(&path, b"keep this file").expect("existing file should be created");
    let state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "Import Collision".to_string(),
    );

    let error = write_save_file_exclusive(&path, &state, &[])
        .expect_err("exclusive creation must reject an existing destination");
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(
        fs::read(&path).expect("existing file should remain readable"),
        b"keep this file"
    );
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn save_list_metadata_exposes_character_world_and_format_details() {
    let dir = temp_dir();
    let path = character_save_path(&dir, "Metadata Test");
    let mut state = create_new_state(
        "The Cinder March",
        WorldMode::New,
        "Ash".to_string(),
        "Warden".to_string(),
    );
    state.character.level = 4;
    state.world.day = 12;
    let dependencies = vec![SavedModDependency {
        id: "campaign.example".into(),
        name: "Example Campaign".into(),
        version: "1.2.3".into(),
    }];

    save_game_with_dependencies(&path, &state, &dependencies)
        .expect("save with metadata should succeed");
    let metadata = read_save_metadata(&path).expect("save metadata should be readable");

    assert_eq!(metadata.character_display_name, "Ash the Warden");
    assert_eq!(metadata.character_level, 4);
    assert_eq!(metadata.world_name, "The Cinder March");
    assert_eq!(metadata.world_day, 12);
    assert_eq!(metadata.save_file_version, SAVE_FILE_VERSION);
    assert_eq!(metadata.mod_dependency_count, 1);
    assert_eq!(
        metadata.details_line(),
        "Level 4 | The Cinder March | Day 12 | Format v10 | 1 mod"
    );
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn save_metadata_details_line_pluralizes_multiple_mod_dependencies() {
    let metadata = SaveMetadata {
        character_display_name: "Ash the Warden".to_string(),
        character_level: 1,
        world_name: "The Cinder March".to_string(),
        world_day: 1,
        save_file_version: SAVE_FILE_VERSION,
        mod_dependency_count: 2,
    };

    assert_eq!(
        metadata.details_line(),
        format!(
            "Level 1 | The Cinder March | Day 1 | Format v{} | 2 mods",
            SAVE_FILE_VERSION
        )
    );
}

#[test]
fn save_metadata_round_trips_mod_dependencies() {
    let dir = temp_dir();
    let path = character_save_path(&dir, "Dependency Test");
    let state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "Dependency Test".to_string(),
    );
    let dependencies = vec![
        SavedModDependency {
            id: "campaign.example".into(),
            name: "Example Campaign".into(),
            version: "1.2.3".into(),
        },
        SavedModDependency {
            id: "assets.example".into(),
            name: "Example Assets".into(),
            version: "0.4.0".into(),
        },
    ];

    save_game_with_dependencies(&path, &state, &dependencies)
        .expect("save with dependencies should succeed");
    let loaded = load_game_with_metadata(&path).expect("save metadata should load");
    assert_eq!(loaded.mod_dependencies, dependencies);
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn older_save_without_spatial_fields_loads_with_defaults() {
    let dir = temp_dir();
    let path = dir.join("older-save.json");
    let state = create_new_state(
        "Legacy Spatial World",
        WorldMode::New,
        "Legacy Warden".to_string(),
        "Ash Walker".to_string(),
    );
    let payload = SaveFile {
        save_file_version: SAVE_FILE_VERSION,
        game: &state,
        runtime_generated_events: Vec::new(),
        mod_dependencies: Vec::new(),
    };
    let mut json: serde_json::Value = serde_json::to_value(payload).expect("save should serialize");
    let world = json["game"]["world"]
        .as_object_mut()
        .expect("world should be an object");
    world.remove("spatial_areas");
    let character = json["game"]["character"]
        .as_object_mut()
        .expect("character should be an object");
    character.remove("exploration_session");
    character.remove("exploration_position");
    fs::write(
        &path,
        serde_json::to_vec(&json).expect("legacy JSON should serialize"),
    )
    .expect("legacy save should be written");

    let loaded = load_game(&path).expect("older save should remain loadable");
    assert!(loaded.world.spatial_areas.is_empty());
    assert!(loaded.character.exploration_session.is_none());
    assert!(loaded.character.exploration_position.is_none());
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn version_three_save_loads_maps_without_room_and_door_fields() {
    let dir = temp_dir();
    let path = dir.join("version-three-save.json");
    let mut state = create_new_state(
        "Legacy Spatial World",
        WorldMode::New,
        "Legacy Warden".to_string(),
        "Ash Walker".to_string(),
    );
    let map = crate::spatial::generate_local_map(
        91,
        "location.legacy_shrine",
        crate::spatial::LocalMapConfig::default(),
    );
    state.world.spatial_areas.push(crate::spatial::SpatialArea::from(map.clone()));

    let payload = SaveFile {
        save_file_version: 3,
        game: &state,
        runtime_generated_events: Vec::new(),
        mod_dependencies: Vec::new(),
    };
    let mut json: serde_json::Value =
        serde_json::to_value(payload).expect("version-three save should serialize");
    let world = json["game"]["world"]
        .as_object_mut()
        .expect("world should be an object");
    world.remove("spatial_areas");
    world.remove("spatial_area_blueprints");
    world.remove("spatial_area_connections");
    world.remove("spatial_actor_ownership");
    let mut legacy_map = serde_json::to_value(&map)
        .expect("legacy map should serialize in its flattened form");
    let legacy_map_object = legacy_map
        .as_object_mut()
        .expect("legacy map payload should be an object");
    legacy_map_object.remove("rooms");
    legacy_map_object.remove("doors");
    world.insert("local_maps".into(), serde_json::json!([legacy_map]));
    fs::write(
        &path,
        serde_json::to_vec(&json).expect("legacy save JSON should serialize"),
    )
    .expect("version-three save should be written");

    let loaded = load_game(&path).expect("version-three save should remain loadable");
    assert_eq!(loaded.world.spatial_areas.len(), 1);
    let restored = &loaded.world.spatial_areas[0];
    assert!(restored.rooms.is_empty());
    assert!(restored.doors.is_empty());
    assert_eq!(restored.terrain, map.terrain);
    assert_eq!(restored.entry, map.entry);
    assert_eq!(restored.location_id, map.location_id);
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn save_replacement_keeps_the_latest_complete_save_readable() {
    let dir = temp_dir();
    let path = character_save_path(&dir, "Replacement Test");
    let mut first = create_new_state(
        "Test World",
        WorldMode::New,
        "First".to_string(),
        "Ash Walker".to_string(),
    );
    first.character.turn = 3;
    save_game(&path, &first).expect("initial save should succeed");

    let mut second = first.clone();
    second.character.turn = 9;
    save_game(&path, &second).expect("replacement save should succeed");

    let loaded = load_game(&path).expect("replacement save should remain readable");
    assert_eq!(loaded.character.turn, 9);
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn runtime_generated_events_round_trip_separately_from_authored_content() {
    let dir = temp_dir();
    let path = character_save_path(&dir, "Generated Events");
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "Ash Walker".to_string(),
    );
    let generated = EventContent {
        id: "generated.evolution.event.test".to_string(),
        trigger: "travel_arrival".to_string(),
        weight: 1,
        chance_percent: Some(100),
        cooldown_turns: Some(12),
        conditions: Some(EventConditionContent {
            dangerous: Some(true),
            ..Default::default()
        }),
        effects: vec![EventEffectContent::History {
            text: "A generated sign remains after the save.".to_string(),
        }],
    };
    let authored_id = state
        .campaign_content
        .as_ref()
        .unwrap()
        .events
        .first()
        .map(|event| event.id.clone())
        .expect("authored event should exist");
    state
        .campaign_content
        .as_mut()
        .unwrap()
        .events
        .push(generated.clone());

    save_game(&path, &state).expect("save should succeed");
    let loaded = load_game(&path).expect("load should succeed");
    let events = &loaded.campaign_content.as_ref().unwrap().events;
    assert!(events.iter().any(|event| event.id == authored_id));
    assert!(events.iter().any(|event| event.id == generated.id));
    assert_eq!(
        events
            .iter()
            .filter(|event| event.id == generated.id)
            .count(),
        1
    );
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn legacy_json_save_still_loads() {
    let dir = temp_dir();
    let path = legacy_save_path(&dir);
    let state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "Ash Walker".to_string(),
    );
    let payload = SaveFile {
        save_file_version: SAVE_FILE_VERSION,
        game: &state,
        runtime_generated_events: Vec::new(),
        mod_dependencies: Vec::new(),
    };
    fs::write(
        &path,
        serde_json::to_vec_pretty(&payload).expect("json should serialize"),
    )
    .expect("legacy save should be written");

    let loaded = load_game(&path).expect("legacy save should load");
    assert_eq!(loaded.character.name, state.character.name);
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn sanitize_filename_component_is_filesystem_safe() {
    assert_eq!(
        sanitize_filename_component("Ash/Walker:Night"),
        "Ash_Walker_Night"
    );
    assert_eq!(sanitize_filename_component("..."), "unnamed");
    assert_eq!(sanitize_filename_component("  Geralt  "), "Geralt");
}

#[test]
fn character_save_path_appends_character_name() {
    let path = character_save_path(Path::new("."), "Ash Walker");
    assert_eq!(
        path,
        PathBuf::from("./ever_unfolding_saga_save_Ash Walker.json.gz")
    );
}

#[test]
fn oversized_gzip_is_rejected_after_decompression() {
    let dir = temp_dir();
    let path = dir.join("oversized.json.gz");
    let file = File::create(&path).expect("save should be created");
    let mut encoder = GzEncoder::new(file, Compression::default());
    let chunk = vec![b'x'; 1024 * 1024];
    for _ in 0..9 {
        encoder
            .write_all(&chunk)
            .expect("test payload should write");
    }
    encoder.finish().expect("gzip should finish");

    let err = load_game(&path).expect_err("oversized gzip should fail");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert!(err.to_string().contains("decompressed"));
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn invalid_gzip_is_reported_as_invalid_data() {
    let dir = temp_dir();
    let path = dir.join("broken.json.gz");
    fs::write(&path, [0x1f, 0x8b, 0x00, 0x01]).expect("broken gzip should be written");

    let err = load_game(&path).expect_err("invalid gzip should fail");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn version_four_save_migrates_legacy_edges_and_passages_without_allocating_ids() {
    let dir = temp_dir();
    let path = dir.join("version-four-route-migration.json");
    let mut state = create_new_state(
        "Legacy Route World",
        WorldMode::New,
        "Legacy Warden".to_string(),
        "Ash Walker".to_string(),
    );
    let source_id = state.character.location_id;
    let destination_id = state
        .world
        .locations
        .iter()
        .find(|location| location.id != source_id)
        .expect("world should contain another location")
        .id;
    state.world.routes.clear();
    for location in &mut state.world.locations {
        location.exits.clear();
    }
    state
        .world
        .location_by_id_mut(source_id)
        .unwrap()
        .exits
        .push(destination_id);

    let map = crate::spatial::generate_local_map(
        992,
        format!("location.{source_id}"),
        crate::spatial::LocalMapConfig::default(),
    );
    let mut map = map;
    map.exits.push(crate::spatial::MapExit {
        id: format!("location.{source_id}.exit.{destination_id}"),
        route_id: None,
        route_profile: None,
        frontier: None,
        cave_target: None,
        position: crate::spatial::GridPosition {
            x: map.width - 1,
            y: 1,
        },
        target_location_id: destination_id,
    });
    state.world.spatial_areas.push(crate::spatial::SpatialArea::from(map.clone()));
    state
        .world
        .record_history(7, "A legacy route was travelled.");
    let expected_next_id = state.world.next_id;
    let expected_history = state.world.history.clone();

    let payload = SaveFile {
        save_file_version: 4,
        game: &state,
        runtime_generated_events: Vec::new(),
        mod_dependencies: Vec::new(),
    };
    let mut json: serde_json::Value =
        serde_json::to_value(payload).expect("legacy save should serialize");
    let world = json["game"]["world"]
        .as_object_mut()
        .expect("world should be an object");
    world.remove("spatial_areas");
    world.remove("spatial_area_blueprints");
    world.remove("spatial_area_connections");
    world.remove("spatial_actor_ownership");
    world.insert(
        "local_maps".into(),
        serde_json::json!([serde_json::to_value(&map).expect("legacy map should serialize")]),
    );
    world.remove("routes");
    let locations = world
        .get_mut("locations")
        .and_then(serde_json::Value::as_array_mut)
        .expect("legacy locations should be an array");
    let source_index = state
        .world
        .locations
        .iter()
        .position(|location| location.id == source_id)
        .unwrap();
    locations[source_index]["exits"] = serde_json::json!([destination_id]);
    let target_index = state
        .world
        .locations
        .iter()
        .position(|location| location.id == destination_id)
        .unwrap();
    locations[target_index]["exits"] = serde_json::json!([]);
    let legacy_exit = &mut world["local_maps"][0]["exits"][0];
    legacy_exit
        .as_object_mut()
        .expect("legacy map passage should be an object")
        .remove("route_id");

    fs::write(
        &path,
        serde_json::to_vec(&json).expect("legacy JSON should serialize"),
    )
    .expect("version-four save should be written");

    let loaded = load_game(&path).expect("version-four save should migrate");
    assert_eq!(loaded.world.next_id, expected_next_id);
    assert_eq!(loaded.world.history.len(), expected_history.len());
    assert_eq!(loaded.world.history[0].text, expected_history[0].text);
    assert_eq!(loaded.world.routes.len(), 1);
    let route = &loaded.world.routes[0];
    assert_eq!(
        route.id,
        format!(
            "route.compat.legacy.{}.{}",
            source_id.min(destination_id),
            source_id.max(destination_id)
        )
    );
    assert!(route.allows_travel(source_id, destination_id));
    assert!(!route.allows_travel(destination_id, source_id));
    assert_eq!(loaded.world.spatial_areas[0].exits[0].id, map.exits[0].id);
    assert_eq!(
        loaded.world.spatial_areas[0].exits[0].position,
        map.exits[0].position
    );
    assert_eq!(
        loaded.world.spatial_areas[0].exits[0].route_id.as_deref(),
        Some(route.id.as_str())
    );

    let migrated_again = crate::persistence::normalize_loaded_game(loaded.clone(), 4);
    assert_eq!(migrated_again.world.routes, loaded.world.routes);
    assert_eq!(migrated_again.world.next_id, expected_next_id);
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn version_five_save_receives_compatibility_geography_embedding() {
    let dir = temp_dir();
    let path = dir.join("version-five-geography-defaults.json");
    let state = create_new_state(
        "Legacy Geography World",
        WorldMode::New,
        "Legacy Warden".to_string(),
        "Ash Walker".to_string(),
    );
    let payload = SaveFile {
        save_file_version: 5,
        game: &state,
        runtime_generated_events: Vec::new(),
        mod_dependencies: Vec::new(),
    };
    let mut json: serde_json::Value =
        serde_json::to_value(payload).expect("version-five payload should serialize");
    let world = json["game"]["world"]
        .as_object_mut()
        .expect("world should be an object");
    for region in world["regions"]
        .as_array_mut()
        .expect("regions should be an array")
    {
        region
            .as_object_mut()
            .expect("region should be an object")
            .remove("coordinate");
    }
    world["generation"]
        .as_object_mut()
        .expect("generation metadata should be an object")
        .remove("geography_ruleset_version");
    for field in [
        "geography_seed",
        "geography_ruleset_version",
        "geography_embedding_version",
        "location_geography",
    ] {
        world.remove(field);
    }
    fs::write(
        &path,
        serde_json::to_vec(&json).expect("version-five save should serialize"),
    )
    .expect("version-five save should be written");

    let loaded = load_game(&path).expect("version-five save should remain loadable");
    assert!(loaded
        .world
        .regions
        .iter()
        .all(|region| region.coordinate.is_some()));
    assert_eq!(
        loaded.world.geography_seed,
        Some(state.world.generation.unwrap().seed)
    );
    assert_eq!(
        loaded.world.geography_ruleset_version,
        crate::geography::GEOGRAPHY_RULESET_VERSION
    );
    assert_eq!(
        loaded.world.generation.unwrap().geography_ruleset_version,
        crate::geography::GEOGRAPHY_RULESET_VERSION
    );
    assert_eq!(
        loaded.world.location_geography.len(),
        loaded.world.locations.len()
    );
    assert_eq!(
        loaded.world.geography_embedding_version,
        crate::geography::locations::LOCATION_GEOGRAPHY_EMBEDDING_VERSION
    );
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}

#[test]
fn equipped_character_and_corpse_appearance_round_trip_through_save_storage() {
    let dir = temp_dir();
    let path = character_save_path(&dir, "Equipment Keeper");
    let mut state = create_new_state(
        "Equipment Persistence",
        WorldMode::New,
        "Equipment Keeper".to_string(),
        "Wanderer".to_string(),
    );
    let item_id = state.world.allocate_id();
    state.character.inventory.push(crate::model::Item {
        id: item_id,
        name: "Ashen Pick".into(),
        description: "A balanced mining tool.".into(),
    });
    let equipped = crate::model::EquippedItem {
        item_id,
        definition_id: "equipment.item.ashen_pick".into(),
        slot: "weapon".into(),
        character_part_ids: vec!["equipment.layer.ashen_pick".into()],
    };
    assert!(state.character.equip_item(equipped.clone()).is_ok());

    let corpse_item_id = state.world.allocate_id();
    let corpse_equipped = crate::model::EquippedItem {
        item_id: corpse_item_id,
        definition_id: "equipment.item.ashen_pick".into(),
        slot: "weapon".into(),
        character_part_ids: vec!["equipment.layer.ashen_pick".into()],
    };
    state.corpses.push(crate::model::Corpse {
        id: state.world.allocate_id(),
        former_name: "Former Keeper".into(),
        former_title: "Wanderer".into(),
        location_id: state.character.location_id,
        inventory: vec![crate::model::Item {
            id: corpse_item_id,
            name: "Ashen Pick".into(),
            description: "A different item instance.".into(),
        }],
        equipped_items: vec![corpse_equipped.clone()],
        appearance: crate::model::CharacterAppearanceSnapshot {
            part_ids: corpse_equipped.character_part_ids.clone(),
            condition_names: vec!["Wounded".into()],
            layers: vec![crate::model::CharacterAppearanceLayerSnapshot {
                id: "equipment.layer.ashen_pick".into(),
                slot: "weapon".into(),
                layer: 45,
                placeholder_color: [147, 139, 119, 255],
            }],
        },
        ..Default::default()
    });

    save_game(&path, &state).expect("equipped state should save");
    let loaded = load_game(&path).expect("equipped state should load");
    assert_eq!(loaded.character.equipped_items, vec![equipped]);
    assert_eq!(loaded.character.inventory.len(), 1);
    assert_eq!(loaded.corpses[0].equipped_items, vec![corpse_equipped]);
    assert_eq!(
        loaded.corpses[0].appearance.part_ids,
        vec!["equipment.layer.ashen_pick"]
    );
    assert_eq!(
        loaded.corpses[0].appearance.layers[0].placeholder_color,
        [147, 139, 119, 255]
    );
    fs::remove_dir_all(&dir).expect("temporary directory should be removed");
}
