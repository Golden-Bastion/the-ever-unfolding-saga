//! Renderer-neutral World Map view derived from authoritative world geography
//! and the active character's actual knowledge.
use std::collections::{HashMap, HashSet};

use crate::model::{GameState, Location, QuestObjectiveKind, WorldRoute};
use crate::presentation::{
    LocationView, WorldMapCrossingKind, WorldMapCrossingView, WorldMapNodeView, WorldMapRegionView,
    WorldMapRouteView, WorldMapView,
};

pub(crate) fn build_view(state: &GameState) -> WorldMapView {
    build_view_with_player_position(
        state,
        state
            .character
            .global_spatial_position
            .map(|position| (position.x_mm, position.z_mm)),
    )
}

pub(crate) fn build_view_with_player_position(
    state: &GameState,
    runtime_player_position_mm: Option<(i64, i64)>,
) -> WorldMapView {
    let Some(current) = state.world.location_by_id(state.character.location_id) else {
        return WorldMapView::default();
    };

    let campaign = state
        .campaign_content
        .clone()
        .unwrap_or_else(crate::content::load_campaign_content);
    let tracked_destination_id = tracked_quest_destination_id(state, &campaign);
    let known_route_endpoints = state
        .world
        .routes
        .iter()
        .filter(|route| state.world.is_route_discovered(&route.id))
        .flat_map(|route| [route.location_a_id, route.location_b_id])
        .collect::<HashSet<_>>();
    let region_strata = state
        .world
        .regions
        .iter()
        .map(|region| {
            (
                region.id,
                region.coordinate.map_or(0, |coordinate| coordinate.stratum),
            )
        })
        .collect::<HashMap<_, _>>();
    let location_strata = state
        .world
        .locations
        .iter()
        .map(|location| {
            (
                location.id,
                region_strata.get(&location.region_id).copied().unwrap_or(0),
            )
        })
        .collect::<HashMap<_, _>>();
    let current_stratum = location_strata.get(&current.id).copied().unwrap_or(0);
    let is_in_current_stratum =
        |location_id| location_strata.get(&location_id).copied() == Some(current_stratum);

    let mut nodes = state
        .world
        .locations
        .iter()
        .filter(|location| is_in_current_stratum(location.id))
        .filter(|location| {
            location.id == current.id
                || crate::game::actions::has_visited_location(state, location.id)
                || tracked_destination_id == Some(location.id)
                || known_route_endpoints.contains(&location.id)
        })
        .map(|location| WorldMapNodeView {
            location: location_view(state, location, &campaign),
            anchor: location_anchor(state, location.id),
        })
        .collect::<Vec<_>>();
    nodes.sort_by(|left, right| {
        left.location
            .name
            .cmp(&right.location.name)
            .then_with(|| left.location.id.cmp(&right.location.id))
    });

    // The map is a navigational aid, not a route-discovery oracle. Only routes
    // the character has physically discovered are drawn.
    let mut routes = state
        .world
        .routes
        .iter()
        .filter(|route| {
            state.world.is_route_discovered(&route.id)
                && is_in_current_stratum(route.location_a_id)
                && is_in_current_stratum(route.location_b_id)
        })
        .map(|route| {
            let (path, crossings) = route_geometry(route);
            WorldMapRouteView {
                id: route.id.clone(),
                from_id: route.location_a_id,
                to_id: route.location_b_id,
                path,
                crossings,
            }
        })
        .collect::<Vec<_>>();
    routes.sort_by(|left, right| left.id.cmp(&right.id));

    let player_position_mm = if current_stratum == 0 {
        runtime_player_position_mm
            .or_else(|| {
                state
                    .character
                    .global_spatial_position
                    .map(|position| (position.x_mm, position.z_mm))
            })
            .or_else(|| {
                location_anchor(state, current.id).and_then(|(x, y)| {
                    crate::geography::MacroCoordinate::new(x, y)
                        .surface_reference_position()
                        .map(|position| (position.x_mm, position.z_mm))
                })
            })
    } else {
        None
    };

    let (geography_seed, geography_ruleset_version) =
        match resolve_geography_seed_and_ruleset(state) {
            Some((seed, ruleset)) => (Some(seed), ruleset),
            None => (None, 0),
        };

    WorldMapView {
        current_location: Some(location_view(state, current, &campaign)),
        player_position_mm,
        surface_regions: if current_stratum == 0 {
            surface_regions_for_world(state)
        } else {
            Vec::new()
        },
        nodes,
        routes,
        geography_seed,
        geography_ruleset_version,
    }
}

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

fn location_anchor(state: &GameState, location_id: u64) -> Option<(i64, i64)> {
    state
        .world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)
        .map(|record| (record.anchor.x, record.anchor.y))
}

fn route_geometry(route: &WorldRoute) -> (Vec<(i64, i64)>, Vec<WorldMapCrossingView>) {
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
        .collect::<Vec<_>>();
    let crossings = geography
        .crossings
        .iter()
        .map(|crossing| WorldMapCrossingView {
            x: crossing.coordinate.x,
            y: crossing.coordinate.y,
            kind: map_crossing_kind(crossing.kind),
        })
        .collect::<Vec<_>>();
    (path, crossings)
}

fn map_crossing_kind(kind: crate::geography::routes::RouteCrossingKind) -> WorldMapCrossingKind {
    use crate::geography::routes::RouteCrossingKind as SourceKind;
    match kind {
        SourceKind::MountainPass => WorldMapCrossingKind::MountainPass,
        SourceKind::River => WorldMapCrossingKind::River,
        SourceKind::Lake => WorldMapCrossingKind::Lake,
        SourceKind::Ocean => WorldMapCrossingKind::Ocean,
        SourceKind::UnresolvedWater => WorldMapCrossingKind::UnresolvedWater,
    }
}

fn surface_regions_for_world(state: &GameState) -> Vec<WorldMapRegionView> {
    let mut regions = state
        .world
        .regions
        .iter()
        .filter_map(|region| {
            let coordinate = region.coordinate?;
            if coordinate.stratum != 0 {
                return None;
            }
            Some(WorldMapRegionView {
                region_id: region.id,
                origin_x: coordinate.x * i64::from(crate::geography::REGION_SAMPLE_RESOLUTION),
                origin_y: coordinate.y * i64::from(crate::geography::REGION_SAMPLE_RESOLUTION),
            })
        })
        .collect::<Vec<_>>();
    regions.sort_by_key(|region| region.region_id);
    regions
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
