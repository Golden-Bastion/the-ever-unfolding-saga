use crate::content::definitions::CampaignContent;
use crate::geography::RegionCoordinate;
use crate::model::{Location, Region, RouteDirection, World, WorldRoute};
use crate::spatial::{
    SpatialArea, SpatialAreaBlueprint, SpatialAreaConnection, SpatialEnvironment,
    DEFAULT_MAP_HEIGHT, DEFAULT_MAP_WIDTH,
};

impl CampaignContent {
    pub fn seed_world(&self, world: &mut World) -> usize {
        if world.regions.is_empty() {
            let region_id = world.allocate_id();
            world.regions.push(Region {
                id: region_id,
                name: self.world.region.name.clone(),
                description: self.world.region.description.clone(),
                location_ids: Vec::new(),
                coordinate: Some(RegionCoordinate::ORIGIN),
            });
        }

        let region_id = world
            .regions
            .first()
            .map(|region| region.id)
            .unwrap_or_else(|| {
                let id = world.allocate_id();
                world.regions.push(Region {
                    id,
                    name: self.world.region.name.clone(),
                    description: self.world.region.description.clone(),
                    location_ids: Vec::new(),
                    coordinate: Some(RegionCoordinate::ORIGIN),
                });
                id
            });

        let mut added = 0usize;
        for location in &self.world.locations {
            if world.location_by_name(&location.name).is_none() {
                let id = world.allocate_id();
                world.locations.push(Location {
                    id,
                    name: location.name.clone(),
                    description: location.description.clone(),
                    region_id,
                    dangerous: location.dangerous,
                    corpse_ids: Vec::new(),
                    exits: Vec::new(),
                    spatial_layout: location.spatial_layout.clone(),
                    spatial_environment: location.spatial_environment,
                });
                added += 1;
            }
        }

        let authored_runtime_ids = self
            .world
            .locations
            .iter()
            .filter_map(|location| {
                world
                    .location_by_name(&location.name)
                    .map(|runtime| (location.id.as_str(), runtime.id))
            })
            .collect::<std::collections::HashMap<_, _>>();
        let mut authored_edges = std::collections::BTreeMap::<(u64, u64), (bool, bool)>::new();

        for location in &self.world.locations {
            let Some(source_id) = authored_runtime_ids.get(location.id.as_str()).copied() else {
                continue;
            };
            if let Some(world_location) = world.location_by_name_mut(&location.name) {
                world_location.description = location.description.clone();
                world_location.dangerous = location.dangerous;
                world_location.spatial_layout = location.spatial_layout.clone();
                if location.spatial_environment.is_some() {
                    world_location.spatial_environment = location.spatial_environment;
                }
            }
            let owner_location_key = format!("location.{source_id}");
            for area in &location.spatial_areas {
                let area_id = SpatialArea::id_for_location_and_key(&owner_location_key, &area.id);
                let _ = world.upsert_spatial_area_blueprint(SpatialAreaBlueprint {
                    id: area_id,
                    owner_location_id: source_id,
                    local_key: area.id.clone(),
                    environment: area.environment,
                    layout_id: area.layout_id.clone(),
                    width: area.width,
                    height: area.height,
                    tile_size_mm: area.tile_size_mm,
                    horizontal_offset_x_mm: area.horizontal_offset_x_mm,
                    horizontal_offset_z_mm: area.horizontal_offset_z_mm,
                    floor_level_offset_mm: area.floor_level_offset_mm,
                    entry_position: area.entry_position,
                });
            }
            for connection in &location.spatial_area_connections {
                let source_area_id = SpatialArea::id_for_location_and_key(
                    &owner_location_key,
                    &connection.source_area_id,
                );
                let destination_area_id = SpatialArea::id_for_location_and_key(
                    &owner_location_key,
                    &connection.destination_area_id,
                );
                let _ = world.upsert_spatial_area_connection(SpatialAreaConnection {
                    id: format!("spatial-area-connection.{source_id}.{}", connection.id),
                    owner_location_id: source_id,
                    source_area_id,
                    source_exit_id: connection.source_exit_id.clone(),
                    source_position: connection.source_position,
                    destination_area_id,
                    destination_exit_id: connection.destination_exit_id.clone(),
                    destination_position: connection.destination_position,
                    bidirectional: connection.bidirectional,
                    waypoints: connection.waypoints.clone(),
                });
            }
            for exit_id in &location.exits {
                let Some(target_id) = authored_runtime_ids.get(exit_id.as_str()).copied() else {
                    continue;
                };
                if source_id == target_id {
                    continue;
                }
                let (a, b, from_a) = if source_id < target_id {
                    (source_id, target_id, true)
                } else {
                    (target_id, source_id, false)
                };
                let edge = authored_edges.entry((a, b)).or_insert((false, false));
                if from_a {
                    edge.0 = true;
                } else {
                    edge.1 = true;
                }
            }
        }

        for ((a, b), (a_to_b, b_to_a)) in authored_edges {
            let direction = match (a_to_b, b_to_a) {
                (true, true) => RouteDirection::Bidirectional,
                (true, false) => RouteDirection::AtoB,
                (false, true) => RouteDirection::BtoA,
                (false, false) => continue,
            };
            let route_id = format!("route.content.{a}.{b}");
            if world.route_by_id(&route_id).is_none() {
                world.add_route(WorldRoute::new(route_id, a, b, direction));
            }
        }
        world.rebuild_location_exit_cache();

        if let Some(region) = world
            .regions
            .iter_mut()
            .find(|region| region.id == region_id)
        {
            region.name = self.world.region.name.clone();
            region.description = self.world.region.description.clone();
            region.location_ids = world
                .locations
                .iter()
                .filter(|location| location.region_id == region_id)
                .map(|location| location.id)
                .collect();
        }

        crate::geography::locations::ensure_location_geography(world, Some(self));
        added
    }
    /// Seed calibrated default areas for a newly created world.
    ///
    /// This remains separate from load-time bootstrap so existing saves are
    /// never silently migrated.
    pub fn seed_spatial_areas(&self, world: &mut World) {
        let authored_locations = self
            .world
            .locations
            .iter()
            .map(|location| (location.name.as_str(), location))
            .collect::<std::collections::HashMap<_, _>>();
        for location in world.locations.clone() {
            Self::seed_default_spatial_area(
                world,
                &location,
                authored_locations.get(location.name.as_str()).copied(),
            );
        }
        self.seed_authored_spatial_areas(world);
    }

    fn seed_default_spatial_area(
        world: &mut World,
        location: &Location,
        authored: Option<&crate::content::definitions::LocationContent>,
    ) {
        let default_area =
            authored.and_then(|entry| entry.spatial_areas.iter().find(|area| area.id == "default"));
        let layout_id = default_area
            .and_then(|area| area.layout_id.clone())
            .or_else(|| authored.and_then(|entry| entry.spatial_layout.clone()))
            .or_else(|| location.spatial_layout.clone());
        let environment = default_area
            .map(|area| area.environment)
            .or_else(|| authored.and_then(|entry| entry.spatial_environment))
            .or(location.spatial_environment)
            .unwrap_or(match layout_id.as_deref() {
                Some("shrine_chamber") => SpatialEnvironment::Interior,
                Some("ashen_gate_causeway" | "hollow_market_square") | None => {
                    SpatialEnvironment::Surface
                }
                Some(_) => SpatialEnvironment::Uncalibrated,
            });
        if environment == SpatialEnvironment::Uncalibrated {
            return;
        }
        if let Some(runtime) = world.location_by_id_mut(location.id) {
            runtime.spatial_environment = Some(environment);
        }

        let location_key = format!("location.{}", location.id);
        let area_id = SpatialArea::default_id_for_location_key(&location_key);
        if world.spatial_area_blueprint_by_id(&area_id).is_some()
            || world.spatial_area_by_id(&area_id).is_some()
        {
            return;
        }

        let (width, height, tile_size_mm) = if let Some(area) = default_area {
            (area.width, area.height, area.tile_size_mm)
        } else if environment == SpatialEnvironment::Surface {
            (
                DEFAULT_MAP_WIDTH,
                DEFAULT_MAP_HEIGHT,
                u32::try_from(crate::geography::local_surface::LOCAL_SURFACE_TILE_SIZE_MM)
                    .unwrap_or(4_000),
            )
        } else {
            let (width, height) = if layout_id.as_deref() == Some("shrine_chamber") {
                (32, 24)
            } else {
                (DEFAULT_MAP_WIDTH, DEFAULT_MAP_HEIGHT)
            };
            (width, height, 1_000)
        };
        let blueprint_layout = layout_id.filter(|layout| {
            matches!(
                layout.as_str(),
                "shrine_chamber"
                    | "ashen_gate_causeway"
                    | "hollow_market_square"
                    | "old_shrine_forecourt"
            )
        });
        let _ = world.upsert_spatial_area_blueprint(SpatialAreaBlueprint {
            id: area_id,
            owner_location_id: location.id,
            local_key: "default".to_string(),
            environment,
            layout_id: default_area
                .and_then(|area| area.layout_id.clone())
                .or(blueprint_layout),
            width,
            height,
            tile_size_mm,
            horizontal_offset_x_mm: default_area.map_or(0, |area| area.horizontal_offset_x_mm),
            horizontal_offset_z_mm: default_area.map_or(0, |area| area.horizontal_offset_z_mm),
            floor_level_offset_mm: default_area.map_or(0, |area| area.floor_level_offset_mm),
            entry_position: default_area.and_then(|area| area.entry_position),
        });
    }

    fn seed_authored_spatial_areas(&self, world: &mut World) {
        for location in &self.world.locations {
            let Some(owner_id) = world.location_by_name(&location.name).map(|value| value.id)
            else {
                continue;
            };
            let owner_key = format!("location.{owner_id}");
            for area in &location.spatial_areas {
                let area_id = SpatialArea::id_for_location_and_key(&owner_key, &area.id);
                let _ = world.upsert_spatial_area_blueprint(SpatialAreaBlueprint {
                    id: area_id,
                    owner_location_id: owner_id,
                    local_key: area.id.clone(),
                    environment: area.environment,
                    layout_id: area.layout_id.clone(),
                    width: area.width,
                    height: area.height,
                    tile_size_mm: area.tile_size_mm,
                    horizontal_offset_x_mm: area.horizontal_offset_x_mm,
                    horizontal_offset_z_mm: area.horizontal_offset_z_mm,
                    floor_level_offset_mm: area.floor_level_offset_mm,
                    entry_position: area.entry_position,
                });
            }
        }
        for location in &self.world.locations {
            let Some(owner_id) = world.location_by_name(&location.name).map(|value| value.id)
            else {
                continue;
            };
            let owner_key = format!("location.{owner_id}");
            for connection in &location.spatial_area_connections {
                let source_area_id =
                    SpatialArea::id_for_location_and_key(&owner_key, &connection.source_area_id);
                let destination_area_id = SpatialArea::id_for_location_and_key(
                    &owner_key,
                    &connection.destination_area_id,
                );
                let _ = world.upsert_spatial_area_connection(SpatialAreaConnection {
                    id: format!("spatial-area-connection.{owner_id}.{}", connection.id),
                    owner_location_id: owner_id,
                    source_area_id,
                    source_exit_id: connection.source_exit_id.clone(),
                    source_position: connection.source_position,
                    destination_area_id,
                    destination_exit_id: connection.destination_exit_id.clone(),
                    destination_position: connection.destination_position,
                    bidirectional: connection.bidirectional,
                    waypoints: connection.waypoints.clone(),
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/content/seeding.rs"]
mod tests;
