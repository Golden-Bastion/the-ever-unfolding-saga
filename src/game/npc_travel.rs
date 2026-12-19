//! Bounded autonomous travel decisions for persistent NPCs.
//!
//! This is a coarse world-route layer. It does not replace local movement,
//! encounter AI, or the future general-purpose NPC decision system.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::model::{EntityId, GameState, Npc, NpcTravelState, WorldRoute};
use crate::spatial::{GridPosition, SpatialActorOwnership, SpatialEntityKind};

const NPC_TRAVEL_DECISION_INTERVAL_MINUTES: u64 = 120;
const MAX_NPC_TRAVEL_DECISIONS_PER_WORLD_MINUTE: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TravelGoal {
    Explore,
    SeekSafety,
    ReturnHome,
}

#[derive(Debug, Clone)]
struct RouteChoice {
    destination_id: EntityId,
    route_id: String,
    duration_minutes: u64,
    score: i64,
}

/// Advance due NPC travel decisions and complete journeys whose arrival time
/// has elapsed. Actors in the player's current narrative location retain their
/// detailed local simulation and cannot depart through this coarse processor.
pub(crate) fn advance_npc_travel(
    state: &mut GameState,
    active_location_id: Option<EntityId>,
    world_minute: u64,
) -> Vec<String> {
    let mut npc_ids = state.npcs.iter().map(|npc| npc.id).collect::<Vec<_>>();
    npc_ids.sort_unstable();
    if npc_ids.is_empty() {
        return Vec::new();
    }

    let count = npc_ids.len().min(MAX_NPC_TRAVEL_DECISIONS_PER_WORLD_MINUTE);
    let start =
        usize::try_from(world_minute % u64::try_from(npc_ids.len()).unwrap_or(1)).unwrap_or(0);

    let mut changed_area_ids = Vec::new();
    let mut ownership_changed = false;
    for offset in 0..count {
        let npc_id = npc_ids[(start + offset) % npc_ids.len()];
        let Some(snapshot) = state.npcs.iter().find(|npc| npc.id == npc_id).cloned() else {
            continue;
        };
        let mut travel = snapshot.travel.clone();

        if let Some(destination_id) = travel.target_location_id {
            if travel.arrival_minute > world_minute {
                continue;
            }
            if !state.world.can_travel_via_route(
                travel.route_id.as_deref().unwrap_or_default(),
                snapshot.location_id,
                destination_id,
            ) {
                if let Some(area_id) =
                    restore_departing_npc(state, &snapshot, &mut travel, world_minute)
                {
                    changed_area_ids.push(area_id);
                    ownership_changed = true;
                }
                continue;
            }

            let Some((destination_area_id, destination_position)) =
                destination_placement(state, destination_id)
            else {
                if let Some(area_id) =
                    restore_departing_npc(state, &snapshot, &mut travel, world_minute)
                {
                    changed_area_ids.push(area_id);
                    ownership_changed = true;
                }
                continue;
            };

            if let Some(npc) = state.npcs.iter_mut().find(|npc| npc.id == npc_id) {
                let origin_location_id = npc.location_id;
                npc.location_id = destination_id;
                npc.global_spatial_position = None;
                travel.previous_location_id = Some(origin_location_id);
                if Some(destination_id) == travel.home_location_id {
                    travel.journeys_since_home = 0;
                } else {
                    travel.journeys_since_home = travel.journeys_since_home.saturating_add(1);
                }
                travel.target_location_id = None;
                travel.route_id = None;
                travel.arrival_minute = 0;
                travel.origin_area_id = None;
                travel.origin_position = None;
                travel.next_decision_minute =
                    world_minute.saturating_add(NPC_TRAVEL_DECISION_INTERVAL_MINUTES);
                npc.travel = travel;
            }
            state
                .world
                .upsert_spatial_actor_ownership(SpatialActorOwnership {
                    entity_id: npc_id,
                    kind: SpatialEntityKind::Npc,
                    area_id: destination_area_id.clone(),
                    position: destination_position,
                });
            changed_area_ids.push(destination_area_id);
            ownership_changed = true;
            continue;
        }

        if travel.home_location_id.is_none() {
            travel.home_location_id = Some(snapshot.location_id);
        }
        if travel.next_decision_minute > world_minute {
            continue;
        }
        if active_location_id == Some(snapshot.location_id) {
            travel.next_decision_minute =
                world_minute.saturating_add(NPC_TRAVEL_DECISION_INTERVAL_MINUTES);
            if let Some(npc) = state.npcs.iter_mut().find(|npc| npc.id == npc_id) {
                npc.travel = travel;
            }
            continue;
        }

        let goal = if state.world.location_is_dangerous(snapshot.location_id) {
            TravelGoal::SeekSafety
        } else if travel.home_location_id != Some(snapshot.location_id)
            && travel.journeys_since_home >= trip_limit(state, npc_id)
            && travel
                .home_location_id
                .is_some_and(|home_id| !state.world.location_is_dangerous(home_id))
        {
            TravelGoal::ReturnHome
        } else {
            TravelGoal::Explore
        };

        let choice = match goal {
            TravelGoal::ReturnHome => {
                travel_route_to_home(state, &snapshot, &travel).or_else(|| {
                    choose_exploration_route(state, &snapshot, &travel, TravelGoal::Explore)
                })
            }
            TravelGoal::Explore | TravelGoal::SeekSafety => {
                choose_exploration_route(state, &snapshot, &travel, goal)
            }
        };

        let Some(choice) = choice else {
            travel.next_decision_minute =
                world_minute.saturating_add(NPC_TRAVEL_DECISION_INTERVAL_MINUTES);
            if let Some(npc) = state.npcs.iter_mut().find(|npc| npc.id == npc_id) {
                npc.travel = travel;
            }
            continue;
        };

        if let Some(ownership) = state
            .world
            .spatial_actor_ownership(npc_id, SpatialEntityKind::Npc)
            .cloned()
        {
            travel.origin_area_id = Some(ownership.area_id.clone());
            travel.origin_position = Some(ownership.position);
            state.world.spatial_actor_ownership.retain(|existing| {
                existing.entity_id != npc_id || existing.kind != SpatialEntityKind::Npc
            });
            changed_area_ids.push(ownership.area_id);
        }
        ownership_changed = true;

        travel.target_location_id = Some(choice.destination_id);
        travel.route_id = Some(choice.route_id);
        travel.arrival_minute = world_minute.saturating_add(choice.duration_minutes);
        travel.next_decision_minute = travel.arrival_minute;
        if let Some(npc) = state.npcs.iter_mut().find(|npc| npc.id == npc_id) {
            npc.global_spatial_position = None;
            npc.travel = travel;
        }
    }

    if ownership_changed {
        state
            .world
            .normalize_spatial_actor_ownership(&state.npcs, &state.corpses);
    }
    changed_area_ids.sort_unstable();
    changed_area_ids.dedup();
    changed_area_ids
}

fn restore_departing_npc(
    state: &mut GameState,
    snapshot: &Npc,
    travel: &mut NpcTravelState,
    world_minute: u64,
) -> Option<String> {
    let restored = if let (Some(area_id), Some(position)) =
        (travel.origin_area_id.take(), travel.origin_position.take())
    {
        state
            .world
            .upsert_spatial_actor_ownership(SpatialActorOwnership {
                entity_id: snapshot.id,
                kind: SpatialEntityKind::Npc,
                area_id: area_id.clone(),
                position,
            });
        Some(area_id)
    } else if let Some((area_id, position)) = destination_placement(state, snapshot.location_id) {
        state
            .world
            .upsert_spatial_actor_ownership(SpatialActorOwnership {
                entity_id: snapshot.id,
                kind: SpatialEntityKind::Npc,
                area_id: area_id.clone(),
                position,
            });
        Some(area_id)
    } else {
        None
    };
    travel.target_location_id = None;
    travel.route_id = None;
    travel.arrival_minute = 0;
    travel.next_decision_minute = world_minute.saturating_add(NPC_TRAVEL_DECISION_INTERVAL_MINUTES);
    if let Some(npc) = state.npcs.iter_mut().find(|npc| npc.id == snapshot.id) {
        npc.global_spatial_position = None;
        npc.travel = travel.clone();
    }
    restored
}

fn destination_placement(
    state: &GameState,
    location_id: EntityId,
) -> Option<(String, GridPosition)> {
    let area_id = state.world.primary_spatial_area_id(location_id);
    if let Some(area) = state.world.spatial_area_by_id(&area_id) {
        return Some((area.id.clone(), area.geometry.entry));
    }
    if let Some(blueprint) = state.world.spatial_area_blueprint_by_id(&area_id) {
        let position = blueprint.entry_position.unwrap_or(GridPosition {
            x: blueprint.width / 2,
            y: blueprint.height / 2,
        });
        return Some((area_id, position));
    }
    None
}

fn choose_exploration_route(
    state: &GameState,
    npc: &Npc,
    travel: &NpcTravelState,
    goal: TravelGoal,
) -> Option<RouteChoice> {
    let seed = world_seed(state);
    let risk_tolerance = stable_mix(seed ^ npc.id.rotate_left(19)) % 100;
    let mut candidates = state
        .world
        .routes_from(npc.location_id)
        .filter_map(|(route, destination_id)| {
            if state.world.route_travel_block_reason(&route.id).is_some()
                || destination_placement(state, destination_id).is_none()
            {
                return None;
            }
            let dangerous = state.world.location_is_dangerous(destination_id);
            if goal == TravelGoal::SeekSafety && dangerous {
                return None;
            }
            let time_points = route_time_points(state, route);
            let preference = stable_mix(
                seed ^ npc.id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    ^ destination_id.wrapping_mul(0xbf58_476d_1ce4_e5b9),
            ) % 100;
            let danger_penalty = if dangerous {
                20 + i64::try_from(100_u64.saturating_sub(risk_tolerance) / 2).unwrap_or(50)
            } else {
                0
            };
            let backtrack_penalty = if travel.previous_location_id == Some(destination_id) {
                40
            } else {
                0
            };
            let score = i64::try_from(preference).unwrap_or(0)
                - i64::from(time_points) * 2
                - danger_penalty
                - backtrack_penalty;
            Some(RouteChoice {
                destination_id,
                route_id: route.id.clone(),
                duration_minutes: u64::from(time_points.max(1)).saturating_mul(120),
                score,
            })
        })
        .collect::<Vec<_>>();

    if candidates.len() > 1 {
        candidates
            .retain(|candidate| travel.previous_location_id != Some(candidate.destination_id));
    }
    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.destination_id.cmp(&right.destination_id))
            .then_with(|| left.route_id.cmp(&right.route_id))
    });
    candidates.into_iter().next()
}

fn travel_route_to_home(
    state: &GameState,
    npc: &Npc,
    travel: &NpcTravelState,
) -> Option<RouteChoice> {
    let home_id = travel.home_location_id?;
    if home_id == npc.location_id {
        return None;
    }

    let mut queue = BinaryHeap::from([Reverse((0_u64, npc.location_id))]);
    let mut distances = HashMap::from([(npc.location_id, 0_u64)]);
    let mut previous = HashMap::<EntityId, (EntityId, String, u32)>::new();

    while let Some(Reverse((cost, location_id))) = queue.pop() {
        if location_id == home_id {
            break;
        }
        if cost > distances.get(&location_id).copied().unwrap_or(u64::MAX) {
            continue;
        }
        for (route, destination_id) in state.world.routes_from(location_id) {
            if state.world.route_travel_block_reason(&route.id).is_some()
                || destination_placement(state, destination_id).is_none()
            {
                continue;
            }
            let time_points = route_time_points(state, route);
            let next_cost = cost.saturating_add(u64::from(time_points.max(1)));
            if next_cost < distances.get(&destination_id).copied().unwrap_or(u64::MAX) {
                distances.insert(destination_id, next_cost);
                previous.insert(destination_id, (location_id, route.id.clone(), time_points));
                queue.push(Reverse((next_cost, destination_id)));
            }
        }
    }

    if !distances.contains_key(&home_id) {
        return None;
    }
    let mut cursor = home_id;
    let mut first_hop = None;
    while let Some((previous_id, route_id, time_points)) = previous.get(&cursor).cloned() {
        first_hop = Some((previous_id, route_id, time_points, cursor));
        cursor = previous_id;
        if cursor == npc.location_id {
            break;
        }
    }
    let (source_id, route_id, time_points, destination_id) = first_hop?;
    (source_id == npc.location_id).then_some(RouteChoice {
        destination_id,
        route_id,
        duration_minutes: u64::from(time_points.max(1)).saturating_mul(120),
        score: 0,
    })
}

fn route_time_points(state: &GameState, route: &WorldRoute) -> u32 {
    let Some(geography) = route.geography.as_ref() else {
        return 2;
    };
    let seed = state
        .world
        .geography_seed
        .or_else(|| state.world.generation.map(|generation| generation.seed));
    let ruleset = if state.world.geography_ruleset_version == 0 {
        state
            .world
            .generation
            .map_or(0, |generation| generation.geography_ruleset_version)
    } else {
        state.world.geography_ruleset_version
    };
    geography.travel_estimate(seed, ruleset).time_points
}

fn trip_limit(state: &GameState, npc_id: EntityId) -> u8 {
    1 + u8::try_from(stable_mix(world_seed(state) ^ npc_id) % 3).unwrap_or(0)
}

fn world_seed(state: &GameState) -> u64 {
    state
        .world
        .geography_seed
        .or_else(|| state.world.generation.map(|generation| generation.seed))
        .unwrap_or(state.world.id)
}

fn stable_mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}
