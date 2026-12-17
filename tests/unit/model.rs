use super::*;

#[test]
fn world_actor_global_positions_round_trip_and_default_for_legacy_records() {
    let position = GlobalSpatialPosition::from_millimetres(-32_001, 14_250, 64_000);

    let mut npc = Npc::new(101, "Mira", "Scout", 7, None);
    assert!(npc.set_global_spatial_position(Some(position)));
    assert!(!npc.set_global_spatial_position(Some(position)));
    let serialized_npc = serde_json::to_value(&npc).expect("NPC should serialize");
    let restored_npc: Npc =
        serde_json::from_value(serialized_npc.clone()).expect("NPC should deserialize");
    assert_eq!(restored_npc.global_spatial_position, Some(position));

    let mut legacy_npc = serialized_npc;
    legacy_npc
        .as_object_mut()
        .expect("NPC should serialize as an object")
        .remove("global_spatial_position");
    let restored_legacy_npc: Npc =
        serde_json::from_value(legacy_npc).expect("legacy NPC should remain readable");
    assert_eq!(restored_legacy_npc.global_spatial_position, None);

    let mut corpse = Corpse {
        id: 202,
        ..Default::default()
    };
    assert!(corpse.set_global_spatial_position(Some(position)));
    let serialized_corpse = serde_json::to_value(&corpse).expect("corpse should serialize");
    let restored_corpse: Corpse =
        serde_json::from_value(serialized_corpse.clone()).expect("corpse should deserialize");
    assert_eq!(restored_corpse.global_spatial_position, Some(position));

    let mut legacy_corpse = serialized_corpse;
    legacy_corpse
        .as_object_mut()
        .expect("corpse should serialize as an object")
        .remove("global_spatial_position");
    let restored_legacy_corpse: Corpse =
        serde_json::from_value(legacy_corpse).expect("legacy corpse should remain readable");
    assert_eq!(restored_legacy_corpse.global_spatial_position, None);

    assert!(npc.set_global_spatial_position(None));
    assert!(corpse.set_global_spatial_position(None));

    let mut character = Character::new(303, "Ash".into(), "Wanderer".into(), 7);
    assert!(character.set_global_spatial_position(Some(position)));
    assert!(!character.set_global_spatial_position(Some(position)));
    let serialized_character =
        serde_json::to_value(&character).expect("character should serialize");
    let restored_character: Character =
        serde_json::from_value(serialized_character.clone()).expect("character should deserialize");
    assert_eq!(restored_character.global_spatial_position, Some(position));

    let mut legacy_character = serialized_character;
    legacy_character
        .as_object_mut()
        .expect("character should serialize as an object")
        .remove("global_spatial_position");
    let restored_legacy_character: Character =
        serde_json::from_value(legacy_character).expect("legacy character should remain readable");
    assert_eq!(restored_legacy_character.global_spatial_position, None);
}

fn infrastructure_test_world() -> World {
    let mut world = World::new("Infrastructure", WorldMode::New);
    world.regions.push(Region {
        id: 2,
        name: "Region".into(),
        description: String::new(),
        location_ids: vec![3, 4],
        coordinate: None,
    });
    for (id, name) in [(3, "Start"), (4, "End")] {
        world.locations.push(Location {
            id,
            name: name.into(),
            description: String::new(),
            region_id: 2,
            dangerous: false,
            corpse_ids: Vec::new(),
            exits: Vec::new(),
            spatial_layout: None,
            spatial_environment: None,
        });
    }
    assert!(world.add_route(WorldRoute::new(
        "route.infrastructure.test",
        3,
        4,
        RouteDirection::Bidirectional,
    )));
    world
}

#[test]
fn unowned_built_operational_public_infrastructure_is_available() {
    let mut world = infrastructure_test_world();
    let record = RouteInfrastructureRecord {
        id: "infrastructure.road.test".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: None,
        kind: InfrastructureKind::Road,
        construction: InfrastructureConstruction::Built,
        condition: InfrastructureCondition::Operational,
        owner: None,
        access: InfrastructureAccess::Public,
    };

    assert!(record.is_available());
    assert_eq!(record.unavailable_reason(), None);
    assert!(world.add_route_infrastructure(record));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        None
    );
    assert_eq!(
        world
            .infrastructure_by_id("infrastructure.road.test")
            .and_then(|record| record.owner.as_ref()),
        None
    );
}

#[test]
fn infrastructure_condition_and_access_control_route_availability() {
    let mut world = infrastructure_test_world();
    let mut record = RouteInfrastructureRecord {
        id: "infrastructure.trail.test".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: None,
        kind: InfrastructureKind::Trail,
        construction: InfrastructureConstruction::Natural,
        condition: InfrastructureCondition::Degraded,
        owner: Some(InfrastructureOwner {
            kind: InfrastructureOwnerKind::Faction,
            id: "faction.ash-wardens".into(),
        }),
        access: InfrastructureAccess::Public,
    };
    assert!(world.add_route_infrastructure(record.clone()));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        None,
        "degraded infrastructure remains usable"
    );

    record.condition = InfrastructureCondition::Closed;
    assert!(world.remove_route_infrastructure(&record.id));
    assert!(world.add_route_infrastructure(record.clone()));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This infrastructure is currently closed.")
    );

    record.condition = InfrastructureCondition::Operational;
    record.access = InfrastructureAccess::PermissionRequired;
    assert!(world.remove_route_infrastructure(&record.id));
    assert!(world.add_route_infrastructure(record.clone()));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This infrastructure requires permission to use.")
    );

    record.access = InfrastructureAccess::Private;
    assert!(world.remove_route_infrastructure(&record.id));
    assert!(world.add_route_infrastructure(record.clone()));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This infrastructure is private.")
    );

    record.access = InfrastructureAccess::Public;
    record.construction = InfrastructureConstruction::UnderConstruction;
    assert!(world.remove_route_infrastructure(&record.id));
    assert!(world.add_route_infrastructure(record));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This infrastructure is not finished yet.")
    );
}

#[test]
fn bridge_crossing_requires_a_built_available_infrastructure_record() {
    use crate::geography::river_geometry::{RiverBankIntersection, RiverPosition};
    use crate::geography::routes::{
        RouteCrossing, RouteCrossingKind, RouteGeography, RouteInfrastructure, RoutePlanningStatus,
        RouteProfile,
    };
    use crate::geography::MacroCoordinate;

    let mut world = infrastructure_test_world();
    world.routes[0].geography = Some(RouteGeography {
        status: RoutePlanningStatus::Planned,
        profile: RouteProfile::RiverCrossing,
        path: Vec::new(),
        crossings: vec![RouteCrossing {
            coordinate: MacroCoordinate::new(32, 64),
            kind: RouteCrossingKind::River,
            infrastructure: RouteInfrastructure::Bridge,
            river_id: None,
            river_width: None,
            river_flow_direction: None,
            river_banks: Some(RiverBankIntersection {
                entry: RiverPosition { x_q16: 0, y_q16: 0 },
                exit: RiverPosition {
                    x_q16: 65_536,
                    y_q16: 0,
                },
            }),
            lake_id: None,
            lake_banks: None,
        }],
        total_cost: 0,
    });

    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This route requires a constructed bridge.")
    );

    let mut record = RouteInfrastructureRecord {
        id: "infrastructure.bridge.test".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: Some(0),
        kind: InfrastructureKind::Bridge,
        construction: InfrastructureConstruction::Natural,
        condition: InfrastructureCondition::Operational,
        owner: None,
        access: InfrastructureAccess::Public,
    };
    assert!(world.add_route_infrastructure(record.clone()));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This infrastructure has not been constructed.")
    );

    assert!(world.remove_route_infrastructure(&record.id));
    record.construction = InfrastructureConstruction::Built;
    assert!(world.add_route_infrastructure(record));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        None
    );

    world.route_infrastructure[0].condition = InfrastructureCondition::Destroyed;
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This infrastructure has been destroyed.")
    );
}

#[test]
fn verified_natural_fords_do_not_require_owned_or_built_infrastructure() {
    use crate::geography::river_geometry::{RiverBankIntersection, RiverPosition};
    use crate::geography::routes::{
        RouteCrossing, RouteCrossingKind, RouteGeography, RouteInfrastructure, RoutePlanningStatus,
        RouteProfile,
    };
    use crate::geography::MacroCoordinate;

    let mut world = infrastructure_test_world();
    world.routes[0].geography = Some(RouteGeography {
        status: RoutePlanningStatus::Planned,
        profile: RouteProfile::RiverCrossing,
        path: Vec::new(),
        crossings: vec![RouteCrossing {
            coordinate: MacroCoordinate::new(32, 64),
            kind: RouteCrossingKind::River,
            infrastructure: RouteInfrastructure::Ford,
            river_id: None,
            river_width: None,
            river_flow_direction: None,
            river_banks: Some(RiverBankIntersection {
                entry: RiverPosition { x_q16: 0, y_q16: 0 },
                exit: RiverPosition {
                    x_q16: 65_536,
                    y_q16: 0,
                },
            }),
            lake_id: None,
            lake_banks: None,
        }],
        total_cost: 0,
    });

    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        None
    );
    assert!(world.add_route_infrastructure(RouteInfrastructureRecord {
        id: "infrastructure.ford.test".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: Some(0),
        kind: InfrastructureKind::Ford,
        construction: InfrastructureConstruction::Natural,
        condition: InfrastructureCondition::Operational,
        owner: None,
        access: InfrastructureAccess::Public,
    }));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        None
    );
}

#[test]
fn lake_route_requires_an_explicit_operational_ferry_service() {
    use crate::geography::river_geometry::{RiverPosition, RIVER_POSITION_SCALE};
    use crate::geography::routes::{
        LakeBankIntersection, RouteCrossing, RouteCrossingKind, RouteGeography,
        RouteInfrastructure, RoutePlanningStatus, RouteProfile,
    };
    use crate::geography::MacroCoordinate;

    let mut world = infrastructure_test_world();
    world.routes[0].geography = Some(RouteGeography {
        status: RoutePlanningStatus::Planned,
        profile: RouteProfile::WaterCrossing,
        path: Vec::new(),
        crossings: vec![RouteCrossing {
            coordinate: MacroCoordinate::new(32, 64),
            kind: RouteCrossingKind::Lake,
            infrastructure: RouteInfrastructure::Ferry,
            river_id: None,
            river_width: None,
            river_flow_direction: None,
            river_banks: None,
            lake_id: Some("lake.infrastructure.test".into()),
            lake_banks: Some(LakeBankIntersection {
                entry: RiverPosition {
                    x_q16: 32 * RIVER_POSITION_SCALE,
                    y_q16: 63 * RIVER_POSITION_SCALE,
                },
                exit: RiverPosition {
                    x_q16: 32 * RIVER_POSITION_SCALE,
                    y_q16: 65 * RIVER_POSITION_SCALE,
                },
            }),
        }],
        total_cost: 0,
    });

    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        Some("This route requires a constructed ferry service.")
    );
    assert!(world.add_route_infrastructure(RouteInfrastructureRecord {
        id: "infrastructure.ferry.test".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: Some(0),
        kind: InfrastructureKind::Ferry,
        construction: InfrastructureConstruction::Built,
        condition: InfrastructureCondition::Operational,
        owner: None,
        access: InfrastructureAccess::Public,
    }));
    assert_eq!(
        world.route_travel_block_reason("route.infrastructure.test"),
        None
    );
}

#[test]
fn infrastructure_records_round_trip_and_default_empty_for_older_world_saves() {
    let mut world = infrastructure_test_world();
    world.add_route_infrastructure(RouteInfrastructureRecord {
        id: "infrastructure.trail.legacy".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: None,
        kind: InfrastructureKind::Trail,
        construction: InfrastructureConstruction::Natural,
        condition: InfrastructureCondition::Operational,
        owner: None,
        access: InfrastructureAccess::Public,
    });
    let encoded = serde_json::to_value(&world).unwrap();
    let restored: World = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(restored.route_infrastructure, world.route_infrastructure);

    let mut legacy = encoded;
    legacy
        .as_object_mut()
        .unwrap()
        .remove("route_infrastructure");
    let restored: World = serde_json::from_value(legacy)
        .expect("older world saves must default to no explicit infrastructure records");
    assert!(restored.route_infrastructure.is_empty());
}

#[test]
fn removing_a_route_also_removes_its_infrastructure_records() {
    let mut world = infrastructure_test_world();
    assert!(world.add_route_infrastructure(RouteInfrastructureRecord {
        id: "infrastructure.trail.removed".into(),
        route_id: "route.infrastructure.test".into(),
        crossing_index: None,
        kind: InfrastructureKind::Trail,
        construction: InfrastructureConstruction::Natural,
        condition: InfrastructureCondition::Operational,
        owner: None,
        access: InfrastructureAccess::Public,
    }));

    assert!(world.remove_route("route.infrastructure.test"));
    assert!(world.route_infrastructure.is_empty());
}

#[test]
fn world_history_is_bounded_to_recent_entries() {
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );
    for turn in 0..550 {
        state.world.record_history(turn, format!("entry {turn}"));
    }
    assert_eq!(state.world.history.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(state.world.history.first().unwrap().text, "entry 50");
    assert_eq!(state.world.history.last().unwrap().text, "entry 549");
}

#[test]
fn new_worlds_record_generation_metadata() {
    let state = create_new_state(
        "Test World",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );

    let generation = state
        .world
        .generation
        .expect("new worlds should record generation metadata");
    assert_eq!(generation.region_count, 3);
    assert_eq!(generation.location_count, 12);
    assert_eq!(generation.extra_edges, 8);
    assert_eq!(
        generation.geography_ruleset_version,
        crate::geography::GEOGRAPHY_RULESET_VERSION
    );
    assert!(state
        .world
        .regions
        .iter()
        .all(|region| region.coordinate.is_some()));
    let expected_location_count = generation.location_count.max(state.world.locations.len());
    assert_eq!(state.world.locations.len(), expected_location_count);
    assert_eq!(
        state
            .world
            .location_by_name("Ashen Gate")
            .map(|location| location.id),
        Some(state.character.location_id)
    );
}

#[test]
fn inherited_world_preserves_event_cooldowns() {
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );
    state.character.turn = 9;
    state.world.event_cooldowns.push(EventCooldown {
        event_id: "travel.ruined-road".to_string(),
        ready_at_turn: 14,
    });
    state
        .world
        .record_history(9, "A life ended here.".to_string());

    let inherited = create_inherited_state(
        &state,
        "Second Warden".to_string(),
        "Ash Walker".to_string(),
    );

    assert!(matches!(inherited.world.mode, WorldMode::Inherited));
    assert_eq!(inherited.world.event_cooldowns, state.world.event_cooldowns);
    assert_eq!(inherited.world.event_cooldowns[0].ready_at_turn, 14);
    assert_eq!(inherited.world.generation, state.world.generation);
}

#[test]
fn inherited_world_keeps_spatial_maps_but_resets_character_session() {
    let mut state = create_new_state(
        "Spatial Inheritance",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );
    let mut map = crate::spatial::generate_local_map(
        91,
        "location.old_shrine",
        crate::spatial::LocalMapConfig::default(),
    );
    map.mark_tile_discovered(map.entry);
    map.points_of_interest[0].discovered = true;
    map.points_of_interest[0].interacted = true;
    state
        .character
        .record_evidence(map.points_of_interest[0].id.clone());
    state.character.record_evidence("evidence.previous_life");
    state.character.record_conclusion("deduction.previous_life");
    state.character.tracked_quest_id = Some(701);
    map.set_terrain(map.entry, crate::spatial::Terrain::Rubble);
    state.world.spatial_areas.push(crate::spatial::SpatialArea::from(map.clone()));
    state.character.exploration_session = Some(crate::spatial::ExplorationSession {
        location_id: map.location_id.clone(),
        area_id: crate::spatial::SpatialArea::default_id_for_location_key(&map.location_id),
        position: map.entry,
    });
    state.character.exploration_position = Some(ExplorationPosition {
        x: f32::from(map.entry.x) + 0.7,
        y: f32::from(map.entry.y) + 0.2,
    });

    let inherited = create_inherited_state(
        &state,
        "Second Warden".to_string(),
        "Ash Walker".to_string(),
    );

    assert_eq!(inherited.world.spatial_areas[0].geometry, map.clone());
    assert!(inherited.world.spatial_areas[0].is_tile_discovered(map.entry));
    assert!(inherited.world.spatial_areas[0].points_of_interest[0].interacted);
    assert!(
        inherited.character.known_evidence_ids.is_empty(),
        "new characters must not inherit the previous life’s individual knowledge"
    );
    assert!(inherited.character.known_conclusion_ids.is_empty());
    assert_eq!(inherited.character.tracked_quest_id, None);
    assert_eq!(
        inherited.world.spatial_areas[0].terrain_at(map.entry),
        Some(crate::spatial::Terrain::Rubble)
    );
    assert!(inherited.character.exploration_session.is_none());
    assert!(inherited.character.exploration_position.is_none());
}

#[test]
fn character_evidence_defaults_empty_for_old_saves() {
    let mut state = create_new_state(
        "Legacy Character",
        WorldMode::New,
        "First Warden".into(),
        "Ash Walker".into(),
    );
    state.character.record_evidence("evidence.known");
    state.character.record_conclusion("deduction.known");
    let serialized = serde_json::to_value(&state.character).unwrap();
    let restored: Character = serde_json::from_value(serialized.clone())
        .expect("current character evidence should survive save serialization");
    assert_eq!(restored.known_evidence_ids, vec!["evidence.known"]);
    assert_eq!(restored.known_conclusion_ids, vec!["deduction.known"]);

    let mut legacy = serialized;
    legacy.as_object_mut().unwrap().remove("known_evidence_ids");
    legacy
        .as_object_mut()
        .unwrap()
        .remove("known_conclusion_ids");
    let restored: Character = serde_json::from_value(legacy)
        .expect("older characters deserialize without evidence knowledge");
    assert!(restored.known_evidence_ids.is_empty());
    assert!(restored.known_conclusion_ids.is_empty());
}

#[test]
fn tracked_quest_defaults_to_none_and_round_trips_without_breaking_old_saves() {
    let mut state = create_new_state(
        "Quest Tracking Save",
        WorldMode::New,
        "First Warden".into(),
        "Ash Walker".into(),
    );
    assert_eq!(state.character.tracked_quest_id, None);
    state.character.tracked_quest_id = Some(704);
    let serialized = serde_json::to_value(&state.character).unwrap();
    let restored: Character = serde_json::from_value(serialized.clone())
        .expect("tracked quest should survive character serialization");
    assert_eq!(restored.tracked_quest_id, Some(704));

    let mut legacy = serialized;
    legacy.as_object_mut().unwrap().remove("tracked_quest_id");
    let restored: Character = serde_json::from_value(legacy)
        .expect("older characters deserialize without quest tracking");
    assert_eq!(restored.tracked_quest_id, None);
}

#[test]
fn deduction_quest_objectives_round_trip_and_have_a_distinct_label() {
    let objective = QuestObjective::record_deduction("deduction.test.prepared", "Prepared Chamber");
    assert_eq!(objective.kind, QuestObjectiveKind::RecordDeduction);
    assert_eq!(objective.target, "deduction.test.prepared");
    assert_eq!(objective.display_label(), "Conclude Prepared Chamber");

    let serialized = serde_json::to_value(&objective).unwrap();
    let restored: QuestObjective =
        serde_json::from_value(serialized).expect("deduction objective should round-trip");
    assert_eq!(restored.kind, QuestObjectiveKind::RecordDeduction);
    assert_eq!(restored.display_label(), "Conclude Prepared Chamber");
}

#[test]
fn objective_defaults_are_safe_for_old_saves() {
    let json = r#"{
        "kind": "acquire_item",
        "target": "Old Token"
    }"#;
    let objective: QuestObjective =
        serde_json::from_str(json).expect("legacy objective should load");
    assert_eq!(objective.required, 1);
    assert_eq!(objective.progress, 0);
    assert!(!objective.completed);
    assert!(objective.target_label.is_none());

    let evidence = QuestObjective::discover_evidence("evidence.altar", "Black Altar");
    let serialized = serde_json::to_value(&evidence).expect("evidence objective should serialize");
    let restored: QuestObjective =
        serde_json::from_value(serialized).expect("evidence objective should deserialize");
    assert_eq!(restored.kind, QuestObjectiveKind::DiscoverEvidence);
    assert_eq!(restored.target, "evidence.altar");
    assert_eq!(restored.target_label.as_deref(), Some("Black Altar"));
}

#[test]
fn character_appearance_is_persisted_and_inherited() {
    let mut state = create_new_state(
        "Appearance Test",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );
    state.character.appearance_parts = vec!["face.custom".to_string(), "hair.custom".to_string()];

    let inherited = create_inherited_state(
        &state,
        "Second Warden".to_string(),
        "Ash Walker".to_string(),
    );
    assert_eq!(
        inherited.character.appearance_parts,
        state.character.appearance_parts
    );

    let mut legacy = serde_json::to_value(&state.character).expect("character should serialize");
    legacy
        .as_object_mut()
        .expect("character should serialize as an object")
        .remove("appearance_parts");
    let legacy: Character = serde_json::from_value(legacy)
        .expect("legacy character should load without appearance data");
    assert!(legacy.appearance_parts.is_empty());
    assert!(legacy.known_evidence_ids.is_empty());
}

#[test]
fn world_routes_canonicalize_endpoint_order_and_reverse_direction() {
    let route = WorldRoute::new("route.test.descending", 22, 11, RouteDirection::AtoB);

    assert_eq!(route.location_a_id, 11);
    assert_eq!(route.location_b_id, 22);
    assert_eq!(route.direction, RouteDirection::BtoA);
    assert!(route.allows_travel(22, 11));
    assert!(!route.allows_travel(11, 22));
    assert!(!route.allows_travel(11, 33));
}

#[test]
fn legacy_route_migration_preserves_missing_directions_and_is_idempotent() {
    let mut world = World::new("Legacy Route Migration", WorldMode::New);
    world.locations = vec![
        Location {
            id: 10,
            name: "First".into(),
            description: String::new(),
            region_id: 1,
            dangerous: false,
            corpse_ids: Vec::new(),
            exits: Vec::new(),
            spatial_layout: None,
            spatial_environment: None,
        },
        Location {
            id: 20,
            name: "Second".into(),
            description: String::new(),
            region_id: 1,
            dangerous: false,
            corpse_ids: Vec::new(),
            exits: Vec::new(),
            spatial_layout: None,
            spatial_environment: None,
        },
    ];
    assert!(world.add_route(WorldRoute::new(
        "route.content.forward",
        10,
        20,
        RouteDirection::AtoB,
    )));
    world.location_by_id_mut(20).unwrap().exits.push(10);
    let expected_next_id = world.next_id;

    world.migrate_legacy_exits();

    let compatibility_route = world
        .route_by_id("route.compat.legacy.10.20")
        .expect("the missing legacy direction should receive a compatibility route");
    assert_eq!(compatibility_route.direction, RouteDirection::BtoA);
    assert!(world.can_travel_between(10, 20));
    assert!(world.can_travel_between(20, 10));
    assert_eq!(world.next_id, expected_next_id);
    let migrated_routes = world.routes.clone();

    world.migrate_legacy_exits();

    assert_eq!(world.routes, migrated_routes);
    assert_eq!(world.next_id, expected_next_id);
}

#[test]
fn parallel_world_routes_keep_distinct_identity_and_update_the_derived_exit_cache() {
    let mut state = create_new_state(
        "Parallel Routes",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );
    state.world.routes.clear();
    state.world.rebuild_location_exit_cache();
    let source_id = state.character.location_id;
    let source = state.world.location_by_id(source_id).unwrap().clone();
    let destination_id = state.world.allocate_id();
    state.world.locations.push(Location {
        id: destination_id,
        name: "Route Test Destination".into(),
        description: "A place joined by two distinct routes.".into(),
        region_id: source.region_id,
        dangerous: false,
        corpse_ids: Vec::new(),
        exits: Vec::new(),
        spatial_layout: None,
        spatial_environment: None,
    });

    assert!(state.world.add_route(WorldRoute::new(
        "route.test.trail",
        source_id,
        destination_id,
        RouteDirection::AtoB,
    )));
    assert!(state.world.add_route(WorldRoute::new(
        "route.test.bridge",
        source_id,
        destination_id,
        RouteDirection::Bidirectional,
    )));
    assert_eq!(state.world.routes.len(), 2);
    assert!(state.world.can_travel_between(source_id, destination_id));
    assert!(state.world.can_travel_between(destination_id, source_id));
    assert_eq!(
        state.world.location_by_id(source_id).unwrap().exits,
        vec![destination_id]
    );

    assert!(state.world.remove_route("route.test.bridge"));
    assert_eq!(state.world.routes.len(), 1);
    assert!(state.world.can_travel_between(source_id, destination_id));
    assert!(!state.world.can_travel_between(destination_id, source_id));

    assert!(state.world.remove_route("route.test.trail"));
    assert!(state.world.routes.is_empty());
    assert!(state
        .world
        .location_by_id(source_id)
        .unwrap()
        .exits
        .is_empty());
}

#[test]
fn waterbody_modifications_are_generic_deterministic_and_idempotent() {
    let mut world = World::new("Waterbody State", WorldMode::New);
    assert!(world.set_waterbody_property("lake.12.34.abcd", "name", "Mirror Lake"));
    assert!(world.set_waterbody_property("lake.12.34.abcd", "water_level", "0.42"));
    assert!(world.set_waterbody_property("lake.2.3.ef01", "discovered", "true"));
    assert!(!world.set_waterbody_property("lake.12.34.abcd", "name", "Mirror Lake"));
    assert!(!world.set_waterbody_property("", "name", "Invalid"));
    assert!(!world.set_waterbody_property("lake.12.34.abcd", "", "Invalid"));

    assert_eq!(
        world.waterbody_modifications[0].waterbody_id,
        "lake.12.34.abcd"
    );
    assert_eq!(
        world
            .waterbody_modification("lake.12.34.abcd")
            .unwrap()
            .properties["name"],
        "Mirror Lake"
    );

    let serialized = serde_json::to_value(&world).unwrap();
    let restored: World = serde_json::from_value(serialized.clone()).unwrap();
    assert_eq!(
        restored.waterbody_modifications,
        world.waterbody_modifications
    );

    let mut legacy = serialized;
    legacy
        .as_object_mut()
        .unwrap()
        .remove("waterbody_modifications");
    let restored: World = serde_json::from_value(legacy)
        .expect("worlds saved before waterbody changes should still load");
    assert!(restored.waterbody_modifications.is_empty());
}

#[test]
fn surface_vertex_modifications_are_sparse_sorted_and_idempotent() {
    let mut world = World::new("Surface Changes", WorldMode::New);

    assert!(world.set_surface_vertex_elevation_delta(2_000, -1_000, 750));
    assert!(world.set_surface_vertex_elevation_delta(-1_000, 3_000, -1_250));
    assert!(world.set_surface_vertex_elevation_delta(2_000, -1_000, 1_000));
    assert_eq!(world.surface_vertex_modification_revision(), 3);
    assert!(!world.set_surface_vertex_elevation_delta(2_000, -1_000, 1_000));
    assert!(!world.set_surface_vertex_elevation_delta(2_500, -1_000, 500));
    assert!(!world.set_surface_vertex_elevation_delta(2_000, -1_500, 500));

    assert_eq!(
        world.surface_vertex_elevation_delta(2_000, -1_000),
        Some(1_000)
    );
    assert_eq!(world.surface_vertex_elevation_delta(2_500, -1_000), None);
    assert_eq!(
        world
            .surface_vertex_modifications()
            .iter()
            .map(|record| (record.x_mm, record.z_mm))
            .collect::<Vec<_>>(),
        vec![(-1_000, 3_000), (2_000, -1_000)]
    );

    assert!(world.set_surface_vertex_elevation_delta(2_000, -1_000, 0));
    assert_eq!(world.surface_vertex_elevation_delta(2_000, -1_000), None);
    assert!(!world.set_surface_vertex_elevation_delta(2_000, -1_000, 0));
}

#[test]
fn surface_vertex_modifications_round_trip_and_default_for_older_worlds() {
    let mut world = World::new("Legacy Surface", WorldMode::New);
    world.set_surface_vertex_elevation_delta(-16_000, 32_000, -2_500);
    world.set_surface_vertex_elevation_delta(48_000, -64_000, 5_000);

    let serialized = serde_json::to_value(&world).expect("world should serialize");
    let restored: World = serde_json::from_value(serialized.clone())
        .expect("surface modifications should deserialize");
    assert_eq!(
        restored.surface_vertex_modifications(),
        world.surface_vertex_modifications()
    );

    let mut legacy = serialized;
    legacy
        .as_object_mut()
        .unwrap()
        .remove("surface_vertex_modifications");
    let restored_legacy: World = serde_json::from_value(legacy)
        .expect("older worlds should default to no surface vertex modifications");
    assert!(restored_legacy.surface_vertex_modifications().is_empty());
}

#[test]
fn surface_vertex_modification_normalization_removes_invalid_and_deduplicates() {
    let mut world = World::new("Normalize Surface Changes", WorldMode::New);
    let mut encoded = serde_json::to_value(&world).expect("world should serialize");
    encoded["surface_vertex_modifications"] = serde_json::json!([
        {"x_mm": 2_000, "z_mm": 3_000, "elevation_delta_mm": 250},
        {"x_mm": 2_000, "z_mm": 3_000, "elevation_delta_mm": 750},
        {"x_mm": 2_500, "z_mm": 3_000, "elevation_delta_mm": 500},
        {"x_mm": 4_000, "z_mm": 5_000, "elevation_delta_mm": 0}
    ]);
    world =
        serde_json::from_value(encoded).expect("world with serialized modifications should load");
    world.normalize_surface_vertex_modifications();

    assert_eq!(world.surface_vertex_modifications().len(), 1);
    assert_eq!(
        world.surface_vertex_elevation_delta(2_000, 3_000),
        Some(750),
        "the last duplicate record should win deterministically"
    );
}
