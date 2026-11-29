use super::*;
use crate::content::definitions::{EncounterContent, EncounterSpawnConditions};
use crate::model::{Condition, WorldMode};
use crate::spatial::{
    generate_local_map, EncounterAwareness, EncounterBehaviour, EncounterMovement, GridPosition,
    LocalMapConfig, Terrain,
};

fn open_floor_map() -> LocalMap {
    let mut map = generate_local_map(991, "location.roaming_test", LocalMapConfig::default());
    map.terrain = vec![Terrain::Floor; usize::from(map.width) * usize::from(map.height)];
    map.terrain_changes.clear();
    map.props.clear();
    map.points_of_interest.clear();
    map.interactables.clear();
    map.exits.clear();
    map.rooms.clear();
    map.doors.clear();
    map.encounters.clear();
    map.entry = GridPosition { x: 2, y: 2 };
    map
}

fn add_test_encounter(map: &mut LocalMap) -> String {
    assert!(crate::spatial::ensure_spatial_encounter(
        map,
        "encounter.roaming.test".into(),
        "Test Stalker".into(),
        "A persistent test actor.".into(),
        12,
        2,
        "Test Token".into(),
    ));
    let encounter = map.encounters.last_mut().unwrap();
    encounter.position = GridPosition { x: 10, y: 10 };
    encounter.home_position = Some(encounter.position);
    encounter.id.clone()
}

fn fixture() -> (GameState, Location, LocalMap, String) {
    let state = crate::model::create_new_state(
        "Encounter Spawning Test",
        WorldMode::New,
        "Tester".into(),
        "Wanderer".into(),
    );
    let location = state
        .world
        .location_by_id(state.character.location_id)
        .expect("starting location should exist")
        .clone();
    let content_location_id = state
        .campaign_content
        .as_ref()
        .and_then(|content| {
            content
                .world
                .locations
                .iter()
                .find(|candidate| candidate.name == location.name)
        })
        .expect("starting location should have authored content")
        .id
        .clone();
    let map = generate_local_map(
        731,
        format!("location.{}", location.id),
        LocalMapConfig::default(),
    );
    (state, location, map, content_location_id)
}

fn profile(
    id: &str,
    location_id: &str,
    location_name: &str,
    enemy_name: &str,
    weight: u32,
) -> EncounterContent {
    EncounterContent {
        id: Some(id.into()),
        location_id: Some(location_id.into()),
        quest_id: None,
        spawn_group: None,
        behaviour: None,
        location_name: location_name.into(),
        enemy_name: enemy_name.into(),
        enemy_hp: 20,
        enemy_power: 3,
        trophy_item_name: format!("{enemy_name} trophy"),
        description: format!("{enemy_name} waits in the dark."),
        weight,
        chance_percent: Some(100),
        conditions: Some(EncounterSpawnConditions {
            dangerous: Some(true),
            ..Default::default()
        }),
    }
}

fn replace_location_profiles(
    state: &mut GameState,
    location_name: &str,
    profiles: Vec<EncounterContent>,
) {
    let content = state
        .campaign_content
        .as_mut()
        .expect("test campaign should have content");
    content
        .encounters
        .retain(|existing| existing.location_name != location_name);
    content.encounters.extend(profiles);
    if let Some(location) = state.world.location_by_id_mut(state.character.location_id) {
        location.dangerous = true;
    }
}

#[test]
fn authored_encounters_spawn_without_the_legacy_global_threat_flag() {
    let (mut state, location, mut map, content_location_id) = fixture();
    replace_location_profiles(
        &mut state,
        &location.name,
        vec![profile(
            "spawn.test.marauder",
            &content_location_id,
            &location.name,
            "Ash Marauder",
            4,
        )],
    );
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(!state.threat.active);
    let player_tile = map.entry;
    assert!(ensure_spatial_encounter_on_entry(
        &state,
        &location,
        &mut map,
        Some(player_tile),
    ));
    let encounter = &map.encounters[0];
    assert_eq!(encounter.enemy_name, "Ash Marauder");
    assert_eq!(encounter.max_hp, 20);
    assert_eq!(
        encounter.id,
        format!("location.{}.encounter.spawn.test.marauder", location.id)
    );
}

#[test]
fn materialized_encounters_retain_the_authored_quest_identity() {
    let (mut state, location, mut map, content_location_id) = fixture();
    let mut authored = profile(
        "spawn.test.quest-linked",
        &content_location_id,
        &location.name,
        "Quest Warden",
        1,
    );
    authored.quest_id = Some("quest.test.persistent_link".into());
    replace_location_profiles(&mut state, &location.name, vec![authored]);
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(
        map.encounters[0].quest_id.as_deref(),
        Some("quest.test.persistent_link")
    );
}

#[test]
fn profile_conditions_require_matching_world_time_quests_and_character_state() {
    let (mut state, location, mut map, content_location_id) = fixture();
    let mut conditional = profile(
        "spawn.test.conditional",
        &content_location_id,
        &location.name,
        "Hollow Stalker",
        1,
    );
    conditional.conditions = Some(EncounterSpawnConditions {
        dangerous: Some(true),
        night: Some(true),
        min_day: Some(4),
        max_day: Some(8),
        required_completed_quest_id: Some("quest.test.completed".into()),
        required_condition_name: Some("Wounded".into()),
    });
    replace_location_profiles(&mut state, &location.name, vec![conditional]);
    let location = state.world.location_by_id(location.id).unwrap().clone();

    state.world.day = 3;
    state.world.time_points = 11;
    state
        .world
        .completed_quest_ids
        .push("quest.test.completed".into());
    state
        .character
        .conditions
        .push(Condition::new("Wounded", 3, -1));
    assert!(!ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));

    state.world.day = 4;
    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters[0].enemy_name, "Hollow Stalker");
}

#[test]
fn weighted_selection_is_deterministic_and_materialized_records_are_never_rerolled() {
    let (mut state, location, map, content_location_id) = fixture();
    replace_location_profiles(
        &mut state,
        &location.name,
        vec![
            profile("spawn.test.a", &content_location_id, &location.name, "A", 1),
            profile("spawn.test.b", &content_location_id, &location.name, "B", 7),
        ],
    );
    let location = state.world.location_by_id(location.id).unwrap().clone();
    let mut first = map.clone();
    let mut second = map.clone();

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut first, None
    ));
    assert!(ensure_spatial_encounter_on_entry(
        &state,
        &location,
        &mut second,
        None
    ));
    assert_eq!(first.encounters, second.encounters);
    assert!(["A", "B"].contains(&first.encounters[0].enemy_name.as_str()));

    let original = first.encounters[0].clone();
    first.encounters[0].current_hp = first.encounters[0].current_hp.saturating_sub(5);
    state.world.day += 10;
    state
        .campaign_content
        .as_mut()
        .unwrap()
        .encounters
        .iter_mut()
        .find(|profile| profile.id.as_deref() == Some("spawn.test.a"))
        .unwrap()
        .enemy_name = "Changed".into();
    assert!(!ensure_spatial_encounter_on_entry(
        &state, &location, &mut first, None
    ));
    assert_eq!(first.encounters[0].id, original.id);
    assert_eq!(first.encounters[0].current_hp, original.current_hp - 5);
    assert_ne!(first.encounters[0].enemy_name, "Changed");
}

#[test]
fn independent_spawn_groups_materialize_separately_but_keep_weighted_alternatives() {
    let (mut state, location, mut map, content_location_id) = fixture();
    let pack_a = profile(
        "spawn.test.pack.a",
        &content_location_id,
        &location.name,
        "Ash Hound",
        1,
    );
    let pack_b = profile(
        "spawn.test.pack.b",
        &content_location_id,
        &location.name,
        "Ash Brute",
        4,
    );
    let mut scout_a = profile(
        "spawn.test.scout.a",
        &content_location_id,
        &location.name,
        "Cinder Scout",
        1,
    );
    let mut scout_b = profile(
        "spawn.test.scout.b",
        &content_location_id,
        &location.name,
        "Cinder Lookout",
        2,
    );
    let mut sentinel = profile(
        "spawn.test.sentinel",
        &content_location_id,
        &location.name,
        "Gate Sentinel",
        1,
    );
    scout_a.spawn_group = Some("scouts".into());
    scout_b.spawn_group = Some("scouts".into());
    sentinel.spawn_group = Some("sentinel".into());
    replace_location_profiles(
        &mut state,
        &location.name,
        vec![pack_a, pack_b, scout_a, scout_b, sentinel],
    );
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters.len(), 3);
    assert_eq!(
        map.encounters
            .iter()
            .filter(|encounter| encounter.spawn_group.is_none())
            .count(),
        1,
        "profiles without a group remain weighted alternatives in the default group"
    );
    assert_eq!(
        map.encounters
            .iter()
            .filter(|encounter| encounter.spawn_group.as_deref() == Some("scouts"))
            .count(),
        1,
        "a named group selects only one of its alternatives"
    );
    assert_eq!(
        map.encounters
            .iter()
            .filter(|encounter| encounter.spawn_group.as_deref() == Some("sentinel"))
            .count(),
        1
    );
    assert!(map
        .encounters
        .iter()
        .all(|encounter| encounter.status == crate::spatial::SpatialEncounterStatus::Active));
    let positions = map
        .encounters
        .iter()
        .map(|encounter| encounter.position)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(positions.len(), map.encounters.len());
    assert!(map.validate_encounters().is_ok());

    let snapshot = map.encounters.clone();
    state.world.day += 5;
    assert!(!ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters, snapshot);
}

#[test]
fn a_newly_eligible_spawn_group_can_materialize_without_resetting_existing_records() {
    let (mut state, location, mut map, content_location_id) = fixture();
    state.world.day = 1;
    let initial = profile(
        "spawn.test.initial",
        &content_location_id,
        &location.name,
        "Shrine Guard",
        1,
    );
    let mut later = profile(
        "spawn.test.later",
        &content_location_id,
        &location.name,
        "Returning Stalker",
        1,
    );
    later.spawn_group = Some("later".into());
    later.conditions = Some(EncounterSpawnConditions {
        dangerous: Some(true),
        min_day: Some(2),
        ..Default::default()
    });
    replace_location_profiles(&mut state, &location.name, vec![initial, later]);
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters.len(), 1);
    let initial_record = map.encounters[0].clone();
    map.encounters[0].current_hp = 0;
    map.encounters[0].status = crate::spatial::SpatialEncounterStatus::Defeated;

    state.world.day = 2;
    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters.len(), 2);
    let restored_initial = map
        .encounters
        .iter()
        .find(|encounter| encounter.id == initial_record.id)
        .unwrap();
    assert_eq!(restored_initial.current_hp, 0);
    assert_eq!(
        restored_initial.status,
        crate::spatial::SpatialEncounterStatus::Defeated,
        "a defeated spawn group must remain defeated rather than respawning"
    );
    assert_eq!(restored_initial.enemy_name, initial_record.enemy_name);
    assert!(map
        .encounters
        .iter()
        .any(|encounter| encounter.enemy_name == "Returning Stalker"));
}

#[test]
fn roaming_encounters_apply_only_one_deferred_step_after_long_absence() {
    let (mut state, _, _, _) = fixture();
    let mut map = open_floor_map();
    add_test_encounter(&mut map);
    let original_position = map.encounters[0].position;
    let original_deadline = world_minute(&state.world).saturating_add(2);
    map.encounters[0].behaviour = EncounterBehaviour {
        movement: EncounterMovement::Roaming,
        detection_range: 1,
        roaming_radius: 4,
        action_interval_minutes: 2,
    };
    map.encounters[0].next_action_at_minute = original_deadline;

    // The location is inactive while authoritative world time advances.
    // Re-entering does not replay every missed movement interval.
    state.world.day = state.world.day.saturating_add(100);
    let reentry_minute = world_minute(&state.world);
    assert!(reentry_minute > original_deadline.saturating_add(1_000));

    let mut reloaded_map = map.clone();
    let player_position = reloaded_map.entry;
    assert!(advance_local_encounters(
        &state,
        &mut reloaded_map,
        player_position
    ));
    let updated = &reloaded_map.encounters[0];
    assert_eq!(
        original_position.manhattan_distance(updated.position),
        1,
        "reactivation should apply at most one cardinal movement step"
    );
    assert_eq!(
        updated.next_action_at_minute,
        reentry_minute + 2,
        "the next deadline should be scheduled from current world time"
    );

    let after_first_step = reloaded_map.encounters[0].clone();
    assert!(
        !advance_local_encounters(&state, &mut reloaded_map, player_position),
        "a second update at the same world time must not replay missed decisions"
    );
    assert_eq!(reloaded_map.encounters[0], after_first_step);
}

#[test]
fn defeated_roaming_encounters_do_not_receive_deferred_updates() {
    let (mut state, _, _, _) = fixture();
    let mut map = open_floor_map();
    add_test_encounter(&mut map);
    let encounter = &mut map.encounters[0];
    encounter.behaviour = EncounterBehaviour {
        movement: EncounterMovement::Roaming,
        detection_range: 1,
        roaming_radius: 4,
        action_interval_minutes: 1,
    };
    encounter.current_hp = 0;
    encounter.status = crate::spatial::SpatialEncounterStatus::Defeated;
    encounter.awareness = EncounterAwareness::Searching;
    encounter.last_known_player_position = Some(GridPosition { x: 14, y: 10 });
    encounter.next_action_at_minute = 0;
    let defeated_snapshot = map.encounters[0].clone();

    state.world.day = state.world.day.saturating_add(100);
    let player_position = map.entry;
    assert!(
        !advance_local_encounters(&state, &mut map, player_position),
        "defeated actors must not re-enter the active decision loop"
    );
    assert_eq!(map.encounters[0], defeated_snapshot);
}

#[test]
fn legacy_encounter_records_reserve_the_default_group_but_allow_named_groups() {
    let (mut state, location, mut map, content_location_id) = fixture();
    assert!(crate::spatial::ensure_spatial_encounter(
        &mut map,
        "encounter.legacy.snapshot".into(),
        "Old Wretch".into(),
        "A saved encounter from an older schema.".into(),
        8,
        2,
        "Old Token".into(),
    ));
    map.encounters[0].current_hp = 0;
    map.encounters[0].status = crate::spatial::SpatialEncounterStatus::Defeated;
    let default_profile = profile(
        "spawn.test.default",
        &content_location_id,
        &location.name,
        "Replacement Wretch",
        1,
    );
    let mut named_profile = profile(
        "spawn.test.named",
        &content_location_id,
        &location.name,
        "Cinder Scout",
        1,
    );
    named_profile.spawn_group = Some("scouts".into());
    replace_location_profiles(
        &mut state,
        &location.name,
        vec![default_profile, named_profile],
    );
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters.len(), 2);
    assert!(map
        .encounters
        .iter()
        .any(|encounter| encounter.enemy_name == "Old Wretch"));
    assert!(!map
        .encounters
        .iter()
        .any(|encounter| encounter.enemy_name == "Replacement Wretch"));
    assert!(map
        .encounters
        .iter()
        .any(|encounter| encounter.enemy_name == "Cinder Scout"));
}

#[test]
fn idless_profiles_in_different_groups_receive_distinct_persistent_ids() {
    let (mut state, location, mut map, _content_location_id) = fixture();
    let mut northern = profile(
        "unused.north",
        "unused",
        &location.name,
        "Nameless Threat",
        1,
    );
    northern.id = None;
    northern.location_id = None;
    northern.spawn_group = Some("north".into());
    let mut southern = profile(
        "unused.south",
        "unused",
        &location.name,
        "Nameless Threat",
        1,
    );
    southern.id = None;
    southern.location_id = None;
    southern.spawn_group = Some("south".into());
    replace_location_profiles(&mut state, &location.name, vec![northern, southern]);
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters.len(), 2);
    assert_eq!(map.encounters[0].enemy_name, map.encounters[1].enemy_name);
    assert_ne!(map.encounters[0].id, map.encounters[1].id);
    assert_eq!(
        map.encounters
            .iter()
            .filter(|encounter| encounter.spawn_group.as_deref() == Some("north"))
            .count(),
        1
    );
    assert_eq!(
        map.encounters
            .iter()
            .filter(|encounter| encounter.spawn_group.as_deref() == Some("south"))
            .count(),
        1
    );
    assert!(map.validate_encounters().is_ok());
}

#[test]
fn legacy_location_only_profiles_keep_their_global_threat_gate() {
    let (mut state, location, mut map, content_location_id) = fixture();
    let mut legacy = profile(
        "ignored.test.id",
        &content_location_id,
        &location.name,
        "Legacy Marauder",
        1,
    );
    legacy.id = None;
    legacy.location_id = None;
    legacy.quest_id = None;
    legacy.conditions = None;
    replace_location_profiles(&mut state, &location.name, vec![legacy]);
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(!ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    state.threat.activate(
        location.id,
        "Legacy location threat",
        "The old encounter profile remains available.",
    );
    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert_eq!(map.encounters[0].enemy_name, "Legacy Marauder");
}

#[test]
fn roaming_profiles_snapshot_their_behaviour_and_home_position() {
    let (mut state, location, mut map, content_location_id) = fixture();
    let mut roaming = profile(
        "spawn.test.roaming",
        &content_location_id,
        &location.name,
        "Rootbound Stalker",
        1,
    );
    roaming.behaviour = Some(EncounterBehaviour {
        movement: EncounterMovement::Roaming,
        detection_range: 7,
        roaming_radius: 6,
        action_interval_minutes: 4,
    });
    replace_location_profiles(&mut state, &location.name, vec![roaming]);
    let location = state.world.location_by_id(location.id).unwrap().clone();
    let now = world_minute(&state.world);

    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    let encounter = &map.encounters[0];
    assert_eq!(encounter.behaviour.movement, EncounterMovement::Roaming);
    assert_eq!(encounter.behaviour.detection_range, 7);
    assert_eq!(encounter.behaviour.roaming_radius, 6);
    assert_eq!(encounter.home_position, Some(encounter.position));
    assert_eq!(encounter.next_action_at_minute, now + 4);
    assert_eq!(encounter.awareness, EncounterAwareness::Unaware);
}

#[test]
fn roaming_encounters_take_deterministic_steps_and_respect_the_home_leash() {
    let (state, _, _, _) = fixture();
    let mut first = open_floor_map();
    add_test_encounter(&mut first);
    let now = world_minute(&state.world);
    first.encounters[0].behaviour = EncounterBehaviour {
        movement: EncounterMovement::Roaming,
        detection_range: 1,
        roaming_radius: 2,
        action_interval_minutes: 1,
    };
    first.encounters[0].next_action_at_minute = now + 1;
    let player = first.entry;

    assert!(!advance_local_encounters(&state, &mut first, player));
    assert_eq!(first.encounters[0].position, GridPosition { x: 10, y: 10 });

    first.encounters[0].next_action_at_minute = now;
    let mut second = first.clone();
    assert!(advance_local_encounters(&state, &mut first, player));
    assert!(advance_local_encounters(&state, &mut second, player));
    assert_eq!(first.encounters, second.encounters);
    assert_ne!(first.encounters[0].position, GridPosition { x: 10, y: 10 });
    assert!(
        first.encounters[0]
            .position
            .manhattan_distance(GridPosition { x: 10, y: 10 })
            <= 2
    );
    assert_eq!(first.encounters[0].next_action_at_minute, now + 1);
}

#[test]
fn encounters_detect_pursue_search_and_forget_after_reaching_last_known_position() {
    let (mut state, _, _, _) = fixture();
    let mut map = open_floor_map();
    add_test_encounter(&mut map);
    let player_position = GridPosition { x: 14, y: 10 };
    let now = world_minute(&state.world);
    map.encounters[0].behaviour = EncounterBehaviour {
        movement: EncounterMovement::Roaming,
        detection_range: 8,
        roaming_radius: 6,
        action_interval_minutes: 1,
    };
    map.encounters[0].next_action_at_minute = now;

    assert!(advance_local_encounters(&state, &mut map, player_position));
    let pursuing = &map.encounters[0];
    assert_eq!(pursuing.awareness, EncounterAwareness::Pursuing);
    assert_eq!(pursuing.last_known_player_position, Some(player_position));
    assert!(pursuing.position.manhattan_distance(player_position) < 4);

    state.world.minutes_into_time_point = 1;
    map.encounters[0].position = GridPosition { x: 11, y: 10 };
    assert!(map.set_terrain(GridPosition { x: 12, y: 10 }, Terrain::Wall));
    assert!(advance_local_encounters(&state, &mut map, player_position));
    assert_eq!(map.encounters[0].awareness, EncounterAwareness::Searching);
    assert_eq!(
        map.encounters[0].last_known_player_position,
        Some(player_position)
    );

    state.world.minutes_into_time_point = 2;
    map.encounters[0].position = GridPosition { x: 13, y: 10 };
    map.encounters[0].next_action_at_minute = world_minute(&state.world);
    let player_elsewhere = GridPosition { x: 30, y: 30 };
    assert!(advance_local_encounters(&state, &mut map, player_elsewhere));
    assert_eq!(map.encounters[0].awareness, EncounterAwareness::Unaware);
    assert!(map.encounters[0].last_known_player_position.is_none());
}

#[test]
fn roaming_encounters_return_inside_the_home_leash_after_searching() {
    let (mut state, _, _, _) = fixture();
    let mut map = open_floor_map();
    add_test_encounter(&mut map);
    let home = map.encounters[0].position;
    let player_position = GridPosition { x: 22, y: 10 };
    map.encounters[0].behaviour = EncounterBehaviour {
        movement: EncounterMovement::Roaming,
        detection_range: 32,
        roaming_radius: 2,
        action_interval_minutes: 1,
    };
    map.encounters[0].next_action_at_minute = world_minute(&state.world);

    // Sustained visibility draws the actor well beyond its small home leash.
    for minute in 0..10 {
        state.world.minutes_into_time_point = minute;
        map.encounters[0].next_action_at_minute = world_minute(&state.world);
        assert!(advance_local_encounters(&state, &mut map, player_position));
    }
    assert_eq!(map.encounters[0].awareness, EncounterAwareness::Pursuing);
    assert!(
        map.encounters[0].position.manhattan_distance(home) > 2,
        "pursuit should be allowed to carry the encounter beyond its roaming leash"
    );

    // A closed tile blocks sight and forces the actor to search the last-known
    // position rather than immediately seeing the player again.
    assert!(map.set_terrain(GridPosition { x: 21, y: 10 }, Terrain::Wall));
    state.world.minutes_into_time_point = 10;
    map.encounters[0].next_action_at_minute = world_minute(&state.world);
    assert!(advance_local_encounters(&state, &mut map, player_position));
    assert_eq!(map.encounters[0].awareness, EncounterAwareness::Searching);

    let distant_player = GridPosition { x: 50, y: 40 };
    let mut minute = 11;
    while map.encounters[0].awareness != EncounterAwareness::Unaware && minute < 30 {
        state.world.minutes_into_time_point = minute;
        map.encounters[0].next_action_at_minute = world_minute(&state.world);
        assert!(advance_local_encounters(&state, &mut map, distant_player));
        minute += 1;
    }
    assert_eq!(
        map.encounters[0].awareness,
        EncounterAwareness::Unaware,
        "the actor should finish searching its last-known position"
    );
    assert!(
        map.encounters[0].position.manhattan_distance(home) > 2,
        "the test must exercise return-home recovery after search"
    );

    // Once unaware, the actor must path back into its home leash rather than
    // remaining stranded outside it because all adjacent roaming steps are
    // rejected by the leash constraint.
    let mut returned_home = false;
    while minute < 60 && !returned_home {
        state.world.minutes_into_time_point = minute;
        map.encounters[0].next_action_at_minute = world_minute(&state.world);
        assert!(advance_local_encounters(&state, &mut map, distant_player));
        returned_home = map.encounters[0].position.manhattan_distance(home) <= 2;
        minute += 1;
    }
    assert!(
        returned_home,
        "the encounter should return to a valid tile inside its original home leash"
    );

    // Ordinary wandering resumes only after the actor has re-entered the leash.
    state.world.minutes_into_time_point = minute;
    map.encounters[0].next_action_at_minute = world_minute(&state.world);
    assert!(advance_local_encounters(&state, &mut map, distant_player));
    assert!(map.encounters[0].position.manhattan_distance(home) <= 2);
}

#[test]
fn stationary_encounters_do_not_receive_autonomous_movement() {
    let (state, _, mut map, _) = fixture();
    let encounter_id = add_test_encounter(&mut map);
    let original = map.encounters[0].position;
    let player = map.entry;
    assert!(!advance_local_encounters(&state, &mut map, player));
    assert_eq!(map.encounters[0].position, original);
    assert_eq!(map.encounters[0].awareness, EncounterAwareness::Unaware);
    assert_eq!(
        map.encounters
            .iter()
            .find(|e| e.id == encounter_id)
            .unwrap()
            .behaviour
            .movement,
        EncounterMovement::Stationary
    );
}

#[test]
fn zero_chance_suppresses_a_profile_but_legacy_threats_keep_the_old_fallback() {
    let (mut state, location, mut map, content_location_id) = fixture();
    let mut unavailable = profile(
        "spawn.test.never",
        &content_location_id,
        &location.name,
        "Never Spawn",
        1,
    );
    unavailable.chance_percent = Some(0);
    replace_location_profiles(&mut state, &location.name, vec![unavailable]);
    let location = state.world.location_by_id(location.id).unwrap().clone();

    assert!(!ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert!(map.encounters.is_empty());

    state.campaign_content.as_mut().unwrap().encounters.clear();
    state.threat.activate(
        location.id,
        "Legacy threat",
        "The old threat system is active here.",
    );
    assert!(ensure_spatial_encounter_on_entry(
        &state, &location, &mut map, None
    ));
    assert!(!map.encounters[0].enemy_name.is_empty());
}
