use super::*;
use crate::model::{
    Location, Quest, QuestObjective, QuestObjectiveKind, Region, RouteDirection, WorldMode,
    WorldRoute,
};
use crate::spatial::{GridPosition, LocalMap, Terrain};

fn test_state() -> GameState {
    let mut state = crate::model::create_new_state(
        "World Map Test",
        WorldMode::New,
        "Tester".to_string(),
        "Wanderer".to_string(),
    );
    state.world.routes.clear();
    state.world.discovered_route_ids.clear();
    state.world.surveyed_region_ids.clear();
    state.world.regions = vec![Region {
        id: 1,
        name: "Ashen Vale".to_string(),
        description: "A valley of old roads.".to_string(),
        location_ids: vec![10, 11, 12, 13, 14],
        coordinate: None,
    }];
    state.world.locations = vec![
        location(10, "Crossroads"),
        location(11, "Old Shrine"),
        location(12, "Cinder Hamlet"),
        location(13, "Sunken Watch"),
        location(14, "Far Ruin"),
    ];
    state.world.routes = vec![
        WorldRoute::new(
            "route.compat.legacy.10.11",
            10,
            11,
            RouteDirection::Bidirectional,
        ),
        WorldRoute::new(
            "route.compat.legacy.10.12",
            10,
            12,
            RouteDirection::Bidirectional,
        ),
        WorldRoute::new(
            "route.compat.legacy.11.13",
            11,
            13,
            RouteDirection::Bidirectional,
        ),
    ];
    state.world.rebuild_location_exit_cache();
    state.world.spatial_areas.clear();
    state.character.location_id = 10;
    state
}

fn location(id: u64, name: &str) -> Location {
    Location {
        id,
        name: name.to_string(),
        description: format!("A place called {name}."),
        region_id: 1,
        dangerous: id == 13,
        corpse_ids: Vec::new(),
        exits: Vec::new(),
        spatial_layout: None,
        spatial_environment: None,
    }
}

fn explored_map(location_id: u64) -> LocalMap {
    LocalMap {
        location_id: format!("location.{location_id}"),
        generator_version: 1,
        layout_id: None,
        seed: 0,
        width: 8,
        height: 8,
        terrain: vec![Terrain::Floor; 64],
        entry: GridPosition { x: 1, y: 1 },
        points_of_interest: Vec::new(),
        rooms: Vec::new(),
        doors: Vec::new(),
        exits: Vec::new(),
        discovered_tiles: Vec::new(),
        terrain_changes: Vec::new(),
        props: Vec::new(),
        interactables: Vec::new(),
        encounters: Vec::new(),
    }
}

#[test]
fn tracked_quest_destination_is_included_among_known_location_labels() {
    let mut state = test_state();
    let mut quest = Quest::new(
        701,
        "quest.multi_step",
        "A Three-Step Journey",
        "Follow the trail",
        14,
        0,
        0,
        "",
        "",
    );
    quest.offered = true;
    let mut completed = QuestObjective::new(QuestObjectiveKind::VisitLocation, "Crossroads", 1);
    completed.progress = 1;
    completed.completed = true;
    quest.objectives = vec![
        completed,
        QuestObjective::new(QuestObjectiveKind::VisitLocation, "Far Ruin", 1),
        QuestObjective::new(QuestObjectiveKind::VisitLocation, "Old Shrine", 1),
    ];
    state.quests.push(quest);
    state.character.tracked_quest_id = Some(701);

    let view = build_view(&state);

    assert!(view.nodes.iter().any(|node| node.location.id == 14));
    assert!(!view.nodes.iter().any(|node| node.location.id == 11));
    assert!(view
        .routes
        .iter()
        .all(|route| route.from_id != 14 && route.to_id != 14));
}

#[test]
fn tracked_evidence_objective_resolves_to_its_known_location() {
    let mut state = test_state();
    state.campaign_content = Some(crate::content::load_campaign_content());
    let mut quest = Quest::new(
        702,
        "quest.evidence",
        "Read the Signs",
        "Follow the clues",
        12,
        0,
        0,
        "",
        "",
    );
    quest.offered = true;
    quest.objectives = vec![QuestObjective::discover_evidence(
        "poi.old_shrine.black_altar",
        "Black Altar",
    )];
    state.quests.push(quest);
    state.character.tracked_quest_id = Some(702);

    let view = build_view(&state);

    assert!(view.nodes.iter().any(|node| node.location.id == 11));
    assert!(!view.nodes.iter().any(|node| node.location.id == 12));
}

#[test]
fn untracked_quests_do_not_reveal_an_unknown_location() {
    let mut state = test_state();
    let mut quest = Quest::new(
        704,
        "quest.untracked",
        "Untracked",
        "No marker",
        14,
        0,
        0,
        "",
        "",
    );
    quest.offered = true;
    quest.objectives = vec![QuestObjective::new(
        QuestObjectiveKind::VisitLocation,
        "Far Ruin",
        1,
    )];
    state.quests.push(quest);

    let view = build_view(&state);

    assert!(!view.nodes.iter().any(|node| node.location.id == 14));
}

#[test]
fn unresolved_tracked_objectives_do_not_guess_a_destination() {
    let mut state = test_state();
    let mut quest = Quest::new(
        703,
        "quest.unknown_evidence",
        "Unknown Trail",
        "No authored destination",
        11,
        0,
        0,
        "",
        "",
    );
    quest.offered = true;
    quest.objectives = vec![QuestObjective::discover_evidence(
        "poi.not_in_campaign",
        "Unknown Clue",
    )];
    state.quests.push(quest);
    state.character.tracked_quest_id = Some(703);

    let view = build_view(&state);

    assert!(!view.nodes.iter().any(|node| node.location.id == 11));
}

#[test]
fn undiscovered_routes_and_locations_are_absent_from_the_map_view() {
    let state = test_state();

    let view = build_view(&state);

    assert_eq!(
        view.nodes
            .iter()
            .map(|node| node.location.id)
            .collect::<Vec<_>>(),
        vec![10]
    );
    assert!(view.routes.is_empty());
}

#[test]
fn discovering_a_local_passage_reveals_its_route_and_known_endpoint() {
    let mut state = test_state();
    let mut map = explored_map(10);
    let exit_position = GridPosition { x: 6, y: 6 };
    map.exits.push(crate::spatial::MapExit {
        id: "exit.to.shrine".into(),
        route_id: Some("route.compat.legacy.10.11".into()),
        route_profile: None,
        frontier: None,
        cave_target: None,
        position: exit_position,
        target_location_id: 11,
    });
    assert!(!map.is_tile_discovered(exit_position));
    state
        .world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(map.clone()));

    let hidden = build_view(&state);
    assert_eq!(
        hidden
            .nodes
            .iter()
            .map(|node| node.location.id)
            .collect::<Vec<_>>(),
        vec![10]
    );

    map.mark_tile_discovered(exit_position);
    state.world.spatial_areas[0].geometry = map;
    let revealed = build_view(&state);
    assert_eq!(
        revealed
            .nodes
            .iter()
            .map(|node| node.location.id)
            .collect::<Vec<_>>(),
        vec![10, 11]
    );
    assert_eq!(revealed.routes.len(), 1);
    assert_eq!(
        (revealed.routes[0].from_id, revealed.routes[0].to_id),
        (10, 11)
    );
}

#[test]
fn discovered_routes_reveal_their_endpoints_but_not_the_next_unknown_place() {
    let mut state = test_state();
    state
        .world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(explored_map(11)));
    state.world.discovered_route_ids = vec![
        "route.compat.legacy.10.11".into(),
        "route.compat.legacy.11.13".into(),
    ];

    let view = build_view(&state);
    let ids = view
        .nodes
        .iter()
        .map(|node| node.location.id)
        .collect::<Vec<_>>();

    assert_eq!(ids, vec![10, 11, 13]);
    assert!(!ids.contains(&14));
    assert_eq!(view.routes.len(), 2);
}

#[test]
fn map_routes_preserve_stable_identity_and_endpoint_order() {
    let mut state = test_state();
    state
        .world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(explored_map(11)));
    state.world.discovered_route_ids = vec![
        "route.compat.legacy.10.11".into(),
        "route.compat.legacy.10.12".into(),
        "route.compat.legacy.11.13".into(),
    ];

    let view = build_view(&state);
    let mut routes = view
        .routes
        .iter()
        .map(|route| (route.from_id, route.to_id, route.id.as_str()))
        .collect::<Vec<_>>();
    routes.sort_unstable();

    assert_eq!(
        routes,
        vec![
            (10, 11, "route.compat.legacy.10.11"),
            (10, 12, "route.compat.legacy.10.12"),
            (11, 13, "route.compat.legacy.11.13"),
        ]
    );
}

#[test]
fn discovered_one_way_routes_remain_visible_as_known_connections() {
    let mut state = test_state();
    state.world.remove_routes_between(11, 13);
    assert!(state.world.add_route(WorldRoute::new(
        "route.test.one_way",
        11,
        13,
        RouteDirection::AtoB,
    )));
    state
        .world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(explored_map(11)));
    state.world.mark_route_discovered("route.test.one_way");

    let view = build_view(&state);
    let route = view
        .routes
        .iter()
        .find(|route| route.from_id == 11 && route.to_id == 13)
        .expect("the discovered route should be present");

    assert_eq!(route.id, "route.test.one_way");
}

#[test]
fn tracked_deduction_objective_does_not_guess_a_spatial_destination() {
    let mut state = test_state();
    let mut quest = Quest::new(
        705,
        "quest.deduction",
        "Reach a Conclusion",
        "Record a supported finding",
        11,
        0,
        0,
        "",
        "",
    );
    quest.offered = true;
    quest.objectives = vec![QuestObjective::record_deduction(
        "deduction.old_shrine.prepared_altar",
        "Prepared Altar",
    )];
    state.quests.push(quest);
    state.character.tracked_quest_id = Some(705);

    let view = build_view(&state);

    assert!(!view.nodes.iter().any(|node| node.location.id == 11));
}
