//! Renderer-neutral world-map view derived from established locations and routes.
//!
//! The interim map deliberately contains no geographic projection or persistent layout data.
//! Its visible graph is based on physically discovered route passages, plus a
//! tracked quest destination and the current location. Regional terrain summaries
//! are derived from surveyed macro-geography without exposing local detail.
//! Presentation code arranges these stable identities.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::model::{GameState, Location, QuestObjectiveKind};
use crate::presentation::{
    LocationView, WorldMapCrossingKind, WorldMapCrossingView, WorldMapDestinationView,
    WorldMapNodeView, WorldMapRegionView, WorldMapRouteView, WorldMapView,
};

pub(crate) fn build_view(state: &GameState) -> WorldMapView {
    let Some(current) = state.world.location_by_id(state.character.location_id) else {
        return WorldMapView::default();
    };

    let campaign = state
        .campaign_content
        .clone()
        .unwrap_or_else(crate::content::load_campaign_content);
    let is_explored =
        |location_id: u64| crate::game::actions::has_visited_location(state, location_id);
    let tracked_destination_id = tracked_quest_destination_id(state, &campaign);

    let mut visible_ids = HashSet::from([current.id]);
    if let Some(destination_id) = tracked_destination_id {
        // Tracking is character-known information, independent of world cartography.
        visible_ids.insert(destination_id);
    }
    for route in &state.world.routes {
        if state.world.is_route_discovered(&route.id) {
            visible_ids.insert(route.location_a_id);
            visible_ids.insert(route.location_b_id);
        }
    }
    visible_ids.retain(|id| state.world.location_by_id(*id).is_some());

    let known_travel_tree = crate::game::actions::known_travel_route_tree(state);
    let mut fast_travel_destinations = state
        .world
        .locations
        .iter()
        .filter(|location| location.id != current.id && is_explored(location.id))
        .filter_map(|location| {
            known_travel_tree
                .path_to(location.id)
                .map(|path| WorldMapDestinationView {
                    location: location_view(state, location, &campaign),
                    route_steps: path.len(),
                    travel_time_points: path
                        .iter()
                        .fold(0_u32, |total, hop| total.saturating_add(hop.time_points)),
                })
        })
        .collect::<Vec<_>>();
    fast_travel_destinations.sort_by(|left, right| {
        left.location
            .region_name
            .cmp(&right.location.region_name)
            .then_with(|| left.location.name.cmp(&right.location.name))
            .then_with(|| left.location.id.cmp(&right.location.id))
    });
    let fast_travel_indices = fast_travel_destinations
        .iter()
        .enumerate()
        .map(|(index, destination)| {
            (
                destination.location.id,
                (
                    index,
                    destination.route_steps,
                    destination.travel_time_points,
                ),
            )
        })
        .collect::<HashMap<_, _>>();

    let nodes = state
        .world
        .locations
        .iter()
        .filter(|location| visible_ids.contains(&location.id))
        .map(|location| {
            let fast_travel = fast_travel_indices.get(&location.id).copied();
            WorldMapNodeView {
                location: location_view(state, location, &campaign),
                tracked_objective: tracked_destination_id == Some(location.id),
                region_id: location.region_id,
                explored: location.id == current.id || is_explored(location.id),
                current: location.id == current.id,
                reachable: state.world.routes_from(state.character.location_id).any(
                    |(route, destination)| {
                        destination == location.id
                            && state.world.is_route_discovered(&route.id)
                            && state.world.route_travel_block_reason(&route.id).is_none()
                    },
                ),
                fast_travel_index: fast_travel.map(|(index, _, _)| index),
                fast_travel_steps: fast_travel.map(|(_, steps, _)| steps),
                fast_travel_time_points: fast_travel.map(|(_, _, time)| time),
                anchor: location_anchor(state, location.id),
            }
        })
        .collect();

    let mut route_directions = std::collections::BTreeMap::<(u64, u64), (bool, bool)>::new();
    for route in &state.world.routes {
        if !state.world.is_route_discovered(&route.id) {
            continue;
        }
        let a = route.location_a_id;
        let b = route.location_b_id;
        let directions = route_directions.entry((a, b)).or_insert((false, false));
        directions.0 |= route.allows_travel(a, b);
        directions.1 |= route.allows_travel(b, a);
    }

    let routes: Vec<WorldMapRouteView> = route_directions
        .into_iter()
        .filter_map(|((a, b), (a_to_b, b_to_a))| {
            if a_to_b {
                let (path, crossings) = route_geometry(state, a, b);
                Some(WorldMapRouteView {
                    from_id: a,
                    to_id: b,
                    bidirectional: b_to_a,
                    path,
                    crossings,
                })
            } else if b_to_a {
                let (path, crossings) = route_geometry(state, b, a);
                Some(WorldMapRouteView {
                    from_id: b,
                    to_id: a,
                    bidirectional: false,
                    path,
                    crossings,
                })
            } else {
                None
            }
        })
        .collect();

    let current_location = Some(location_view(state, current, &campaign));
    let (geography_seed, geography_ruleset_version) =
        match resolve_geography_seed_and_ruleset(state) {
            Some((seed, ruleset)) => (Some(seed), ruleset),
            None => (None, 0),
        };

    WorldMapView {
        current_location,
        current_region_overview: region_overview(state, current.region_id),
        surveyed_regions: surveyed_regions_for_nodes(state, &nodes),
        nodes,
        routes,
        fast_travel_destinations,
        geography_seed,
        geography_ruleset_version,
    }
}

/// Resolve the world's geography seed and ruleset version using the same
/// compatibility fallback as region surveying: prefer the explicit persisted
/// seed/ruleset, falling back to the original world-generation record for
/// older saves that predate the dedicated geography fields.
fn resolve_geography_seed_and_ruleset(state: &GameState) -> Option<(u64, u32)> {
    let seed = state
        .world
        .geography_seed
        .or_else(|| state.world.generation.map(|generation| generation.seed))?;
    let ruleset = if state.world.geography_ruleset_version == 0 {
        state
            .world
            .generation
            .map_or(0, |generation| generation.geography_ruleset_version)
    } else {
        state.world.geography_ruleset_version
    };
    Some((seed, ruleset))
}

/// Persistent global macro-geography anchor for a location, if its geography
/// has already been embedded. Reads only the existing authoritative record;
/// never computes or guesses a position.
fn location_anchor(state: &GameState, location_id: u64) -> Option<(i64, i64)> {
    state
        .world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)
        .map(|record| (record.anchor.x, record.anchor.y))
}

/// Persisted path and crossings for the one discovered route between two
/// locations, in global macro-coordinate pairs. Returns empty data when no
/// route record carries a successfully planned path; presentation falls back
/// to a straight line between endpoint anchors in that case.
fn route_geometry(
    state: &GameState,
    from_id: u64,
    to_id: u64,
) -> (Vec<(i64, i64)>, Vec<WorldMapCrossingView>) {
    let Some(route) = state.world.routes.iter().find(|route| {
        (route.location_a_id == from_id && route.location_b_id == to_id)
            || (route.location_a_id == to_id && route.location_b_id == from_id)
    }) else {
        return (Vec::new(), Vec::new());
    };
    let Some(geography) = route.geography.as_ref() else {
        return (Vec::new(), Vec::new());
    };
    if geography.status != crate::geography::routes::RoutePlanningStatus::Planned {
        return (Vec::new(), Vec::new());
    }

    let path = geography
        .path
        .iter()
        .map(|coordinate| (coordinate.x, coordinate.y))
        .collect();
    let crossings = geography
        .crossings
        .iter()
        .map(|crossing| WorldMapCrossingView {
            x: crossing.coordinate.x,
            y: crossing.coordinate.y,
            kind: map_crossing_kind(crossing.kind),
        })
        .collect();
    (path, crossings)
}

fn map_crossing_kind(
    kind: crate::geography::routes::RouteCrossingKind,
) -> WorldMapCrossingKind {
    use crate::geography::routes::RouteCrossingKind as SourceKind;
    match kind {
        SourceKind::MountainPass => WorldMapCrossingKind::MountainPass,
        SourceKind::River => WorldMapCrossingKind::River,
        SourceKind::Lake => WorldMapCrossingKind::Lake,
        SourceKind::Ocean => WorldMapCrossingKind::Ocean,
        SourceKind::UnresolvedWater => WorldMapCrossingKind::UnresolvedWater,
    }
}

/// Surveyed surface regions containing at least one currently visible node.
///
/// This is the complete allowlist for geography-backed map terrain: presentation
/// must never sample macro-geography for a region outside this set, so an
/// unsurveyed or unrelated region can never be drawn even indirectly.
fn surveyed_regions_for_nodes(
    state: &GameState,
    nodes: &[WorldMapNodeView],
) -> Vec<WorldMapRegionView> {
    let region_ids: BTreeSet<u64> = nodes.iter().map(|node| node.region_id).collect();
    let mut regions = region_ids
        .into_iter()
        .filter(|region_id| state.world.is_region_surveyed(*region_id))
        .filter_map(|region_id| {
            let region = state
                .world
                .regions
                .iter()
                .find(|region| region.id == region_id)?;
            let coordinate = region.coordinate?;
            if coordinate.stratum != 0 {
                // Underground regions have no surface terrain to sample here;
                // their locations still appear as plain markers on the map.
                return None;
            }
            Some(WorldMapRegionView {
                region_id,
                origin_x: coordinate.x * i64::from(crate::geography::REGION_SAMPLE_RESOLUTION),
                origin_y: coordinate.y * i64::from(crate::geography::REGION_SAMPLE_RESOLUTION),
            })
        })
        .collect::<Vec<_>>();
    regions.sort_by_key(|region| region.region_id);
    regions
}

fn region_overview(state: &GameState, region_id: u64) -> Vec<String> {
    if !state.world.is_region_surveyed(region_id) {
        return Vec::new();
    }
    let Some(region) = state
        .world
        .regions
        .iter()
        .find(|region| region.id == region_id)
    else {
        return Vec::new();
    };
    let Some(coordinate) = region.coordinate else {
        return Vec::new();
    };
    if coordinate.stratum != 0 {
        return vec!["Underground".to_string()];
    }
    let Some((seed, ruleset)) = resolve_geography_seed_and_ruleset(state) else {
        return Vec::new();
    };

    let mut features = BTreeMap::<&'static str, usize>::new();
    for y in [32, 96, 160, 224] {
        for x in [32, 96, 160, 224] {
            let Some(sample) = coordinate.global_sample(x, y) else {
                continue;
            };
            let Some(climate) = crate::geography::climate::sample_surface(seed, ruleset, sample)
            else {
                continue;
            };
            let label = match climate.biome() {
                crate::geography::climate::Biome::Ocean => "Ocean",
                crate::geography::climate::Biome::Coast => "Coast",
                crate::geography::climate::Biome::Desert => "Desert",
                crate::geography::climate::Biome::Grassland => "Open country",
                crate::geography::climate::Biome::TemperateForest => "Forest",
                crate::geography::climate::Biome::Taiga => "Taiga",
                crate::geography::climate::Biome::Tundra => "Tundra",
                crate::geography::climate::Biome::Alpine => "Highlands",
            };
            *features.entry(label).or_default() += 1;
            if crate::geography::terrain::sample_surface(seed, ruleset, sample)
                .is_some_and(|terrain| terrain.is_mountain_barrier())
            {
                *features.entry("Mountain ridges").or_default() += 1;
            }
        }
    }

    let mut overview = features.into_iter().collect::<Vec<_>>();
    overview.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    overview
        .into_iter()
        .filter(|(label, count)| *count >= 2 || (*label == "Mountain ridges" && *count > 0))
        .take(4)
        .map(|(label, _)| label.to_string())
        .collect()
}

fn tracked_quest_destination_id(
    state: &GameState,
    campaign: &crate::content::CampaignContent,
) -> Option<u64> {
    let tracked_id = state.character.tracked_quest_id?;
    let quest = state
        .quests
        .iter()
        .find(|quest| quest.id == tracked_id && quest.offered && !quest.completed)?;
    let objective = quest
        .objectives
        .iter()
        .find(|objective| !objective.completed)?;

    match &objective.kind {
        QuestObjectiveKind::VisitLocation => {
            let mut matching_locations = state
                .world
                .locations
                .iter()
                .filter(|location| location.name == objective.target);
            match (matching_locations.next(), matching_locations.next()) {
                (Some(location), None) => Some(location.id),
                (None, _) => objective
                    .target
                    .parse::<u64>()
                    .ok()
                    .and_then(|location_id| state.world.location_by_id(location_id))
                    .map(|location| location.id),
                // A duplicated name cannot safely identify a single destination.
                (Some(_), Some(_)) => None,
            }
        }
        QuestObjectiveKind::DiscoverEvidence => {
            let mut matching_locations = campaign.world.locations.iter().filter(|location| {
                location
                    .spatial_discoveries
                    .iter()
                    .any(|discovery| discovery.id == objective.target)
            });
            let content_location = match (matching_locations.next(), matching_locations.next()) {
                (Some(location), None) => location,
                _ => return None,
            };
            let mut world_locations = state
                .world
                .locations
                .iter()
                .filter(|location| location.name == content_location.name);
            match (world_locations.next(), world_locations.next()) {
                (Some(location), None) => Some(location.id),
                _ => None,
            }
        }
        // Conclusions are recorded in the Casebook, not at a map location.
        QuestObjectiveKind::RecordDeduction => None,
        QuestObjectiveKind::AcquireItem | QuestObjectiveKind::DefeatEnemy => state
            .world
            .location_by_id(quest.target_location_id)
            .map(|location| location.id),
    }
}

fn location_view(
    state: &GameState,
    location: &Location,
    campaign: &crate::content::CampaignContent,
) -> LocationView {
    let region_name = state
        .world
        .regions
        .iter()
        .find(|region| region.id == location.region_id)
        .map(|region| region.name.clone())
        .unwrap_or_else(|| "Unknown region".to_string());

    LocationView {
        id: location.id,
        name: location.name.clone(),
        description: location.description.clone(),
        region_name,
        dangerous: location.dangerous,
        scene_image: campaign
            .location_scene_image_for(&location.name)
            .map(str::to_string),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/game/world_map.rs"]
mod tests;
