//! Deterministic, data-driven materialization of persistent local encounters.
//!
//! Profiles sharing a spawn group are weighted alternatives. Different groups
//! are evaluated independently, allowing multiple persistent encounters on one
//! map without changing the existing default-group behavior.

use crate::content::definitions::{EncounterContent, EncounterSpawnConditions};
use crate::model::{GameState, Location, World};
use crate::rng::DeterministicRng;
use crate::spatial::{
    ensure_spatial_encounter_avoiding, EncounterAwareness, EncounterMovement, GridPosition,
    LocalMap, SpatialAreaConnection, SpatialEncounterDefinition, SpatialEncounterStatus,
};
use std::collections::{BTreeMap, HashSet, VecDeque};

const DEFAULT_ENCOUNTER_SPAWN_GROUP: &str = "default";
const MAX_ENCOUNTER_DECISIONS_PER_AREA_UPDATE: usize = 32;

/// Materialize one eligible profile per unrepresented spawn group on entry.
///
/// Existing map records are authoritative: a record reserves its group even
/// after defeat, and later profile changes cannot replace or heal it. Groups
/// with no currently eligible profile remain unresolved and can spawn later
/// when their authored conditions become true.
pub(crate) fn ensure_spatial_encounter_on_entry(
    state: &GameState,
    location: &Location,
    map: &mut LocalMap,
    avoid_position: Option<GridPosition>,
) -> bool {
    let content = state.campaign_content.as_ref();
    let content_location_id = content.and_then(|content| {
        content
            .world
            .locations
            .iter()
            .find(|definition| definition.name == location.name)
            .map(|definition| definition.id.as_str())
    });
    let profiles = content
        .map(|content| {
            content.encounter_profiles_for_location(
                content_location_id.unwrap_or_default(),
                &location.name,
            )
        })
        .unwrap_or_default();

    if !profiles.is_empty() {
        let mut groups = BTreeMap::<String, Vec<&EncounterContent>>::new();
        for profile in profiles {
            let group = profile
                .spawn_group
                .as_deref()
                .unwrap_or(DEFAULT_ENCOUNTER_SPAWN_GROUP);
            if group.trim().is_empty() {
                continue;
            }
            groups.entry(group.to_string()).or_default().push(profile);
        }

        let mut materialized = false;
        for (group, candidates) in groups {
            if map.encounters.iter().any(|existing| {
                effective_spawn_group(existing.spawn_group.as_deref()) == group.as_str()
            }) {
                continue;
            }
            let Some(selected) = select_profile(state, location, map, &group, candidates) else {
                continue;
            };
            materialized |= materialize_profile(
                location,
                map,
                selected,
                &group,
                avoid_position,
                world_minute(&state.world),
            );
        }
        return materialized;
    }

    // Older campaigns and mods may have supplied only the global threat state
    // and a location-name-based encounter definition. Keep that path as a
    // fallback, but do not let it bypass authored spawn conditions or create a
    // second record in the default group.
    if map.encounters.iter().any(|existing| {
        effective_spawn_group(existing.spawn_group.as_deref()) == DEFAULT_ENCOUNTER_SPAWN_GROUP
    }) || !state.threat.active
        || state
            .threat
            .source_location_id
            .is_some_and(|source| source != location.id)
    {
        return false;
    }
    let (enemy_name, description, max_hp, power, trophy_item_name) =
        crate::game::combat::encounter_profile(state, &location.name);
    let profile_key = stable_hash(&format!(
        "{}|{}|{}",
        location.name, enemy_name, trophy_item_name
    ));
    ensure_spatial_encounter_avoiding(
        map,
        SpatialEncounterDefinition {
            id: format!(
                "location.{}.encounter.legacy.{profile_key:016x}",
                location.id
            ),
            quest_id: None,
            spawn_group: None,
            enemy_name,
            description,
            max_hp,
            power,
            trophy_item_name,
        },
        avoid_position,
    )
}

/// Advance due roaming encounters within one local map. This compatibility
/// entry point is also used by focused local-behaviour callers.
#[allow(dead_code)]
pub(crate) fn advance_local_encounters(
    state: &GameState,
    map: &mut LocalMap,
    player_position: GridPosition,
) -> bool {
    let now = world_minute(&state.world);
    let due_ids = due_encounter_ids(map, now);
    advance_local_encounters_for_ids(state, map, player_position, None, &due_ids)
}

/// Advance roaming encounters with persistent state across authored areas.
/// Returns every area whose authoritative geometry changed, including the
/// supplied source area and any destination reached by an encounter.
pub(crate) fn advance_spatial_area_encounters(
    state: &mut GameState,
    area_id: &str,
    map: &mut LocalMap,
    player_position: GridPosition,
) -> Vec<String> {
    let now = world_minute(&state.world);
    let mut metadata_changed = false;
    for encounter in &mut map.encounters {
        if encounter.home_area_id.is_none() {
            encounter.home_area_id = Some(area_id.to_string());
            metadata_changed = true;
        }
        if encounter.home_position.is_none() {
            encounter.home_position = Some(encounter.position);
            metadata_changed = true;
        }
        if encounter.awareness != EncounterAwareness::Unaware
            && encounter.last_known_player_area_id.is_none()
        {
            encounter.last_known_player_area_id = Some(area_id.to_string());
            metadata_changed = true;
        }
    }

    let due_ids = due_encounter_ids(map, now);
    let mut local_ids = Vec::new();
    let mut cross_area_ids = Vec::new();
    for encounter_id in due_ids {
        let Some(encounter) = map
            .encounters
            .iter()
            .find(|encounter| encounter.id == encounter_id)
        else {
            continue;
        };
        let goal_area_id = match encounter.awareness {
            EncounterAwareness::Pursuing | EncounterAwareness::Searching => encounter
                .last_known_player_area_id
                .as_deref()
                .unwrap_or(area_id),
            EncounterAwareness::Unaware => encounter.home_area_id.as_deref().unwrap_or(area_id),
        };
        if goal_area_id == area_id {
            local_ids.push(encounter_id);
        } else {
            cross_area_ids.push(encounter_id);
        }
    }

    let mut affected = HashSet::new();
    if metadata_changed {
        affected.insert(area_id.to_string());
    }
    if advance_local_encounters_for_ids(
        state,
        map,
        player_position,
        Some(area_id),
        &local_ids,
    ) {
        affected.insert(area_id.to_string());
    }

    // A search can finish in a non-home area. Return-home travel begins on that
    // same decision without replaying any missed local movement.
    for encounter_id in &local_ids {
        let should_return_home = map
            .encounters
            .iter()
            .find(|encounter| encounter.id == *encounter_id)
            .is_some_and(|encounter| {
                encounter.awareness == EncounterAwareness::Unaware
                    && encounter.home_area_id.as_deref().is_some_and(|home| home != area_id)
            });
        if should_return_home {
            let home_area_id = map
                .encounters
                .iter()
                .find(|encounter| encounter.id == *encounter_id)
                .and_then(|encounter| encounter.home_area_id.clone())
                .unwrap_or_else(|| area_id.to_string());
            match advance_encounter_toward_area(
                state,
                area_id,
                map,
                encounter_id,
                &home_area_id,
            ) {
                AreaTravelProgress::NoProgress => {}
                AreaTravelProgress::MovedWithinArea => {
                    affected.insert(area_id.to_string());
                }
                AreaTravelProgress::EnteredArea(destination_area_id) => {
                    affected.insert(area_id.to_string());
                    affected.insert(destination_area_id);
                }
            }
        }
    }

    for encounter_id in cross_area_ids {
        let Some(snapshot) = map
            .encounters
            .iter()
            .find(|encounter| encounter.id == encounter_id)
            .cloned()
        else {
            continue;
        };
        if let Some(encounter) = map
            .encounters
            .iter_mut()
            .find(|encounter| encounter.id == encounter_id)
        {
            let interval = u64::from(snapshot.behaviour.action_interval_minutes.max(1));
            encounter.next_action_at_minute = now.saturating_add(interval);
        }
        affected.insert(area_id.to_string());
        let goal_area_id = match snapshot.awareness {
            EncounterAwareness::Pursuing | EncounterAwareness::Searching => snapshot
                .last_known_player_area_id
                .as_deref()
                .unwrap_or(area_id),
            EncounterAwareness::Unaware => snapshot.home_area_id.as_deref().unwrap_or(area_id),
        };
        match advance_encounter_toward_area(
            state,
            area_id,
            map,
            &encounter_id,
            goal_area_id,
        ) {
            AreaTravelProgress::NoProgress => {}
            AreaTravelProgress::MovedWithinArea => {
                affected.insert(area_id.to_string());
            }
            AreaTravelProgress::EnteredArea(destination_area_id) => {
                affected.insert(area_id.to_string());
                affected.insert(destination_area_id);
            }
        }
    }

    let mut affected = affected.into_iter().collect::<Vec<_>>();
    affected.sort_unstable();
    affected
}

/// Record the player's passage crossing only for roaming encounters that could
/// actually see the player on the source side of a passage.
pub(crate) fn record_player_area_transition(
    map: &mut LocalMap,
    source_area_id: &str,
    destination_area_id: &str,
    source_position: GridPosition,
    destination_position: GridPosition,
) -> bool {
    let visible_encounters = map
        .encounters
        .iter()
        .enumerate()
        .filter(|(_, encounter)| {
            encounter.status == SpatialEncounterStatus::Active
                && encounter.behaviour.movement == EncounterMovement::Roaming
                && encounter.position.manhattan_distance(source_position)
                    <= u32::from(encounter.behaviour.detection_range)
        })
        .filter_map(|(index, encounter)| {
            crate::interaction_actions::has_clear_line_of_sight(
                map,
                (
                    f32::from(encounter.position.x) + 0.5,
                    f32::from(encounter.position.y) + 0.5,
                ),
                (
                    f32::from(source_position.x) + 0.5,
                    f32::from(source_position.y) + 0.5,
                ),
            )
            .then_some(index)
        })
        .collect::<Vec<_>>();
    for index in &visible_encounters {
        let encounter = &mut map.encounters[*index];
        encounter
            .home_area_id
            .get_or_insert_with(|| source_area_id.to_string());
        encounter.home_position.get_or_insert(encounter.position);
        encounter.awareness = EncounterAwareness::Pursuing;
        encounter.last_known_player_position = Some(destination_position);
        encounter.last_known_player_area_id = Some(destination_area_id.to_string());
    }
    !visible_encounters.is_empty()
}

fn due_encounter_ids(map: &LocalMap, now: u64) -> Vec<String> {
    let mut due_ids = map
        .encounters
        .iter()
        .filter(|encounter| {
            encounter.status == SpatialEncounterStatus::Active
                && encounter.behaviour.movement == EncounterMovement::Roaming
                && now >= encounter.next_action_at_minute
        })
        .map(|encounter| encounter.id.clone())
        .collect::<Vec<_>>();
    due_ids.sort_unstable();
    if due_ids.len() > MAX_ENCOUNTER_DECISIONS_PER_AREA_UPDATE {
        let due_count = u64::try_from(due_ids.len()).unwrap_or(u64::MAX);
        let budget_stride =
            u64::try_from(MAX_ENCOUNTER_DECISIONS_PER_AREA_UPDATE).unwrap_or(u64::MAX);
        let start =
            usize::try_from((now % due_count).wrapping_mul(budget_stride) % due_count).unwrap_or(0);
        due_ids = (0..MAX_ENCOUNTER_DECISIONS_PER_AREA_UPDATE)
            .map(|offset| due_ids[start.wrapping_add(offset) % due_ids.len()].clone())
            .collect();
    }
    due_ids
}

fn advance_local_encounters_for_ids(
    state: &GameState,
    map: &mut LocalMap,
    player_position: GridPosition,
    area_id: Option<&str>,
    due_ids: &[String],
) -> bool {
    let now = world_minute(&state.world);
    let mut changed = false;
    for encounter_id in due_ids {
        let Some(snapshot) = map
            .encounters
            .iter()
            .find(|encounter| encounter.id == *encounter_id)
            .cloned()
        else {
            continue;
        };
        changed = true;
        let interval = u64::from(snapshot.behaviour.action_interval_minutes.max(1));
        if let Some(encounter) = map
            .encounters
            .iter_mut()
            .find(|encounter| encounter.id == *encounter_id)
        {
            // Schedule from current time, not the missed deadline, to bound catch-up.
            encounter.next_action_at_minute = now.saturating_add(interval);
        }

        let sees_player = snapshot.position.manhattan_distance(player_position)
            <= u32::from(snapshot.behaviour.detection_range)
            && crate::interaction_actions::has_clear_line_of_sight(
                map,
                (
                    f32::from(snapshot.position.x) + 0.5,
                    f32::from(snapshot.position.y) + 0.5,
                ),
                (
                    f32::from(player_position.x) + 0.5,
                    f32::from(player_position.y) + 0.5,
                ),
            );

        let mut awareness = snapshot.awareness;
        let mut last_known = snapshot.last_known_player_position;
        let mut last_known_area = snapshot.last_known_player_area_id.clone();
        if sees_player {
            awareness = EncounterAwareness::Pursuing;
            last_known = Some(player_position);
            last_known_area = area_id.map(str::to_string);
        } else if awareness == EncounterAwareness::Pursuing {
            awareness = EncounterAwareness::Searching;
        }

        let target = match awareness {
            EncounterAwareness::Pursuing | EncounterAwareness::Searching => last_known,
            EncounterAwareness::Unaware => None,
        };
        if let Some(target) = target {
            if snapshot.position.manhattan_distance(target) <= 1 {
                if awareness == EncounterAwareness::Searching {
                    awareness = EncounterAwareness::Unaware;
                    last_known = None;
                    last_known_area = None;
                }
            } else if let Some(next) = map.next_spatial_encounter_step_toward(encounter_id, target)
            {
                map.move_spatial_encounter(encounter_id, next);
            } else if awareness == EncounterAwareness::Searching {
                awareness = EncounterAwareness::Unaware;
                last_known = None;
                last_known_area = None;
            }
        } else if snapshot.behaviour.movement == EncounterMovement::Roaming
            && awareness == EncounterAwareness::Unaware
        {
            let home = snapshot.home_position.unwrap_or(snapshot.position);
            let outside_home_leash = snapshot.position.manhattan_distance(home)
                > u32::from(snapshot.behaviour.roaming_radius);
            let next = if outside_home_leash {
                map.next_spatial_encounter_step_toward(encounter_id, home)
            } else {
                next_roaming_step(map, &snapshot, player_position, now)
            };
            if let Some(next) = next {
                map.move_spatial_encounter(encounter_id, next);
            }
        }

        if let Some(encounter) = map
            .encounters
            .iter_mut()
            .find(|encounter| encounter.id == *encounter_id)
        {
            encounter.awareness = awareness;
            encounter.last_known_player_position = last_known;
            encounter.last_known_player_area_id = last_known_area;
        }
    }
    changed
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AreaTravelProgress {
    NoProgress,
    MovedWithinArea,
    EnteredArea(String),
}

fn advance_encounter_toward_area(
    state: &mut GameState,
    area_id: &str,
    map: &mut LocalMap,
    encounter_id: &str,
    target_area_id: &str,
) -> AreaTravelProgress {
    let Some((connection, reverse)) =
        next_materialized_area_connection(&state.world, area_id, target_area_id)
    else {
        return AreaTravelProgress::NoProgress;
    };
    let (
        source_position,
        source_endpoint_id,
        destination_area_id,
        destination_position,
        destination_endpoint_id,
    ) = if reverse {
            (
                connection.destination_position,
                connection.destination_exit_id.as_str(),
                connection.source_area_id.as_str(),
                connection.source_position,
                connection.source_exit_id.as_str(),
            )
        } else {
            (
                connection.source_position,
                connection.source_exit_id.as_str(),
                connection.destination_area_id.as_str(),
                connection.destination_position,
                connection.destination_exit_id.as_str(),
            )
        };
    let source_exit_id = crate::spatial::spatial_area_connection_exit_id(
        &connection.id,
        reverse,
        source_endpoint_id,
    );
    if !map
        .exits
        .iter()
        .any(|exit| exit.id == source_exit_id && exit.position == source_position)
    {
        return AreaTravelProgress::NoProgress;
    }
    let Some(actor_position) = map
        .encounters
        .iter()
        .find(|encounter| encounter.id == encounter_id)
        .map(|encounter| encounter.position)
    else {
        return AreaTravelProgress::NoProgress;
    };
    if actor_position.manhattan_distance(source_position) > 1 {
        return map
            .next_spatial_encounter_step_toward(encounter_id, source_position)
            .filter(|next| map.move_spatial_encounter(encounter_id, *next))
            .map_or(
                AreaTravelProgress::NoProgress,
                |_| AreaTravelProgress::MovedWithinArea,
            );
    }
    if !map.can_reach_spatial_encounter_passage(encounter_id, source_position) {
        return AreaTravelProgress::NoProgress;
    }

    let destination_exit_id = crate::spatial::spatial_area_connection_exit_id(
        &connection.id,
        !reverse,
        destination_endpoint_id,
    );
    let Some(mut destination_map) = state
        .world
        .spatial_area_by_id(destination_area_id)
        .filter(|area| area.owner_location_id == Some(connection.owner_location_id))
        .map(|area| area.geometry.clone())
    else {
        return AreaTravelProgress::NoProgress;
    };
    let destination_endpoint_is_valid = if connection.bidirectional {
        destination_map.exits.iter().any(|exit| {
            exit.id == destination_exit_id && exit.position == destination_position
        })
    } else {
        destination_map.contains(destination_position)
            && destination_map.is_walkable(destination_position)
            && destination_position != destination_map.entry
    };
    if !destination_endpoint_is_valid {
        return AreaTravelProgress::NoProgress;
    }
    let Some(arrival_position) =
        destination_map.nearest_spatial_encounter_arrival_position(destination_position)
    else {
        return AreaTravelProgress::NoProgress;
    };
    let Some(source_index) = map
        .encounters
        .iter()
        .position(|encounter| encounter.id == encounter_id)
    else {
        return AreaTravelProgress::NoProgress;
    };
    let mut encounter = map.encounters.remove(source_index);
    encounter.position = arrival_position;
    if !destination_map.place_spatial_encounter(encounter.clone()) {
        map.encounters.insert(source_index, encounter);
        return AreaTravelProgress::NoProgress;
    }
    if !state
        .world
        .upsert_spatial_area_with_id(destination_area_id.to_string(), destination_map)
    {
        map.encounters.insert(source_index, encounter);
        return AreaTravelProgress::NoProgress;
    }
    AreaTravelProgress::EnteredArea(destination_area_id.to_string())
}

fn next_materialized_area_connection(
    world: &World,
    source_area_id: &str,
    target_area_id: &str,
) -> Option<(SpatialAreaConnection, bool)> {
    if source_area_id == target_area_id {
        return None;
    }
    let owner_location_id = world
        .spatial_area_by_id(source_area_id)?
        .owner_location_id?;
    if world
        .spatial_area_by_id(target_area_id)
        .and_then(|area| area.owner_location_id)
        != Some(owner_location_id)
    {
        return None;
    }

    let mut pending = VecDeque::from([(
        source_area_id.to_string(),
        None::<(SpatialAreaConnection, bool)>,
    )]);
    let mut visited = HashSet::from([source_area_id.to_string()]);
    while let Some((current_area_id, first_connection)) = pending.pop_front() {
        let mut outgoing = world
            .spatial_area_connections_from(&current_area_id)
            .filter_map(|(connection, reverse)| {
                if connection.owner_location_id != owner_location_id {
                    return None;
                }
                let (
                    next_area_id,
                    source_position,
                    source_endpoint_id,
                    destination_position,
                    destination_endpoint_id,
                ) = if reverse {
                        (
                            connection.source_area_id.as_str(),
                            connection.destination_position,
                            connection.destination_exit_id.as_str(),
                            connection.source_position,
                            connection.source_exit_id.as_str(),
                        )
                    } else {
                        (
                            connection.destination_area_id.as_str(),
                            connection.source_position,
                            connection.source_exit_id.as_str(),
                            connection.destination_position,
                            connection.destination_exit_id.as_str(),
                        )
                    };
                let current = world.spatial_area_by_id(&current_area_id)?;
                let next = world
                    .spatial_area_by_id(next_area_id)
                    .filter(|area| area.owner_location_id == Some(owner_location_id))?;
                let source_exit_id = crate::spatial::spatial_area_connection_exit_id(
                    &connection.id,
                    reverse,
                    source_endpoint_id,
                );
                let destination_exit_id = crate::spatial::spatial_area_connection_exit_id(
                    &connection.id,
                    !reverse,
                    destination_endpoint_id,
                );
                let destination_endpoint_is_valid = if connection.bidirectional {
                    next.geometry.exits.iter().any(|exit| {
                        exit.id == destination_exit_id && exit.position == destination_position
                    })
                } else {
                    next.geometry.contains(destination_position)
                        && next.geometry.is_walkable(destination_position)
                        && destination_position != next.geometry.entry
                };
                if !current.geometry.exits.iter().any(|exit| {
                    exit.id == source_exit_id && exit.position == source_position
                }) || !destination_endpoint_is_valid {
                    return None;
                }
                Some((connection.clone(), reverse, next_area_id.to_string()))
            })
            .collect::<Vec<_>>();
        outgoing.sort_by(|left, right| {
            left.2
                .cmp(&right.2)
                .then(left.0.id.cmp(&right.0.id))
                .then(left.1.cmp(&right.1))
        });
        for (connection, reverse, next_area_id) in outgoing {
            if !visited.insert(next_area_id.clone()) {
                continue;
            }
            let first = first_connection
                .clone()
                .unwrap_or_else(|| (connection.clone(), reverse));
            if next_area_id == target_area_id {
                return Some(first);
            }
            pending.push_back((next_area_id, Some(first)));
        }
    }
    None
}

fn next_roaming_step(
    map: &LocalMap,
    encounter: &crate::spatial::SpatialEncounter,
    player_position: GridPosition,
    now: u64,
) -> Option<GridPosition> {
    let current = encounter.position;
    let home = encounter.home_position.unwrap_or(current);
    let radius = u32::from(encounter.behaviour.roaming_radius);
    let mut candidates = Vec::with_capacity(4);
    if let Some(y) = current.y.checked_sub(1) {
        candidates.push(GridPosition { x: current.x, y });
    }
    if let Some(x) = current.x.checked_add(1) {
        candidates.push(GridPosition { x, y: current.y });
    }
    if let Some(y) = current.y.checked_add(1) {
        candidates.push(GridPosition { x: current.x, y });
    }
    if let Some(x) = current.x.checked_sub(1) {
        candidates.push(GridPosition { x, y: current.y });
    }
    candidates.retain(|candidate| {
        *candidate != player_position
            && candidate.manhattan_distance(home) <= radius
            && map.can_move_spatial_encounter_to(&encounter.id, *candidate)
    });
    if candidates.is_empty() {
        return None;
    }
    let seed = map.seed ^ stable_hash(&encounter.id) ^ now.rotate_left(23);
    let mut rng = DeterministicRng::new(seed);
    let selected = (rng.next_u64() % candidates.len() as u64) as usize;
    candidates.get(selected).copied()
}

fn world_minute(world: &crate::model::World) -> u64 {
    u64::from(world.day.saturating_sub(1))
        .saturating_mul(1_440)
        .saturating_add(u64::from(world.time_points).saturating_mul(120))
        .saturating_add(u64::from(world.minutes_into_time_point.min(119)))
}

fn effective_spawn_group(group: Option<&str>) -> &str {
    group.unwrap_or(DEFAULT_ENCOUNTER_SPAWN_GROUP)
}

fn select_profile<'a>(
    state: &GameState,
    location: &Location,
    map: &LocalMap,
    spawn_group: &str,
    profiles: Vec<&'a EncounterContent>,
) -> Option<&'a EncounterContent> {
    let mut candidates = profiles
        .into_iter()
        .filter(|profile| profile.weight > 0)
        .filter(|profile| {
            !is_legacy_profile(profile) || legacy_threat_belongs_here(state, location)
        })
        .filter(|profile| {
            profile.enemy_hp > 0
                && profile.enemy_power >= 0
                && !profile.enemy_name.trim().is_empty()
                && !profile.description.trim().is_empty()
                && !profile.trophy_item_name.trim().is_empty()
        })
        .filter(|profile| {
            profile
                .conditions
                .as_ref()
                .is_none_or(|conditions| conditions_match(state, location, conditions))
        })
        .filter(|profile| chance_succeeds(state, location, map, profile))
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| profile_identity(left).cmp(profile_identity(right)));
    if candidates.is_empty() {
        return None;
    }

    let total_weight = candidates.iter().fold(0_u64, |total, profile| {
        total.saturating_add(u64::from(profile.weight))
    });
    if total_weight == 0 {
        return None;
    }
    let selection_seed = if spawn_group == DEFAULT_ENCOUNTER_SPAWN_GROUP {
        spawn_seed(state, location, map)
    } else {
        spawn_seed(state, location, map) ^ stable_hash(spawn_group)
    };
    let mut rng = DeterministicRng::new(selection_seed);
    let mut selection = rng.next_u64() % total_weight;
    for profile in &candidates {
        let weight = u64::from(profile.weight);
        if selection < weight {
            return Some(*profile);
        }
        selection -= weight;
    }
    candidates.last().copied()
}

fn is_legacy_profile(profile: &EncounterContent) -> bool {
    profile.id.is_none()
        && profile.location_id.is_none()
        && profile.quest_id.is_none()
        && profile.spawn_group.is_none()
        && profile.conditions.is_none()
}

fn legacy_threat_belongs_here(state: &GameState, location: &Location) -> bool {
    state.threat.active
        && state
            .threat
            .source_location_id
            .is_none_or(|source| source == location.id)
}

fn conditions_match(
    state: &GameState,
    location: &Location,
    conditions: &EncounterSpawnConditions,
) -> bool {
    let night = crate::game::state_effects::is_night(state.world.time_points);
    conditions.night.is_none_or(|required| required == night)
        && conditions
            .dangerous
            .is_none_or(|required| required == location.dangerous)
        && conditions
            .min_day
            .is_none_or(|minimum| state.world.day >= minimum)
        && conditions
            .max_day
            .is_none_or(|maximum| state.world.day <= maximum)
        && conditions
            .required_completed_quest_id
            .as_deref()
            .is_none_or(|required| {
                state
                    .world
                    .completed_quest_ids
                    .iter()
                    .any(|completed| completed == required)
            })
        && conditions
            .required_condition_name
            .as_deref()
            .is_none_or(|required| {
                state
                    .character
                    .conditions
                    .iter()
                    .any(|condition| condition.name == required)
            })
}

fn chance_succeeds(
    state: &GameState,
    location: &Location,
    map: &LocalMap,
    profile: &EncounterContent,
) -> bool {
    let chance = profile.chance_percent.unwrap_or(100).min(100);
    if chance == 100 {
        return true;
    }
    if chance == 0 {
        return false;
    }
    let seed = spawn_seed(state, location, map) ^ stable_hash(profile_identity(profile));
    let mut rng = DeterministicRng::new(seed);
    rng.next_u64() % 100 < u64::from(chance)
}

fn materialize_profile(
    location: &Location,
    map: &mut LocalMap,
    profile: &EncounterContent,
    spawn_group: &str,
    avoid_position: Option<GridPosition>,
    now: u64,
) -> bool {
    let identity = profile
        .id
        .as_deref()
        .map(str::to_string)
        .unwrap_or_else(|| {
            let profile_hash = stable_hash(profile_identity(profile));
            if spawn_group == DEFAULT_ENCOUNTER_SPAWN_GROUP {
                format!("legacy.{profile_hash:016x}")
            } else {
                format!(
                    "legacy.{profile_hash:016x}.group.{:016x}",
                    stable_hash(spawn_group)
                )
            }
        });
    let created = ensure_spatial_encounter_avoiding(
        map,
        SpatialEncounterDefinition {
            id: format!("location.{}.encounter.{}", location.id, identity),
            quest_id: profile.quest_id.clone(),
            spawn_group: (spawn_group != DEFAULT_ENCOUNTER_SPAWN_GROUP)
                .then(|| spawn_group.to_string()),
            enemy_name: profile.enemy_name.clone(),
            description: profile.description.clone(),
            max_hp: profile.enemy_hp,
            power: profile.enemy_power,
            trophy_item_name: profile.trophy_item_name.clone(),
        },
        avoid_position,
    );
    if created {
        if let Some(encounter) = map.encounters.last_mut() {
            let behaviour = profile.behaviour.unwrap_or_default();
            encounter.behaviour = behaviour;
            encounter.home_position = Some(encounter.position);
            encounter.next_action_at_minute =
                now.saturating_add(u64::from(behaviour.action_interval_minutes.max(1)));
        }
    }
    created
}

fn profile_identity(profile: &EncounterContent) -> &str {
    profile.id.as_deref().unwrap_or(&profile.enemy_name)
}

fn spawn_seed(state: &GameState, location: &Location, map: &LocalMap) -> u64 {
    map.seed
        ^ location.id.rotate_left(17)
        ^ u64::from(state.world.day).rotate_left(31)
        ^ u64::from(state.world.time_points).rotate_left(47)
}

fn stable_hash(value: &str) -> u64 {
    value.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
#[path = "../../tests/unit/game/encounters.rs"]
mod tests;
