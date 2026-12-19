//! Renderer-neutral data and deterministic generation for local spatial maps.
//!
//! This module intentionally contains no Bevy types so map generation and state
//! can be tested independently from presentation.

use serde::{de::Error as DeError, Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{HashSet, VecDeque};

use crate::geography::caves::CaveConnectionTarget;
use crate::geography::frontier::{FrontierDirection, FrontierTarget};
use crate::geography::local_surface::{
    LocalSurfaceMap, SurfaceWaterFeature, LOCAL_SURFACE_TILE_SIZE_MM,
};
use crate::geography::rivers::RiverWidthClass;
use crate::geography::routes::RouteProfile;
use crate::geography::MacroCoordinate;
use crate::rng::DeterministicRng;
use crate::spatial_chunks::GlobalSpatialPosition;

pub const LOCAL_MAP_GENERATOR_VERSION: u32 = 16;
pub const SPATIAL_AREA_TRANSFORM_VERSION: u32 = 1;
pub const DEFAULT_MAP_WIDTH: u16 = 64;
pub const DEFAULT_MAP_HEIGHT: u16 = 48;
const MIN_MAP_DIMENSION: u16 = 8;
const MIN_SHRINE_LAYOUT_WIDTH: u16 = 24;
const MAX_MAP_DIMENSION: u16 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    Floor,
    Ash,
    Rubble,
    Sand,
    Water,
    /// A shallow, walkable ford laid across a narrow or medium local river channel.
    Ford,
    /// A walkable bridge laid across a wide or very wide local river channel.
    Bridge,
    Wall,
}

impl Terrain {
    pub fn is_walkable(self) -> bool {
        !matches!(self, Self::Wall | Self::Water)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GridPosition {
    pub x: u16,
    pub y: u16,
}

impl GridPosition {
    pub fn manhattan_distance(self, other: Self) -> u32 {
        u32::from(self.x.abs_diff(other.x)) + u32::from(self.y.abs_diff(other.y))
    }
}

/// Authored movement profile for a persistent local encounter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EncounterMovement {
    #[default]
    Stationary,
    Roaming,
}

/// Bounded local behaviour. Stationary remains the compatibility default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterBehaviour {
    #[serde(default)]
    pub movement: EncounterMovement,
    #[serde(default = "default_encounter_detection_range")]
    pub detection_range: u16,
    #[serde(default = "default_encounter_roaming_radius")]
    pub roaming_radius: u16,
    #[serde(default = "default_encounter_action_interval")]
    pub action_interval_minutes: u32,
}

impl Default for EncounterBehaviour {
    fn default() -> Self {
        Self {
            movement: EncounterMovement::Stationary,
            detection_range: default_encounter_detection_range(),
            roaming_radius: default_encounter_roaming_radius(),
            action_interval_minutes: default_encounter_action_interval(),
        }
    }
}

fn default_encounter_detection_range() -> u16 {
    8
}

fn default_encounter_roaming_radius() -> u16 {
    5
}

fn default_encounter_action_interval() -> u32 {
    3
}

/// Awareness is independent from whether an encounter is capable of roaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EncounterAwareness {
    #[default]
    Unaware,
    Pursuing,
    Searching,
}

/// The kind of persistent world actor occupying a local-map interaction point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialEntityKind {
    Npc,
    Corpse,
}

/// Stable placement for a world-owned actor in a character's local environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialEntityPlacement {
    pub entity_id: u64,
    pub kind: SpatialEntityKind,
    pub position: GridPosition,
}

/// Persistent ownership and local placement for an actor, independent of its
/// narrative location and whether its area is currently materialized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialActorOwnership {
    pub entity_id: u64,
    pub kind: SpatialEntityKind,
    pub area_id: String,
    pub position: GridPosition,
}

/// Lifecycle of a world-persistent spatial encounter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialEncounterStatus {
    Active,
    Defeated,
}

/// An encounter's authoritative local identity, profile, state, and map position.
///
/// The profile is snapshotted when the encounter is first created so campaign
/// or mod content changes cannot silently reroll an encounter already in play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialEncounter {
    pub id: String,
    /// Authored quest identity captured with the profile, independent of later content updates.
    #[serde(default)]
    pub quest_id: Option<String>,
    /// Stable group identity; absent legacy values belong to the default group.
    #[serde(default)]
    pub spawn_group: Option<String>,
    /// Behaviour is snapshotted when the encounter is created.
    #[serde(default)]
    pub behaviour: EncounterBehaviour,
    /// Persistent leash origin for local roaming, relative to `home_area_id`.
    #[serde(default)]
    pub home_position: Option<GridPosition>,
    /// Stable area containing the actor's original roaming home.
    #[serde(default)]
    pub home_area_id: Option<String>,
    #[serde(default)]
    pub awareness: EncounterAwareness,
    /// Last known player tile within `last_known_player_area_id`.
    #[serde(default)]
    pub last_known_player_position: Option<GridPosition>,
    /// Area containing the last position where the player was perceived.
    #[serde(default)]
    pub last_known_player_area_id: Option<String>,
    /// Absolute world minute when this actor may next make one local or area-travel decision.
    #[serde(default)]
    pub next_action_at_minute: u64,
    pub position: GridPosition,
    pub enemy_name: String,
    pub description: String,
    pub current_hp: i32,
    pub max_hp: i32,
    pub power: i32,
    pub trophy_item_name: String,
    pub status: SpatialEncounterStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointOfInterest {
    /// Stable content identifier, independent of display text.
    pub id: String,
    pub position: GridPosition,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub discovered: bool,
    #[serde(default)]
    pub interacted: bool,
    /// Evidence IDs this character must already know before examining the clue.
    /// This is authored content metadata; learned evidence remains character-owned.
    #[serde(default)]
    pub prerequisites: Vec<String>,
    /// At least one alternative evidence ID must be known when this is non-empty.
    #[serde(default)]
    pub any_prerequisites: Vec<String>,
    /// Character-owned conclusions required before this point can be examined.
    #[serde(default)]
    pub conclusion_prerequisites: Vec<String>,
}

/// Campaign-authored discovery data used when a new local map is first created.
/// Existing saved maps retain their already-generated points of interest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialDiscoveryDefinition {
    pub id: String,
    pub title: String,
    pub description: String,
    pub prerequisites: Vec<String>,
    pub any_prerequisites: Vec<String>,
    pub conclusion_prerequisites: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainChange {
    pub position: GridPosition,
    pub terrain: Terrain,
}

/// Static environmental props supported by the first spatial-rendering slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialPropKind {
    Pillar,
    Table,
}

impl SpatialPropKind {
    /// Footprint width measured in local-map cells; props occupy one grid row.
    pub fn footprint_width(self) -> u16 {
        match self {
            Self::Pillar => 1,
            Self::Table => 2,
        }
    }
}

/// Persistent prop anchor. A table's position is the left-most cell of its
/// two-cell footprint; a pillar occupies its single anchor cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialProp {
    pub id: String,
    pub kind: SpatialPropKind,
    pub position: GridPosition,
}

impl SpatialProp {
    pub fn occupies(&self, position: GridPosition) -> bool {
        position.y == self.position.y
            && position.x >= self.position.x
            && position.x < self.position.x.saturating_add(self.kind.footprint_width())
    }

    pub fn footprint_contains(&self, position: GridPosition, map_width: u16) -> bool {
        self.occupies(position) && position.x < map_width
    }
}

/// A canonical boundary between two cardinally adjacent map cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GridEdge {
    pub a: GridPosition,
    pub b: GridPosition,
}

impl GridEdge {
    pub fn new(first: GridPosition, second: GridPosition) -> Option<Self> {
        let distance =
            u32::from(first.x.abs_diff(second.x)) + u32::from(first.y.abs_diff(second.y));
        if distance != 1 {
            return None;
        }

        let (a, b) = if (first.y, first.x) <= (second.y, second.x) {
            (first, second)
        } else {
            (second, first)
        };
        Some(Self { a, b })
    }
}

/// A stable room identity with explicit cell membership for irregular layouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialRoom {
    pub id: String,
    pub cells: Vec<GridPosition>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorState {
    Open,
    #[default]
    Closed,
    Locked,
}

/// An interior door occupies an edge and connects the room containing each endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialDoor {
    pub id: String,
    pub edge: GridEdge,
    pub room_a: String,
    pub room_b: String,
    pub state: DoorState,
}
/// Renderer-neutral semantic category for the physical appearance of a passage.
/// The Bevy adapter maps these categories to temporary visual treatments until
/// dedicated route and cave artwork is available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapExitVisualKind {
    Frontier,
    Trail,
    MountainPass,
    RiverCrossing,
    WaterCrossing,
    MixedRoute,
    UncertainRoute,
    UnclassifiedRoute,
    AreaPassage,
    CaveEntrance,
    VerticalShaft,
    CavePassage,
}

/// A physical local-map transition. Ordinary routes occupy map edges; cave
/// entrances and shafts occupy reachable interior tiles. Destinations are
/// validated against the authoritative world graph before travel is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapExit {
    /// Stable within this local map and independent of destination display text.
    pub id: String,
    /// Authoritative world-route identity. Missing only on pre-route saves.
    #[serde(default)]
    pub route_id: Option<String>,
    /// Physical route classification captured when the passage is reconciled.
    #[serde(default)]
    pub route_profile: Option<RouteProfile>,
    /// Present while this passage points to an unmaterialized adjacent region.
    /// The numeric destination remains zero until a real world location exists.
    #[serde(default)]
    pub frontier: Option<FrontierTarget>,
    /// Deterministic cave connection represented by an interior entrance or shaft.
    /// Kept after materialization so the physical transition retains its identity.
    #[serde(default)]
    pub cave_target: Option<CaveConnectionTarget>,
    pub position: GridPosition,
    pub target_location_id: u64,
}

impl MapExit {
    /// Derive the semantic presentation category without persisting renderer state.
    pub fn visual_kind(&self) -> MapExitVisualKind {
        if let Some(target) = self.cave_target.as_ref() {
            return match target.kind {
                crate::geography::caves::CaveConnectionKind::SurfaceEntrance => {
                    MapExitVisualKind::CaveEntrance
                }
                crate::geography::caves::CaveConnectionKind::VerticalShaft => {
                    MapExitVisualKind::VerticalShaft
                }
                crate::geography::caves::CaveConnectionKind::HorizontalPassage => {
                    MapExitVisualKind::CavePassage
                }
            };
        }
        if self.frontier.is_some() {
            return MapExitVisualKind::Frontier;
        }
        if self.id.starts_with("spatial-area-connection.") {
            return MapExitVisualKind::AreaPassage;
        }
        match self.route_profile.unwrap_or(RouteProfile::Unavailable) {
            RouteProfile::Trail => MapExitVisualKind::Trail,
            RouteProfile::MountainPass => MapExitVisualKind::MountainPass,
            RouteProfile::RiverCrossing => MapExitVisualKind::RiverCrossing,
            RouteProfile::WaterCrossing => MapExitVisualKind::WaterCrossing,
            RouteProfile::Mixed => MapExitVisualKind::MixedRoute,
            RouteProfile::Inconclusive => MapExitVisualKind::UncertainRoute,
            RouteProfile::Unavailable => MapExitVisualKind::UnclassifiedRoute,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapExitSide {
    North,
    East,
    South,
    West,
}

/// A route from this local map to a destination in the persistent world graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapRouteDestination {
    pub route_id: String,
    pub target_location_id: u64,
    pub profile: Option<RouteProfile>,
    pub preferred_side: Option<MapExitSide>,
    /// Exact normalized position along the preferred edge, derived from macro route geometry.
    /// When present, the route is not silently relocated to another compass side.
    pub preferred_edge_offset_q16: Option<u16>,
    /// Matches and upgrades an unresolved frontier passage instead of adding another one.
    pub frontier_id: Option<String>,
}

/// Runtime materialization of a spatial area's regenerated base and persistent state.
/// It is never stored as one flattened LocalMap inside a SpatialArea save.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMap {
    /// Stable campaign/content location ID, not its display name.
    pub location_id: String,
    pub generator_version: u32,
    /// Built-in layout used when the persistent map was first generated.
    /// Optional content metadata; the saved geometry itself remains authoritative.
    #[serde(default)]
    pub layout_id: Option<String>,
    pub seed: u64,
    pub width: u16,
    pub height: u16,
    /// Row-major terrain, with exactly width * height entries.
    pub terrain: Vec<Terrain>,
    pub entry: GridPosition,
    pub points_of_interest: Vec<PointOfInterest>,
    /// Empty when loading a save created before room topology was introduced.
    #[serde(default)]
    pub rooms: Vec<SpatialRoom>,
    /// Empty when loading a save created before interior doors were introduced.
    #[serde(default)]
    pub doors: Vec<SpatialDoor>,
    /// Connected world locations reachable through physical edge or interior passages.
    /// Defaults empty when a map has no world-location passages.
    #[serde(default)]
    pub exits: Vec<MapExit>,
    #[serde(default)]
    pub discovered_tiles: Vec<bool>,
    #[serde(default)]
    pub terrain_changes: Vec<TerrainChange>,
    /// Persistent static props and their collision footprints.
    #[serde(default)]
    pub props: Vec<SpatialProp>,
    /// Runtime projection of world-owned NPCs and searchable remains.
    /// Authoritative area ownership and local tile data live in World.spatial_actor_ownership.
    #[serde(default)]
    pub interactables: Vec<SpatialEntityPlacement>,
    /// Persistent location encounters, including health and defeat state.
    /// Missing data in older saves defaults to no spatial encounter records.
    #[serde(default)]
    pub encounters: Vec<SpatialEncounter>,
}

/// Deterministic world-surface inputs needed to regenerate one outdoor area.
/// This stores provenance, not a copy of its generated terrain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialSurfaceGeneration {
    pub world_seed: u64,
    pub ruleset_version: u32,
    pub anchor: MacroCoordinate,
    /// Metric X offset from the owning location anchor, in millimetres.
    #[serde(default)]
    pub offset_x_mm: i64,
    /// Metric Z offset from the owning location anchor, in millimetres.
    #[serde(default)]
    pub offset_z_mm: i64,
    #[serde(default)]
    pub preferred_river_crossings: Vec<GridPosition>,
}

/// Minimal provenance for regenerating one area's immutable generated base.
/// Mutable world changes are stored separately in SpatialAreaState.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialAreaGeneration {
    pub generator_version: u32,
    /// Stable key originally passed to the generator before the runtime map
    /// received its owning location key.
    pub generation_key: String,
    #[serde(default)]
    pub layout_id: Option<String>,
    /// Seed already derived from the world seed and stable generation key.
    pub seed: u64,
    pub width: u16,
    pub height: u16,
    /// Entry may be authored or adjusted after the deterministic base is generated.
    pub entry_position: GridPosition,
    #[serde(default)]
    pub surface: Option<SpatialSurfaceGeneration>,
}

impl SpatialAreaGeneration {
    fn from_local_map(map: &LocalMap) -> Self {
        Self {
            generator_version: map.generator_version,
            generation_key: map.location_id.clone(),
            layout_id: map.layout_id.clone(),
            seed: map.seed,
            width: map.width,
            height: map.height,
            entry_position: map.entry,
            surface: None,
        }
    }

    fn matches_generator_identity(&self, map: &LocalMap) -> bool {
        self.generator_version == map.generator_version
            && self.layout_id == map.layout_id
            && self.seed == map.seed
            && self.width == map.width
            && self.height == map.height
    }

    pub(crate) fn refresh_from_local_map(&mut self, map: &LocalMap) -> bool {
        let generator_changed = !self.matches_generator_identity(map);
        if generator_changed {
            *self = Self::from_local_map(map);
        } else {
            self.entry_position = map.entry;
        }
        generator_changed
    }

    pub(crate) fn has_surface_generation(&self) -> bool {
        self.surface.is_some()
    }

    pub(crate) fn set_generation_key(&mut self, generation_key: String) {
        self.generation_key = generation_key;
    }

    pub fn set_surface_generation(&mut self, surface: Option<SpatialSurfaceGeneration>) {
        self.surface = surface;
    }

    fn regenerate_base(&self, location_id: &str) -> Result<LocalMap, String> {
        if self.generator_version != LOCAL_MAP_GENERATOR_VERSION {
            return Err(format!(
                "Spatial generator version {} is not supported; this build requires version {}",
                self.generator_version, LOCAL_MAP_GENERATOR_VERSION
            ));
        }
        if self.generation_key.trim().is_empty() {
            return Err("Spatial generation key must not be empty".to_string());
        }
        if !(MIN_MAP_DIMENSION..=MAX_MAP_DIMENSION).contains(&self.width)
            || !(MIN_MAP_DIMENSION..=MAX_MAP_DIMENSION).contains(&self.height)
        {
            return Err(
                "Spatial generation dimensions are outside the supported range".to_string(),
            );
        }
        let config = LocalMapConfig {
            width: self.width,
            height: self.height,
        };
        let mut map = if let Some(surface_generation) = self.surface.as_ref() {
            let surface = LocalSurfaceMap::sample_location_with_offset(
                surface_generation.world_seed,
                surface_generation.ruleset_version,
                surface_generation.anchor,
                self.width,
                self.height,
                surface_generation.offset_x_mm,
                surface_generation.offset_z_mm,
            )
            .ok_or_else(|| {
                "Unable to reconstruct the area's world-surface projection".to_string()
            })?;
            generate_local_map_with_surface_and_crossings_from_seed(
                self.seed,
                self.generation_key.as_str(),
                config,
                &surface,
                &surface_generation.preferred_river_crossings,
            )
        } else {
            generate_local_map_from_seed(
                self.seed,
                self.generation_key.as_str(),
                config,
                self.layout_id.as_deref(),
            )
        };
        map.location_id = location_id.to_string();
        if self.surface.is_some() {
            apply_local_map_layout(&mut map, self.layout_id.as_deref());
        }
        if !map.contains(self.entry_position) || !map.is_walkable(self.entry_position) {
            return Err(
                "Saved spatial entry position is not walkable in the pinned generator".to_string(),
            );
        }
        map.entry = self.entry_position;
        Ok(map)
    }

    fn state_from_local_map(&self, map: &LocalMap) -> Result<SpatialAreaState, String> {
        if !self.matches_generator_identity(map) {
            return Err(
                "Spatial area generator provenance does not match its runtime geometry".to_string(),
            );
        }
        let base = self.regenerate_base(&map.location_id)?;
        if base.terrain.len() != map.terrain.len() {
            return Err(
                "Spatial area terrain dimensions do not match its generated base".to_string(),
            );
        }
        let mut state = SpatialAreaState::from_local_map(map);
        state.terrain_changes = map
            .terrain
            .iter()
            .zip(&base.terrain)
            .enumerate()
            .filter_map(|(index, (terrain, base_terrain))| {
                (terrain != base_terrain).then_some(TerrainChange {
                    position: GridPosition {
                        x: u16::try_from(index % usize::from(self.width)).ok()?,
                        y: u16::try_from(index / usize::from(self.width)).ok()?,
                    },
                    terrain: *terrain,
                })
            })
            .collect();
        Ok(state)
    }

    fn materialize(
        &self,
        state: &SpatialAreaState,
        interactables: Vec<SpatialEntityPlacement>,
        location_id: String,
    ) -> Result<LocalMap, String> {
        let mut map = self.regenerate_base(&location_id)?;
        for change in &state.terrain_changes {
            if change.position.x >= self.width || change.position.y >= self.height {
                continue;
            }
            let index = usize::from(change.position.y)
                .checked_mul(usize::from(self.width))
                .and_then(|row| row.checked_add(usize::from(change.position.x)))
                .ok_or_else(|| "Spatial terrain-change index overflowed".to_string())?;
            if let Some(cell) = map.terrain.get_mut(index) {
                *cell = change.terrain;
            }
        }
        map.points_of_interest = state.points_of_interest.clone();
        map.doors = state.doors.clone();
        map.exits = state.exits.clone();
        map.discovered_tiles = state.discovered_tiles.clone();
        map.terrain_changes = state.terrain_changes.clone();
        map.props = state.props.clone();
        map.interactables = interactables;
        map.encounters = state.encounters.clone();
        Ok(map)
    }
}

/// World-owned mutations and exploration state applied to an area's
/// deterministically regenerated base whenever its runtime LocalMap is materialized.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialAreaState {
    #[serde(default)]
    pub points_of_interest: Vec<PointOfInterest>,
    #[serde(default)]
    pub doors: Vec<SpatialDoor>,
    #[serde(default)]
    pub exits: Vec<MapExit>,
    #[serde(default)]
    pub discovered_tiles: Vec<bool>,
    #[serde(default)]
    pub terrain_changes: Vec<TerrainChange>,
    #[serde(default)]
    pub props: Vec<SpatialProp>,
    #[serde(default)]
    pub encounters: Vec<SpatialEncounter>,
}

impl SpatialAreaState {
    fn from_local_map(map: &LocalMap) -> Self {
        Self {
            points_of_interest: map.points_of_interest.clone(),
            doors: map.doors.clone(),
            exits: map.exits.clone(),
            discovered_tiles: map.discovered_tiles.clone(),
            terrain_changes: map.terrain_changes.clone(),
            props: map.props.clone(),
            encounters: map.encounters.clone(),
        }
    }
}

#[derive(Serialize)]
struct SerializedSpatialArea {
    id: String,
    owner_location_id: Option<u64>,
    /// Narrative location context belongs to the area record, not its generated base.
    location_key: String,
    environment: SpatialEnvironment,
    transform: SpatialAreaTransform,
    generation: SpatialAreaGeneration,
    state: SpatialAreaState,
}

#[derive(Deserialize)]
struct DeserializedSpatialArea {
    id: String,
    owner_location_id: Option<u64>,
    location_key: String,
    environment: SpatialEnvironment,
    transform: SpatialAreaTransform,
    generation: SpatialAreaGeneration,
    state: SpatialAreaState,
}

impl Serialize for SpatialArea {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.environment == SpatialEnvironment::Surface
            && self.transform.tile_size_mm
                == u32::try_from(LOCAL_SURFACE_TILE_SIZE_MM).unwrap_or(4_000)
            && self.geometry.layout_id.is_none()
            && !self.generation.has_surface_generation()
        {
            return Err(serde::ser::Error::custom(
                "surface spatial area is missing deterministic surface-generation provenance",
            ));
        }
        let state = self
            .generation
            .state_from_local_map(&self.geometry)
            .map_err(serde::ser::Error::custom)?;
        SerializedSpatialArea {
            id: self.id.clone(),
            owner_location_id: self.owner_location_id,
            location_key: self.geometry.location_id.clone(),
            environment: self.environment,
            transform: self.transform.clone(),
            state,
            generation: self.generation.clone(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SpatialArea {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let serialized = DeserializedSpatialArea::deserialize(deserializer)?;
        if serialized.environment == SpatialEnvironment::Surface
            && serialized.transform.tile_size_mm
                == u32::try_from(LOCAL_SURFACE_TILE_SIZE_MM).unwrap_or(4_000)
            && serialized.generation.layout_id.is_none()
            && !serialized.generation.has_surface_generation()
        {
            return Err(D::Error::custom(
                "surface spatial area is missing deterministic surface-generation provenance",
            ));
        }
        let generation = serialized.generation;
        let geometry = generation
            .materialize(&serialized.state, Vec::new(), serialized.location_key)
            .map_err(D::Error::custom)?;
        Ok(Self {
            id: serialized.id,
            owner_location_id: serialized.owner_location_id,
            environment: serialized.environment,
            transform: serialized.transform,
            generation,
            geometry,
        })
    }
}

impl PointOfInterest {
    /// Whether the current character has the evidence and conclusions required by this clue.
    pub fn is_available_to(
        &self,
        known_evidence_ids: &[String],
        known_conclusion_ids: &[String],
    ) -> bool {
        self.prerequisites
            .iter()
            .all(|required| known_evidence_ids.iter().any(|known| known == required))
            && (self.any_prerequisites.is_empty()
                || self
                    .any_prerequisites
                    .iter()
                    .any(|required| known_evidence_ids.iter().any(|known| known == required)))
            && self
                .conclusion_prerequisites
                .iter()
                .all(|required| known_conclusion_ids.iter().any(|known| known == required))
    }
}

/// Physical environment represented by one persistent spatial area.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialEnvironment {
    Surface,
    Interior,
    Underground,
    #[default]
    Uncalibrated,
}

/// Authored persistent blueprint for an independently identified area within
/// a named location. Geometry is materialized only when the area is entered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialAreaBlueprint {
    pub id: String,
    pub owner_location_id: u64,
    pub local_key: String,
    pub environment: SpatialEnvironment,
    #[serde(default)]
    pub layout_id: Option<String>,
    pub width: u16,
    pub height: u16,
    pub tile_size_mm: u32,
    #[serde(default)]
    pub horizontal_offset_x_mm: i64,
    #[serde(default)]
    pub horizontal_offset_z_mm: i64,
    #[serde(default)]
    pub floor_level_offset_mm: i64,
    #[serde(default)]
    pub entry_position: Option<GridPosition>,
}

/// Persistent identity of a connector traversal saved between spatial sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialConnectorTravel {
    pub connection_id: String,
    pub reverse: bool,
}

/// Stable physical passage connecting two independently loaded areas owned by
/// the same world location. A reverse passage exists only when bidirectional.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialAreaConnection {
    pub id: String,
    pub owner_location_id: u64,
    pub source_area_id: String,
    pub source_exit_id: String,
    pub source_position: GridPosition,
    pub destination_area_id: String,
    pub destination_exit_id: String,
    pub destination_position: GridPosition,
    #[serde(default)]
    pub bidirectional: bool,
    /// Optional authored global-millimetre centreline bends between the two thresholds.
    /// Empty paths resolve to a direct segment between the transformed area endpoints.
    #[serde(default)]
    pub waypoints: Vec<GlobalSpatialPosition>,
}

/// Persisted transform from local area tiles to the global millimetre lattice.
///
/// The reference tile is normally the area's entry/threshold tile. Its global
/// position is the floor datum; other local tiles are offset by tile_size_mm.
/// floor_level_offset_mm is reserved for explicitly authored storeys and
/// defaults to zero so missing authored offsets never invent additional floors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialAreaTransform {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub reference_tile: Option<GridPosition>,
    #[serde(default)]
    pub reference_global_position: Option<GlobalSpatialPosition>,
    #[serde(default)]
    pub tile_size_mm: u32,
    #[serde(default)]
    pub horizontal_offset_x_mm: i64,
    #[serde(default)]
    pub horizontal_offset_z_mm: i64,
    #[serde(default)]
    pub floor_level_offset_mm: i64,
}

impl SpatialAreaTransform {
    /// Resolve a local tile centre into the area's absolute global position.
    pub fn global_position_at_tile_center(
        &self,
        tile: GridPosition,
    ) -> Option<GlobalSpatialPosition> {
        let reference_tile = self.reference_tile?;
        let reference_global = self.reference_global_position?;
        let tile_size_mm = i64::from(self.tile_size_mm);
        if tile_size_mm == 0 {
            return None;
        }
        let delta_x_mm = i64::from(tile.x)
            .checked_sub(i64::from(reference_tile.x))?
            .checked_mul(tile_size_mm)?;
        let delta_z_mm = i64::from(tile.y)
            .checked_sub(i64::from(reference_tile.y))?
            .checked_mul(tile_size_mm)?;
        Some(GlobalSpatialPosition {
            x_mm: reference_global
                .x_mm
                .checked_add(self.horizontal_offset_x_mm)?
                .checked_add(delta_x_mm)?,
            y_mm: reference_global
                .y_mm
                .checked_add(self.floor_level_offset_mm)?,
            z_mm: reference_global
                .z_mm
                .checked_add(self.horizontal_offset_z_mm)?
                .checked_add(delta_z_mm)?,
        })
    }

    /// Project an absolute world position into this area's tile grid.
    /// Flat interiors and underground areas additionally require the exact
    /// authored floor datum; continuous surfaces ignore physical Y.
    pub fn local_tile_at_global_position(
        &self,
        position: GlobalSpatialPosition,
        width: u16,
        height: u16,
        constrain_floor: bool,
    ) -> Option<GridPosition> {
        if self.tile_size_mm == 0 {
            return None;
        }
        let reference_tile = self.reference_tile?;
        let reference_global = self.reference_global_position?;
        if constrain_floor
            && position.y_mm
                != reference_global
                    .y_mm
                    .checked_add(self.floor_level_offset_mm)?
        {
            return None;
        }
        let tile_size_mm = i64::from(self.tile_size_mm);
        let local_x_offset = position
            .x_mm
            .checked_sub(reference_global.x_mm)?
            .checked_sub(self.horizontal_offset_x_mm)?
            .checked_add(tile_size_mm / 2)?;
        let local_y_offset = position
            .z_mm
            .checked_sub(reference_global.z_mm)?
            .checked_sub(self.horizontal_offset_z_mm)?
            .checked_add(tile_size_mm / 2)?;
        let local_x =
            i64::from(reference_tile.x).checked_add(local_x_offset.div_euclid(tile_size_mm))?;
        let local_y =
            i64::from(reference_tile.y).checked_add(local_y_offset.div_euclid(tile_size_mm))?;
        if local_x < 0 || local_y < 0 || local_x >= i64::from(width) || local_y >= i64::from(height)
        {
            return None;
        }
        Some(GridPosition {
            x: u16::try_from(local_x).ok()?,
            y: u16::try_from(local_y).ok()?,
        })
    }
}

/// Persistent area identity and physical placement. Its runtime LocalMap is
/// regenerated from compact generator provenance and separate mutable state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialArea {
    pub id: String,
    pub owner_location_id: Option<u64>,
    pub environment: SpatialEnvironment,
    pub transform: SpatialAreaTransform,
    /// Compact pinned generator inputs; generated terrain is never serialized.
    pub generation: SpatialAreaGeneration,
    /// Runtime materialization of generation plus world-owned mutable state.
    pub geometry: LocalMap,
}

impl SpatialArea {
    /// Refresh generator inputs and the persisted entry override from runtime geometry.
    pub fn refresh_generation_from_map(&mut self, map: &LocalMap) {
        self.generation.refresh_from_local_map(map);
    }

    /// Stable identity used by the default spatial area for a location.
    pub fn default_id_for_location_key(location_key: &str) -> String {
        format!("spatial-area.{location_key}")
    }

    /// Build a stable independent identity for an authored local area key.
    pub fn id_for_location_and_key(location_key: &str, local_key: &str) -> String {
        if local_key == "default" {
            Self::default_id_for_location_key(location_key)
        } else {
            format!("spatial-area.{location_key}.area.{local_key}")
        }
    }

    /// Fill missing stable identity, environment, and physical transform data.
    /// Existing authored or previously migrated values are preserved.
    pub fn normalize_metadata(
        &mut self,
        world_seed: Option<u64>,
        geography_ruleset_version: u32,
        cave_elevation_model_version: u32,
        anchor: Option<crate::geography::MacroCoordinate>,
        location_layout: Option<&str>,
        location_environment: Option<SpatialEnvironment>,
    ) {
        if self.id.trim().is_empty() {
            self.id = format!("spatial-area.{}", self.geometry.location_id);
        }
        if self.owner_location_id.is_none() {
            self.owner_location_id = self
                .geometry
                .location_id
                .strip_prefix("location.")
                .and_then(|value| value.parse::<u64>().ok());
        }

        let layout_id = self.geometry.layout_id.as_deref().or(location_layout);
        if anchor.is_some_and(|anchor| anchor.stratum < 0) {
            // A negative topology stratum is authoritative: it cannot be an
            // interior or surface area regardless of authored fallback data.
            self.environment = SpatialEnvironment::Underground;
        } else if let Some(environment) = location_environment {
            self.environment = environment;
        } else if layout_id.is_some() {
            // The built-in shrine layout is known to be an interior. Unknown
            // custom layouts remain uncalibrated until their author declares
            // an environment; treating them as surface would invent physics.
            if layout_id == Some("shrine_chamber") {
                self.environment = SpatialEnvironment::Interior;
            } else if self.environment == SpatialEnvironment::Surface
                || self.environment == SpatialEnvironment::Uncalibrated
            {
                self.environment = SpatialEnvironment::Uncalibrated;
            }
        } else if self.environment == SpatialEnvironment::Uncalibrated {
            self.environment = if anchor.is_some() {
                SpatialEnvironment::Surface
            } else {
                SpatialEnvironment::Uncalibrated
            };
        }

        let default_tile_size_mm = match self.environment {
            SpatialEnvironment::Surface if layout_id.is_none() => {
                u32::try_from(LOCAL_SURFACE_TILE_SIZE_MM).unwrap_or(4_000)
            }
            SpatialEnvironment::Surface
            | SpatialEnvironment::Interior
            | SpatialEnvironment::Underground => 1_000,
            SpatialEnvironment::Uncalibrated => 0,
        };

        let generated_reference = world_seed.and_then(|seed| {
            if self.environment == SpatialEnvironment::Uncalibrated {
                return None;
            }
            let anchor = anchor?;
            if anchor.stratum < 0 {
                return crate::geography::cave_elevation::position_for_macro_coordinate_with_version(
                    seed,
                    geography_ruleset_version,
                    cave_elevation_model_version,
                    anchor,
                );
            }
            if anchor.stratum != 0 {
                return None;
            }
            let effective_tile_size_mm = if self.transform.tile_size_mm == 0 {
                default_tile_size_mm
            } else {
                self.transform.tile_size_mm
            };
            if self.environment == SpatialEnvironment::Surface
                && i64::from(effective_tile_size_mm) == LOCAL_SURFACE_TILE_SIZE_MM
            {
                let mut reference = LocalSurfaceMap::sample_location_with_offset(
                    seed,
                    geography_ruleset_version,
                    anchor,
                    self.geometry.width,
                    self.geometry.height,
                    self.transform.horizontal_offset_x_mm,
                    self.transform.horizontal_offset_z_mm,
                )?
                .global_position_at_tile_center(self.geometry.entry.x, self.geometry.entry.y)?;
                reference.x_mm = reference
                    .x_mm
                    .checked_sub(self.transform.horizontal_offset_x_mm)?;
                reference.z_mm = reference
                    .z_mm
                    .checked_sub(self.transform.horizontal_offset_z_mm)?;
                return Some(reference);
            }
            let surface =
                crate::geography::terrain::sample_surface(seed, geography_ruleset_version, anchor)?;
            anchor.surface_position_at_elevation(surface.elevation_q16())
        });

        if self.transform.version == 0 {
            self.transform.version = SPATIAL_AREA_TRANSFORM_VERSION;
        }
        if self.transform.reference_tile.is_none() {
            self.transform.reference_tile = Some(self.geometry.entry);
        }
        if self.transform.reference_global_position.is_none() {
            self.transform.reference_global_position = generated_reference;
        }
        if self.transform.tile_size_mm == 0 {
            self.transform.tile_size_mm = default_tile_size_mm;
        }
        if self.environment == SpatialEnvironment::Uncalibrated {
            // Do not retain an inferred transform from an earlier, overly broad
            // layout classification. It would imply physical semantics that
            // the authored area has not declared.
            self.transform.reference_global_position = None;
            self.transform.tile_size_mm = 0;
        }
    }

    pub fn from_local_map(geometry: LocalMap) -> Self {
        let id = Self::default_id_for_location_key(&geometry.location_id);
        Self::from_local_map_with_id(id, geometry)
    }

    /// Build an area with an identity independent from its owning location.
    pub fn from_local_map_with_id(id: String, geometry: LocalMap) -> Self {
        let owner_location_id = geometry
            .location_id
            .strip_prefix("location.")
            .and_then(|value| value.parse::<u64>().ok());
        let generation = SpatialAreaGeneration::from_local_map(&geometry);
        Self {
            id,
            owner_location_id,
            environment: SpatialEnvironment::Uncalibrated,
            transform: SpatialAreaTransform::default(),
            generation,
            geometry,
        }
    }

    /// Resolve an absolute position to a local tile when it belongs to this area.
    /// Flat interiors and underground areas also require their authored floor datum.
    pub fn local_tile_at_global_position(
        &self,
        position: GlobalSpatialPosition,
    ) -> Option<GridPosition> {
        if self.environment == SpatialEnvironment::Uncalibrated {
            return None;
        }
        self.transform.local_tile_at_global_position(
            position,
            self.geometry.width,
            self.geometry.height,
            self.environment != SpatialEnvironment::Surface,
        )
    }

    /// Whether an absolute position falls within this area's horizontal bounds
    /// and, for flat non-surface areas, its authored floor datum.
    pub fn contains_global_position(&self, position: GlobalSpatialPosition) -> bool {
        self.local_tile_at_global_position(position).is_some()
    }
}

impl From<LocalMap> for SpatialArea {
    fn from(geometry: LocalMap) -> Self {
        Self::from_local_map(geometry)
    }
}

impl std::ops::Deref for SpatialArea {
    type Target = LocalMap;

    fn deref(&self) -> &Self::Target {
        &self.geometry
    }
}

impl std::ops::DerefMut for SpatialArea {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.geometry
    }
}

impl LocalMap {
    pub fn contains(&self, position: GridPosition) -> bool {
        position.x < self.width && position.y < self.height
    }

    pub fn terrain_at(&self, position: GridPosition) -> Option<Terrain> {
        if !self.contains(position) {
            return None;
        }
        self.terrain
            .get(usize::from(position.y) * usize::from(self.width) + usize::from(position.x))
            .copied()
    }

    pub fn room_at(&self, position: GridPosition) -> Option<&SpatialRoom> {
        self.rooms
            .iter()
            .find(|room| room.cells.contains(&position))
    }

    /// Validate stable identities, exclusive room membership, and door boundaries.
    pub fn validate_room_topology(&self) -> Result<(), String> {
        let mut room_ids = HashSet::new();
        let mut occupied = HashSet::new();

        for room in &self.rooms {
            if room.id.trim().is_empty() || !room_ids.insert(room.id.as_str()) {
                return Err("room IDs must be non-empty and unique".into());
            }
            if room.cells.is_empty() {
                return Err(format!("room {} has no cells", room.id));
            }
            for cell in &room.cells {
                if !self.contains(*cell) || !self.is_walkable(*cell) {
                    return Err(format!(
                        "room {} contains an invalid or non-walkable cell",
                        room.id
                    ));
                }
                if !occupied.insert(*cell) {
                    return Err("a map cell belongs to more than one room".into());
                }
            }
        }

        let mut door_ids = HashSet::new();
        let mut door_edges = HashSet::new();
        for door in &self.doors {
            if door.id.trim().is_empty() || !door_ids.insert(door.id.as_str()) {
                return Err("door IDs must be non-empty and unique".into());
            }
            if !door_edges.insert(door.edge) {
                return Err("multiple doors occupy the same grid edge".into());
            }

            let Some(room_a) = self.rooms.iter().find(|room| room.id == door.room_a) else {
                return Err(format!("door {} references a missing first room", door.id));
            };
            let Some(room_b) = self.rooms.iter().find(|room| room.id == door.room_b) else {
                return Err(format!("door {} references a missing second room", door.id));
            };

            if door.room_a == door.room_b
                || GridEdge::new(door.edge.a, door.edge.b) != Some(door.edge)
                || !self.contains(door.edge.a)
                || !self.contains(door.edge.b)
                || !self.is_walkable(door.edge.a)
                || !self.is_walkable(door.edge.b)
                || !room_a.cells.contains(&door.edge.a)
                || !room_b.cells.contains(&door.edge.b)
            {
                return Err(format!(
                    "door {} does not connect its declared adjacent rooms",
                    door.id
                ));
            }
        }

        Ok(())
    }

    pub fn door_at_edge(&self, edge: GridEdge) -> Option<&SpatialDoor> {
        self.doors.iter().find(|door| door.edge == edge)
    }

    pub fn can_cross_edge(&self, from: GridPosition, to: GridPosition) -> bool {
        let Some(edge) = GridEdge::new(from, to) else {
            return false;
        };
        self.door_at_edge(edge)
            .is_none_or(|door| door.state == DoorState::Open)
    }

    pub fn set_door_state(&mut self, id: &str, state: DoorState) -> bool {
        let Some(door) = self.doors.iter_mut().find(|door| door.id == id) else {
            return false;
        };
        if door.state == DoorState::Locked && state != DoorState::Locked {
            return false;
        }
        door.state = state;
        true
    }

    /// Unlock a door without opening it; a later interaction can open it.
    pub fn unlock_door(&mut self, id: &str) -> bool {
        let Some(door) = self.doors.iter_mut().find(|door| door.id == id) else {
            return false;
        };
        if door.state != DoorState::Locked {
            return false;
        }
        door.state = DoorState::Closed;
        true
    }

    pub fn is_walkable(&self, position: GridPosition) -> bool {
        self.terrain_at(position)
            .map(Terrain::is_walkable)
            .unwrap_or(false)
            && !self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
    }

    pub fn set_terrain(&mut self, position: GridPosition, terrain: Terrain) -> bool {
        if !self.contains(position) {
            return false;
        }
        let index = usize::from(position.y) * usize::from(self.width) + usize::from(position.x);
        let Some(cell) = self.terrain.get_mut(index) else {
            return false;
        };
        *cell = terrain;
        if let Some(change) = self
            .terrain_changes
            .iter_mut()
            .find(|change| change.position == position)
        {
            change.terrain = terrain;
        } else {
            self.terrain_changes
                .push(TerrainChange { position, terrain });
        }
        true
    }

    /// Safely edit terrain without overwriting an entry, discovery, passage, actor, room cell, or prop.
    pub fn set_terrain_for_editor(&mut self, position: GridPosition, terrain: Terrain) -> bool {
        if !self.contains(position)
            || self.is_editor_reserved_position(position)
            || self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
        {
            return false;
        }
        self.set_terrain(position, terrain)
    }

    /// Place a prop when its complete footprint fits on free walkable cells.
    pub fn place_prop(
        &mut self,
        id: impl Into<String>,
        kind: SpatialPropKind,
        position: GridPosition,
    ) -> bool {
        let id = id.into();
        if id.trim().is_empty()
            || self.props.iter().any(|prop| prop.id == id)
            || !self.prop_placement_is_valid(kind, position, None)
        {
            return false;
        }
        self.props.push(SpatialProp { id, kind, position });
        true
    }

    /// Move an existing prop after validating its complete destination footprint.
    pub fn move_prop(&mut self, id: &str, position: GridPosition) -> bool {
        let Some(kind) = self
            .props
            .iter()
            .find(|prop| prop.id == id)
            .map(|prop| prop.kind)
        else {
            return false;
        };
        if !self.prop_placement_is_valid(kind, position, Some(id)) {
            return false;
        }
        let Some(prop) = self.props.iter_mut().find(|prop| prop.id == id) else {
            return false;
        };
        prop.position = position;
        true
    }

    /// Remove the prop whose footprint contains the selected cell.
    pub fn remove_prop_at(&mut self, position: GridPosition) -> Option<SpatialProp> {
        if !self.contains(position) {
            return None;
        }
        let index = self
            .props
            .iter()
            .position(|prop| prop.footprint_contains(position, self.width))?;
        Some(self.props.remove(index))
    }

    /// Add a point of interest when its destination is a free, walkable cell.
    /// IDs and titles must be non-empty and IDs must be unique within this map.
    pub fn place_point_of_interest(&mut self, point: PointOfInterest) -> bool {
        if point.id.trim().is_empty()
            || point.title.trim().is_empty()
            || self
                .points_of_interest
                .iter()
                .any(|existing| existing.id == point.id)
            || !self.point_of_interest_placement_is_valid(point.position, None)
        {
            return false;
        }
        self.points_of_interest.push(point);
        true
    }

    /// Move an existing point of interest without changing its discovery state or text.
    pub fn move_point_of_interest(&mut self, id: &str, position: GridPosition) -> bool {
        if !self.points_of_interest.iter().any(|point| point.id == id)
            || !self.point_of_interest_placement_is_valid(position, Some(id))
        {
            return false;
        }
        let Some(point) = self
            .points_of_interest
            .iter_mut()
            .find(|point| point.id == id)
        else {
            return false;
        };
        point.position = position;
        true
    }

    /// Remove the point of interest occupying the selected map cell.
    pub fn remove_point_of_interest_at(
        &mut self,
        position: GridPosition,
    ) -> Option<PointOfInterest> {
        let index = self
            .points_of_interest
            .iter()
            .position(|point| point.position == position)?;
        Some(self.points_of_interest.remove(index))
    }

    /// Resolve a route arrival to the first safe tile just inside its matching
    /// reciprocal passage. For a one-way route with no reciprocal exit, use the
    /// projected macro footprint edge and only choose a tile already reachable
    /// from this map's entry; this never carves or overwrites saved map terrain.
    pub fn route_arrival_position(
        &self,
        route_id: &str,
        source_location_id: u64,
        preferred_side: Option<MapExitSide>,
        preferred_edge_offset_q16: Option<u16>,
    ) -> Option<GridPosition> {
        if let Some(exit) = self.exits.iter().find(|exit| {
            exit.route_id.as_deref() == Some(route_id)
                && exit.target_location_id == source_location_id
        }) {
            let path = walkable_arrival_path(self, exit.position, Some(&exit.id))?;
            return path.get(1).copied().or_else(|| path.first().copied());
        }

        let (Some(side), Some(offset_q16)) = (preferred_side, preferred_edge_offset_q16) else {
            return None;
        };
        edge_positions_near_offset(self, side, offset_q16)
            .into_iter()
            .find_map(|edge| {
                let interior = edge_interior_position(self, edge)?;
                let path = walkable_arrival_path(self, interior, None)?;
                path.first().copied()
            })
    }

    /// Prepare a route arrival on a newly generated map. If no reciprocal exit
    /// exists, carve only non-water terrain along a bounded path from the projected
    /// inbound edge to the map entry. Existing maps should use route_arrival_position
    /// instead so their saved terrain is never rewritten on arrival.
    pub fn prepare_route_arrival_position(
        &mut self,
        route_id: &str,
        source_location_id: u64,
        preferred_side: Option<MapExitSide>,
        preferred_edge_offset_q16: Option<u16>,
    ) -> Option<GridPosition> {
        if let Some(position) = self.route_arrival_position(
            route_id,
            source_location_id,
            preferred_side,
            preferred_edge_offset_q16,
        ) {
            return Some(position);
        }

        let (Some(side), Some(offset_q16)) = (preferred_side, preferred_edge_offset_q16) else {
            return None;
        };
        edge_positions_near_offset(self, side, offset_q16)
            .into_iter()
            .find_map(|edge| {
                let interior = edge_interior_position(self, edge)?;
                if corridor_tile_reserved(self, interior, None) {
                    return None;
                }
                let path = water_safe_passage_corridor(self, interior, None)?;
                let arrival = path.first().copied()?;
                for position in path {
                    carve_generated_floor(self, position);
                }
                Some(arrival)
            })
    }

    /// Add a passage to a real destination in the owning world graph.
    /// The caller supplies valid destination IDs from that graph; this keeps
    /// the renderer-neutral map model from inventing world identities.
    pub fn place_map_exit(&mut self, exit: MapExit, valid_target_location_ids: &[u64]) -> bool {
        let source_id = self.location_entity_id();
        if exit.frontier.is_some()
            || exit.cave_target.is_some()
            || exit.id.trim().is_empty()
            || exit.target_location_id == 0
            || source_id.is_some_and(|source_id| exit.target_location_id == source_id)
            || !valid_target_location_ids.contains(&exit.target_location_id)
            || self.exits.iter().any(|existing| {
                existing.id == exit.id
                    || match (&existing.route_id, &exit.route_id) {
                        (Some(existing), Some(incoming)) => existing == incoming,
                        (None, None) => existing.target_location_id == exit.target_location_id,
                        _ => false,
                    }
            })
            || !self.map_exit_placement_is_valid(exit.position, None)
        {
            return false;
        }

        let side =
            map_exit_side(self, exit.position).expect("validated passage position is on an edge");
        if !carve_exit_corridor(self, exit.position, side, None) {
            return false;
        }
        self.exits.push(exit);
        true
    }

    /// Add an unresolved frontier passage. It is not a world connection yet:
    /// the destination is zero and the stable frontier key is resolved only
    /// when the player physically uses this exit.
    pub fn place_frontier_exit(&mut self, exit: MapExit) -> bool {
        let Some(frontier) = exit.frontier.as_ref() else {
            return false;
        };
        let source_id = self.location_entity_id();
        if frontier.id.trim().is_empty()
            || exit.id.trim().is_empty()
            || exit.target_location_id != 0
            || exit.route_id.is_some()
            || source_id.is_none()
            || self.exits.iter().any(|existing| {
                existing.id == exit.id
                    || existing
                        .frontier
                        .as_ref()
                        .is_some_and(|value| value.id == frontier.id)
            })
            || !self.map_exit_placement_is_valid(exit.position, None)
        {
            return false;
        }
        let Some(side) = map_exit_side(self, exit.position) else {
            return false;
        };
        if !carve_exit_corridor(self, exit.position, side, None) {
            return false;
        }
        self.exits.push(exit);
        true
    }

    /// Whether a calibrated cave endpoint can be placed here, optionally ignoring
    /// the exit being updated in place.
    fn cave_exit_position_is_available(
        &self,
        position: GridPosition,
        ignored_exit_id: Option<&str>,
    ) -> bool {
        self.contains(position)
            && self.is_walkable(position)
            && self.reachable_walkable_positions().contains(&position)
            && position.x > 0
            && position.x < self.width.saturating_sub(1)
            && position.y > 0
            && position.y < self.height.saturating_sub(1)
            && !self.exits.iter().any(|existing| {
                Some(existing.id.as_str()) != ignored_exit_id && existing.position == position
            })
            && !self
                .points_of_interest
                .iter()
                .any(|point| point.position == position)
            && !self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            && !self
                .encounters
                .iter()
                .any(|encounter| encounter.position == position)
            && !self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
    }

    /// Place a deterministic cave entrance or shaft on a reachable interior tile.
    /// Unlike overland passages, cave transitions are not forced onto map edges.
    /// This compatibility form chooses a deterministic reachable tile when no
    /// calibrated source endpoint is available.
    pub fn place_cave_exit(&mut self, exit: MapExit) -> bool {
        self.place_cave_exit_at_resolved_position(exit, None)
    }

    /// Place a cave passage at the exact tile resolved from its physical source
    /// endpoint. The endpoint is rejected rather than silently moved elsewhere.
    pub fn place_cave_exit_at_position(&mut self, exit: MapExit, position: GridPosition) -> bool {
        self.place_cave_exit_at_resolved_position(exit, Some(position))
    }

    fn place_cave_exit_at_resolved_position(
        &mut self,
        mut exit: MapExit,
        preferred_position: Option<GridPosition>,
    ) -> bool {
        let Some(target) = exit.cave_target.as_ref() else {
            return false;
        };
        let source_id = self.location_entity_id();
        if target.id.trim().is_empty()
            || exit.id.trim().is_empty()
            || exit.frontier.is_some()
            || exit
                .route_id
                .as_ref()
                .is_some_and(|id| id.trim().is_empty())
            || (exit.target_location_id == 0 && exit.route_id.is_some())
            || source_id.is_some_and(|id| id == exit.target_location_id)
            || self.exits.iter().any(|existing| {
                existing.id == exit.id
                    || existing
                        .cave_target
                        .as_ref()
                        .is_some_and(|value| value.id == target.id)
                    || (existing.route_id.is_some() && existing.route_id == exit.route_id)
            })
        {
            return false;
        }

        let mut reachable = self.reachable_walkable_positions();
        reachable.retain(|position| {
            (preferred_position.is_some() || *position != self.entry)
                && position.x > 0
                && position.x < self.width.saturating_sub(1)
                && position.y > 0
                && position.y < self.height.saturating_sub(1)
                && !self
                    .exits
                    .iter()
                    .any(|existing| existing.position == *position)
                && !self
                    .points_of_interest
                    .iter()
                    .any(|point| point.position == *position)
                && !self
                    .interactables
                    .iter()
                    .any(|actor| actor.position == *position)
                && !self
                    .encounters
                    .iter()
                    .any(|encounter| encounter.position == *position)
                && !self
                    .props
                    .iter()
                    .any(|prop| prop.footprint_contains(*position, self.width))
        });

        let position = if let Some(preferred_position) = preferred_position {
            if !reachable.contains(&preferred_position) {
                return false;
            }
            preferred_position
        } else {
            let seed = target
                .id
                .bytes()
                .fold(self.seed ^ 0x9e37_79b9_7f4a_7c15, |state, byte| {
                    state.rotate_left(7) ^ u64::from(byte).wrapping_mul(0x100_0000_01b3)
                });
            let Some(position) = reachable.into_iter().max_by_key(|position| {
                let dx = i64::from(position.x) - i64::from(self.entry.x);
                let dy = i64::from(position.y) - i64::from(self.entry.y);
                let distance = (dx * dx + dy * dy) as u64;
                let tie = seed ^ (u64::from(position.x) << 32) ^ u64::from(position.y);
                (distance, tie)
            }) else {
                return false;
            };
            position
        };
        exit.position = position;
        self.exits.push(exit);
        true
    }

    /// Validate an authored area-passage tile against the map's reachable walkable
    /// space and all existing gameplay occupancy.
    pub fn area_connection_position_is_valid(
        &self,
        position: GridPosition,
        ignored_exit_id_prefix: Option<&str>,
    ) -> bool {
        self.contains(position)
            && position != self.entry
            && self.is_walkable(position)
            && self.reachable_walkable_positions().contains(&position)
            && !self.exits.iter().any(|exit| {
                ignored_exit_id_prefix.is_none_or(|prefix| !exit.id.starts_with(prefix))
                    && exit.position == position
            })
            && !self
                .points_of_interest
                .iter()
                .any(|point| point.position == position)
            && !self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            && !self
                .encounters
                .iter()
                .any(|encounter| encounter.position == position)
            && !self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
    }

    fn reachable_walkable_positions(&self) -> Vec<GridPosition> {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::from([self.entry]);
        visited.insert(self.entry);
        while let Some(position) = queue.pop_front() {
            for (dx, dy) in [(0_i32, -1_i32), (1, 0), (0, 1), (-1, 0)] {
                let x = i32::from(position.x) + dx;
                let y = i32::from(position.y) + dy;
                if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
                    continue;
                }
                let next = GridPosition {
                    x: x as u16,
                    y: y as u16,
                };
                let edge = GridEdge::new(position, next).expect("neighbor cells share an edge");
                let blocked_by_door = self
                    .doors
                    .iter()
                    .any(|door| door.edge == edge && door.state != DoorState::Open);
                if self.is_walkable(next) && !blocked_by_door && visited.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        visited.into_iter().collect()
    }

    /// Reposition an existing passage while preserving its destination identity.
    pub fn move_map_exit(&mut self, id: &str, position: GridPosition) -> bool {
        if !self.exits.iter().any(|exit| exit.id == id)
            || !self.map_exit_placement_is_valid(position, Some(id))
        {
            return false;
        }
        let Some(side) = map_exit_side(self, position) else {
            return false;
        };
        if !carve_exit_corridor(self, position, side, Some(id)) {
            return false;
        }
        let Some(exit) = self.exits.iter_mut().find(|exit| exit.id == id) else {
            return false;
        };
        exit.position = position;
        true
    }

    /// Remove the passage occupying the selected edge cell.
    pub fn remove_map_exit_at(&mut self, position: GridPosition) -> Option<MapExit> {
        let index = self
            .exits
            .iter()
            .position(|exit| exit.position == position)?;
        Some(self.exits.remove(index))
    }

    /// Add a persistent encounter to an unoccupied, walkable map cell.
    pub fn place_spatial_encounter(&mut self, encounter: SpatialEncounter) -> bool {
        if encounter.id.trim().is_empty()
            || encounter.enemy_name.trim().is_empty()
            || encounter.trophy_item_name.trim().is_empty()
            || encounter
                .quest_id
                .as_deref()
                .is_some_and(|id| id.trim().is_empty())
            || encounter
                .home_area_id
                .as_deref()
                .is_some_and(|area_id| area_id.trim().is_empty())
            || encounter
                .last_known_player_area_id
                .as_deref()
                .is_some_and(|area_id| area_id.trim().is_empty())
            || encounter.max_hp <= 0
            || encounter.power < 0
            || !(0..=encounter.max_hp).contains(&encounter.current_hp)
            || (encounter.status == SpatialEncounterStatus::Active && encounter.current_hp == 0)
            || (encounter.status == SpatialEncounterStatus::Defeated && encounter.current_hp != 0)
            || self
                .encounters
                .iter()
                .any(|existing| existing.id == encounter.id)
            || !self.encounter_placement_is_valid(encounter.position, None)
        {
            return false;
        }
        self.encounters.push(encounter);
        true
    }

    /// Validate encounter identities, health state, and exclusive map placement.
    pub fn validate_encounters(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut positions = HashSet::new();
        for encounter in &self.encounters {
            if encounter.id.trim().is_empty() || !ids.insert(encounter.id.as_str()) {
                return Err("encounter IDs must be non-empty and unique".into());
            }
            if encounter.enemy_name.trim().is_empty()
                || encounter.trophy_item_name.trim().is_empty()
                || encounter
                    .quest_id
                    .as_deref()
                    .is_some_and(|id| id.trim().is_empty())
                || encounter
                    .spawn_group
                    .as_deref()
                    .is_some_and(|group| group.trim().is_empty())
                || encounter
                    .home_area_id
                    .as_deref()
                    .is_some_and(|area_id| area_id.trim().is_empty())
                || encounter
                    .last_known_player_area_id
                    .as_deref()
                    .is_some_and(|area_id| area_id.trim().is_empty())
                || encounter.max_hp <= 0
                || encounter.power < 0
                || !(0..=encounter.max_hp).contains(&encounter.current_hp)
                || (encounter.status == SpatialEncounterStatus::Active && encounter.current_hp == 0)
                || (encounter.status == SpatialEncounterStatus::Defeated
                    && encounter.current_hp != 0)
            {
                return Err(format!(
                    "encounter {} has invalid profile or health state",
                    encounter.id
                ));
            }
            if !positions.insert(encounter.position)
                || !self.encounter_placement_is_valid(encounter.position, Some(&encounter.id))
            {
                return Err(format!(
                    "encounter {} has an invalid or overlapping placement",
                    encounter.id
                ));
            }
        }
        Ok(())
    }

    /// Place a world-owned actor only when its identity exists in the supplied
    /// sandbox world catalogue.
    pub fn place_spatial_entity(
        &mut self,
        placement: SpatialEntityPlacement,
        valid_entities: &[(u64, SpatialEntityKind)],
    ) -> bool {
        if placement.entity_id == 0
            || !valid_entities.contains(&(placement.entity_id, placement.kind))
            || self
                .interactables
                .iter()
                .any(|existing| existing.entity_id == placement.entity_id)
            || !self.interactable_placement_is_valid(placement.position, None)
        {
            return false;
        }
        self.interactables.push(placement);
        true
    }

    /// Move an existing actor without changing its world-owned identity.
    pub fn move_spatial_entity(
        &mut self,
        entity_id: u64,
        kind: SpatialEntityKind,
        position: GridPosition,
    ) -> bool {
        if !self
            .interactables
            .iter()
            .any(|actor| actor.entity_id == entity_id && actor.kind == kind)
            || !self.interactable_placement_is_valid(position, Some(entity_id))
        {
            return false;
        }
        let Some(actor) = self
            .interactables
            .iter_mut()
            .find(|actor| actor.entity_id == entity_id && actor.kind == kind)
        else {
            return false;
        };
        actor.position = position;
        true
    }

    /// Remove the actor occupying the selected map cell, without deleting the
    /// underlying world entity from the disposable world catalogue.
    pub fn remove_spatial_entity_at(
        &mut self,
        position: GridPosition,
    ) -> Option<SpatialEntityPlacement> {
        let index = self
            .interactables
            .iter()
            .position(|actor| actor.position == position)?;
        Some(self.interactables.remove(index))
    }

    fn location_entity_id(&self) -> Option<u64> {
        self.location_id.strip_prefix("location.")?.parse().ok()
    }

    fn map_exit_placement_is_valid(
        &self,
        position: GridPosition,
        ignored_exit_id: Option<&str>,
    ) -> bool {
        if !self.contains(position)
            || map_exit_side(self, position).is_none()
            || position == self.entry
            || self
                .exits
                .iter()
                .any(|exit| Some(exit.id.as_str()) != ignored_exit_id && exit.position == position)
            || self
                .points_of_interest
                .iter()
                .any(|point| point.position == position)
            || self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            || self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
        {
            return false;
        }

        let Some(corridor) = passage_corridor_positions(self, position, ignored_exit_id) else {
            return false;
        };
        corridor
            .into_iter()
            .filter(|cell| *cell != self.entry && *cell != position)
            .all(|cell| {
                !self
                    .exits
                    .iter()
                    .any(|exit| Some(exit.id.as_str()) != ignored_exit_id && exit.position == cell)
                    && !self
                        .points_of_interest
                        .iter()
                        .any(|point| point.position == cell)
                    && !self
                        .interactables
                        .iter()
                        .any(|actor| actor.position == cell)
                    && !self
                        .props
                        .iter()
                        .any(|prop| prop.footprint_contains(cell, self.width))
            })
    }

    fn interactable_placement_is_valid(
        &self,
        position: GridPosition,
        ignored_entity_id: Option<u64>,
    ) -> bool {
        self.contains(position)
            && self.is_walkable(position)
            && position != self.entry
            && !self
                .points_of_interest
                .iter()
                .any(|point| point.position == position)
            && !self.exits.iter().any(|exit| exit.position == position)
            && !self.interactables.iter().any(|actor| {
                Some(actor.entity_id) != ignored_entity_id && actor.position == position
            })
            && !self
                .encounters
                .iter()
                .any(|encounter| encounter.position == position)
    }

    fn encounter_placement_is_valid(
        &self,
        position: GridPosition,
        ignored_encounter_id: Option<&str>,
    ) -> bool {
        self.contains(position)
            && self.is_walkable(position)
            && position != self.entry
            && !self
                .points_of_interest
                .iter()
                .any(|point| point.position == position)
            && !self.exits.iter().any(|exit| exit.position == position)
            && !self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            && !self.encounters.iter().any(|encounter| {
                Some(encounter.id.as_str()) != ignored_encounter_id
                    && encounter.position == position
            })
    }

    fn encounter_movement_destination_is_valid(
        &self,
        position: GridPosition,
        ignored_encounter_id: Option<&str>,
    ) -> bool {
        self.contains(position)
            && self.is_walkable(position)
            && position != self.entry
            && !self
                .points_of_interest
                .iter()
                .any(|point| point.position == position)
            && !self.exits.iter().any(|exit| exit.position == position)
            && !self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            && !self.encounters.iter().any(|encounter| {
                Some(encounter.id.as_str()) != ignored_encounter_id
                    && encounter.position == position
            })
            && !self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
    }

    fn point_of_interest_placement_is_valid(
        &self,
        position: GridPosition,
        ignored_point_id: Option<&str>,
    ) -> bool {
        self.contains(position)
            && self.terrain_at(position).is_some_and(Terrain::is_walkable)
            && position != self.entry
            && !self.points_of_interest.iter().any(|point| {
                Some(point.id.as_str()) != ignored_point_id && point.position == position
            })
            && !self.exits.iter().any(|exit| exit.position == position)
            && !self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            && !self
                .props
                .iter()
                .any(|prop| prop.footprint_contains(position, self.width))
            && !self
                .encounters
                .iter()
                .any(|encounter| encounter.position == position)
    }

    fn is_editor_reserved_position(&self, position: GridPosition) -> bool {
        position == self.entry
            || self
                .points_of_interest
                .iter()
                .any(|poi| poi.position == position)
            || self.exits.iter().any(|exit| exit.position == position)
            || self
                .interactables
                .iter()
                .any(|actor| actor.position == position)
            || self
                .encounters
                .iter()
                .any(|encounter| encounter.position == position)
            || self.rooms.iter().any(|room| room.cells.contains(&position))
    }

    fn prop_placement_is_valid(
        &self,
        kind: SpatialPropKind,
        position: GridPosition,
        ignored_prop_id: Option<&str>,
    ) -> bool {
        for offset_x in 0..kind.footprint_width() {
            let Some(x) = position.x.checked_add(offset_x) else {
                return false;
            };
            let cell = GridPosition { x, y: position.y };
            if !self.contains(cell)
                || !self.terrain_at(cell).is_some_and(Terrain::is_walkable)
                || self.is_editor_reserved_position(cell)
                || self.props.iter().any(|prop| {
                    Some(prop.id.as_str()) != ignored_prop_id
                        && prop.footprint_contains(cell, self.width)
                })
            {
                return false;
            }
        }
        true
    }

    pub fn mark_tile_discovered(&mut self, position: GridPosition) -> bool {
        if !self.contains(position) {
            return false;
        }
        let expected_len = usize::from(self.width) * usize::from(self.height);
        if self.discovered_tiles.len() != expected_len {
            self.discovered_tiles.resize(expected_len, false);
        }
        let index = usize::from(position.y) * usize::from(self.width) + usize::from(position.x);
        self.discovered_tiles[index] = true;
        true
    }

    pub fn is_tile_discovered(&self, position: GridPosition) -> bool {
        if !self.contains(position) {
            return false;
        }
        let index = usize::from(position.y) * usize::from(self.width) + usize::from(position.x);
        self.discovered_tiles.get(index).copied().unwrap_or(false)
    }

    pub fn point_of_interest(&self, id: &str) -> Option<&PointOfInterest> {
        self.points_of_interest.iter().find(|poi| poi.id == id)
    }

    pub fn point_of_interest_mut(&mut self, id: &str) -> Option<&mut PointOfInterest> {
        self.points_of_interest.iter_mut().find(|poi| poi.id == id)
    }

    /// Whether an encounter can move one cardinal tile without crossing
    /// blocked terrain, occupied cells, or a closed/locked door.
    pub fn can_move_spatial_encounter_to(
        &self,
        encounter_id: &str,
        destination: GridPosition,
    ) -> bool {
        let Some(current) = self
            .encounters
            .iter()
            .find(|encounter| encounter.id == encounter_id)
            .map(|encounter| encounter.position)
        else {
            return false;
        };
        current.manhattan_distance(destination) == 1
            && self.encounter_movement_destination_is_valid(destination, Some(encounter_id))
            && self.can_cross_edge(current, destination)
    }

    /// Whether an encounter can cross the final edge into an authored passage.
    /// This checks door state without allowing the actor to occupy the exit tile.
    pub fn can_reach_spatial_encounter_passage(
        &self,
        encounter_id: &str,
        passage_position: GridPosition,
    ) -> bool {
        let Some(current) = self
            .encounters
            .iter()
            .find(|encounter| encounter.id == encounter_id)
            .map(|encounter| encounter.position)
        else {
            return false;
        };
        current.manhattan_distance(passage_position) == 1
            && self.contains(passage_position)
            && self.is_walkable(passage_position)
            && self.can_cross_edge(current, passage_position)
    }

    /// Find the nearest unoccupied walkable tile reachable from an authored
    /// passage endpoint. The endpoint itself remains reserved for the passage.
    pub fn nearest_spatial_encounter_arrival_position(
        &self,
        passage_position: GridPosition,
    ) -> Option<GridPosition> {
        if !self.contains(passage_position) || !self.is_walkable(passage_position) {
            return None;
        }
        let mut pending = VecDeque::from([passage_position]);
        let mut visited = HashSet::from([passage_position]);
        while let Some(position) = pending.pop_front() {
            let neighbours = [
                position
                    .y
                    .checked_sub(1)
                    .map(|y| GridPosition { x: position.x, y }),
                position
                    .x
                    .checked_add(1)
                    .map(|x| GridPosition { x, y: position.y }),
                position
                    .y
                    .checked_add(1)
                    .map(|y| GridPosition { x: position.x, y }),
                position
                    .x
                    .checked_sub(1)
                    .map(|x| GridPosition { x, y: position.y }),
            ];
            for next in neighbours.into_iter().flatten() {
                if !self.contains(next)
                    || !self.can_cross_edge(position, next)
                    || !visited.insert(next)
                    || !self.encounter_movement_destination_is_valid(next, None)
                {
                    continue;
                }
                return Some(next);
            }
        }
        None
    }

    /// Move an encounter one legal cardinal step while preserving its identity.
    pub fn move_spatial_encounter(
        &mut self,
        encounter_id: &str,
        destination: GridPosition,
    ) -> bool {
        if !self.can_move_spatial_encounter_to(encounter_id, destination) {
            return false;
        }
        let Some(encounter) = self
            .encounters
            .iter_mut()
            .find(|encounter| encounter.id == encounter_id)
        else {
            return false;
        };
        encounter.position = destination;
        true
    }

    /// Return the first step on a shortest valid local path that brings an
    /// encounter next to the target tile. The target tile itself is never
    /// occupied, and every traversed edge honours door state.
    pub fn next_spatial_encounter_step_toward(
        &self,
        encounter_id: &str,
        target: GridPosition,
    ) -> Option<GridPosition> {
        let start = self
            .encounters
            .iter()
            .find(|encounter| encounter.id == encounter_id)?
            .position;
        if start.manhattan_distance(target) <= 1 {
            return None;
        }

        let mut pending = VecDeque::from([(start, start)]);
        let mut visited = HashSet::from([start]);
        while let Some((position, first_step)) = pending.pop_front() {
            let neighbours = [
                position
                    .y
                    .checked_sub(1)
                    .map(|y| GridPosition { x: position.x, y }),
                position
                    .x
                    .checked_add(1)
                    .map(|x| GridPosition { x, y: position.y }),
                position
                    .y
                    .checked_add(1)
                    .map(|y| GridPosition { x: position.x, y }),
                position
                    .x
                    .checked_sub(1)
                    .map(|x| GridPosition { x, y: position.y }),
            ];
            for next in neighbours.into_iter().flatten() {
                if next == target
                    || !self.encounter_movement_destination_is_valid(next, Some(encounter_id))
                    || !self.can_cross_edge(position, next)
                    || !visited.insert(next)
                {
                    continue;
                }
                let first = if position == start { next } else { first_step };
                if next.manhattan_distance(target) <= 1 {
                    return Some(first);
                }
                pending.push_back((next, first));
            }
        }
        None
    }
}

/// Character-specific state for the currently active local exploration session.
/// This is deliberately separate from LocalMap, which belongs to the world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorationSession {
    /// Owning narrative/world location, retained for gameplay context.
    pub location_id: String,
    /// Stable spatial-area identity; one location may own several areas.
    #[serde(default)]
    pub area_id: String,
    pub position: GridPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalMapConfig {
    pub width: u16,
    pub height: u16,
}

impl Default for LocalMapConfig {
    fn default() -> Self {
        Self {
            width: DEFAULT_MAP_WIDTH,
            height: DEFAULT_MAP_HEIGHT,
        }
    }
}

impl LocalMapConfig {
    fn normalized(self) -> Self {
        Self {
            width: self.width.clamp(MIN_MAP_DIMENSION, MAX_MAP_DIMENSION),
            height: self.height.clamp(MIN_MAP_DIMENSION, MAX_MAP_DIMENSION),
        }
    }
}

/// Generate a deterministic bounded map from a world seed and stable location
/// identity. A guaranteed corridor connects the entry and the initial point of
/// interest, even when random terrain would otherwise block the route.
pub fn generate_local_map(
    world_seed: u64,
    location_id: impl Into<String>,
    config: LocalMapConfig,
) -> LocalMap {
    generate_local_map_with_layout(world_seed, location_id, config, None)
}

/// Generate a local map using an optional content-selected built-in layout.
/// Unknown layout identifiers safely fall back to procedural terrain and props.
pub fn generate_local_map_with_layout(
    world_seed: u64,
    location_id: impl Into<String>,
    config: LocalMapConfig,
    layout: Option<&str>,
) -> LocalMap {
    let location_id = location_id.into();
    let seed = local_map_seed(world_seed, &location_id);
    generate_local_map_from_seed(seed, location_id, config, layout)
}

/// Regenerate a base map from its already-derived deterministic seed.
fn generate_local_map_from_seed(
    seed: u64,
    location_id: impl Into<String>,
    config: LocalMapConfig,
    layout: Option<&str>,
) -> LocalMap {
    let location_id = location_id.into();
    let config = config.normalized();
    let mut rng = DeterministicRng::new(seed);
    let width = config.width;
    let height = config.height;
    let layout_id = match layout {
        Some("shrine_chamber") if width >= MIN_SHRINE_LAYOUT_WIDTH && height >= 12 => {
            Some("shrine_chamber".to_string())
        }
        Some("ashen_gate_causeway" | "hollow_market_square")
            if width >= DEFAULT_MAP_WIDTH && height >= 16 =>
        {
            layout.map(str::to_string)
        }
        _ => None,
    };
    let entry = GridPosition {
        x: 1,
        y: height / 2,
    };
    let poi_position = GridPosition {
        x: width - 2,
        y: 1 + rng.gen_range(0..usize::from(height - 2)) as u16,
    };
    let mut terrain = Vec::with_capacity(usize::from(width) * usize::from(height));

    for y in 0..height {
        for x in 0..width {
            let position = GridPosition { x, y };
            let tile = if x == 0 || y == 0 || x == width - 1 || y == height - 1 {
                Terrain::Wall
            } else {
                match rng.gen_range(0..12) {
                    0 | 1 => Terrain::Wall,
                    2 | 3 => Terrain::Rubble,
                    4 | 5 => Terrain::Ash,
                    _ => Terrain::Floor,
                }
            };
            let index = usize::from(y) * usize::from(width) + usize::from(x);
            debug_assert_eq!(terrain.len(), index);
            terrain.push(if position == entry || position == poi_position {
                Terrain::Floor
            } else {
                tile
            });
        }
    }

    // Carve an L-shaped corridor, making the first discovery reachable for all
    // generated dimensions and seeds.
    let corridor_y = entry.y;
    for x in entry.x..=poi_position.x {
        let index = usize::from(corridor_y) * usize::from(width) + usize::from(x);
        terrain[index] = Terrain::Floor;
    }
    let (from_y, to_y) = if corridor_y <= poi_position.y {
        (corridor_y, poi_position.y)
    } else {
        (poi_position.y, corridor_y)
    };
    for y in from_y..=to_y {
        let index = usize::from(y) * usize::from(width) + usize::from(poi_position.x);
        terrain[index] = Terrain::Floor;
    }

    let discovered_tiles = vec![false; terrain.len()];
    let mut map = LocalMap {
        location_id: location_id.clone(),
        generator_version: LOCAL_MAP_GENERATOR_VERSION,
        layout_id,
        seed,
        width,
        height,
        terrain,
        entry,
        points_of_interest: vec![PointOfInterest {
            id: format!("{location_id}.poi.initial_discovery"),
            position: poi_position,
            title: "Unsettling Remains".to_string(),
            description: "Something here resists the passage of time.".to_string(),
            discovered: false,
            interacted: false,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        }],
        exits: Vec::new(),
        discovered_tiles,
        terrain_changes: Vec::new(),
        props: Vec::new(),
        interactables: Vec::new(),
        encounters: Vec::new(),
        rooms: Vec::new(),
        doors: Vec::new(),
    };
    populate_generated_props(&mut map, &mut rng);
    match map.layout_id.as_deref() {
        Some("shrine_chamber") => apply_shrine_chamber(&mut map),
        Some("ashen_gate_causeway") => apply_ashen_gate_causeway(&mut map),
        Some("hollow_market_square") => apply_hollow_market_square(&mut map),
        _ => {}
    }
    map
}

/// Generate an open outdoor map from the location's sampled macro-geography.
///
/// Authored layouts and established saved maps use their own geometry paths.
/// This function only affects a newly generated generic outdoor map. It replaces
/// prototype room obstacles and the artificial perimeter wall with broad terrain,
/// removes indoor furniture props, and relocates the entry/discovery point into
/// the same reachable land component when water divides the footprint. Map bounds
/// remain hard movement limits; connected world routes provide physical exits.
pub fn generate_local_map_with_surface(
    world_seed: u64,
    location_id: impl Into<String>,
    config: LocalMapConfig,
    surface: &LocalSurfaceMap,
) -> LocalMap {
    generate_local_map_with_surface_and_crossings(world_seed, location_id, config, surface, &[])
}

/// Generate an outdoor map while preferring local river crossings near persisted
/// route-bank intersections that fall inside this location's macro footprint.
pub fn generate_local_map_with_surface_and_crossings(
    world_seed: u64,
    location_id: impl Into<String>,
    config: LocalMapConfig,
    surface: &LocalSurfaceMap,
    preferred_river_crossings: &[GridPosition],
) -> LocalMap {
    let location_id = location_id.into();
    let seed = local_map_seed(world_seed, &location_id);
    generate_local_map_with_surface_and_crossings_from_seed(
        seed,
        location_id,
        config,
        surface,
        preferred_river_crossings,
    )
}

/// Regenerate a surface area from pinned world-surface inputs and the area's seed.
fn generate_local_map_with_surface_and_crossings_from_seed(
    seed: u64,
    location_id: impl Into<String>,
    config: LocalMapConfig,
    surface: &LocalSurfaceMap,
    preferred_river_crossings: &[GridPosition],
) -> LocalMap {
    let mut map = generate_local_map_from_seed(seed, location_id, config, None);
    let fallback = map.clone();
    map.props.clear();

    for y in 0..map.height {
        for x in 0..map.width {
            let terrain = surface
                .sample_at_tile(x, y)
                .map(local_surface_terrain)
                .unwrap_or(Terrain::Floor);
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = terrain;
        }
    }

    // Keep macro-route requirements authoritative while making local river
    // geography physically traversable wherever a complete crossing fits.
    place_river_crossings(
        &mut map,
        |position| {
            surface
                .sample_at_tile(position.x, position.y)
                .and_then(|sample| sample.river_width())
        },
        preferred_river_crossings,
    );

    let mut walkable = (1..map.height.saturating_sub(1))
        .flat_map(|y| (1..map.width.saturating_sub(1)).map(move |x| GridPosition { x, y }))
        .filter(|position| map.is_walkable(*position))
        .collect::<Vec<_>>();
    if walkable.is_empty() {
        return fallback;
    }

    let preferred_entry = GridPosition {
        x: 1,
        y: map.height / 2,
    };
    walkable.sort_by_key(|position| {
        let dx = i32::from(position.x) - i32::from(preferred_entry.x);
        let dy = i32::from(position.y) - i32::from(preferred_entry.y);
        (dx * dx + dy * dy, position.x, position.y)
    });
    map.entry = walkable[0];

    let preferred_discovery_y = map
        .points_of_interest
        .first()
        .map(|point| point.position.y)
        .unwrap_or(map.height / 2);
    let mut reachable = reachable_walkable_tiles(&map)
        .into_iter()
        .filter(|position| *position != map.entry)
        .collect::<Vec<_>>();
    reachable.sort_by(|left, right| {
        right
            .x
            .cmp(&left.x)
            .then_with(|| {
                left.y
                    .abs_diff(preferred_discovery_y)
                    .cmp(&right.y.abs_diff(preferred_discovery_y))
            })
            .then_with(|| left.y.cmp(&right.y))
    });
    if let Some(discovery) = map.points_of_interest.first_mut() {
        discovery.position = reachable.first().copied().unwrap_or(map.entry);
    }

    map
}

/// Select a safe local crossing for each distinct route target on a river component.
/// Each target prefers its nearest complete cardinal bank-to-bank run. Intersecting
/// spans keep both runs and share their common tiles. Components
/// without route targets retain one generic crossing. Lakes, ocean, partial channels,
/// and channels that reach the map edge are never turned into crossings.
fn place_river_crossings(
    map: &mut LocalMap,
    river_width_at: impl Fn(GridPosition) -> Option<RiverWidthClass>,
    preferred_crossings: &[GridPosition],
) {
    let width = usize::from(map.width);
    let tile_count = width.saturating_mul(usize::from(map.height));
    if width < 3 || map.height < 3 || map.terrain.len() != tile_count {
        return;
    }

    let mut river_widths = vec![None; tile_count];
    for y in 0..map.height {
        for x in 0..map.width {
            let position = GridPosition { x, y };
            let index = usize::from(y) * width + usize::from(x);
            if map.terrain[index] == Terrain::Water {
                river_widths[index] = river_width_at(position);
            }
        }
    }

    // Diagonal contacts belong to one river component, but a traversable
    // crossing itself must follow cardinal grid movement.
    let mut component_ids = vec![None; tile_count];
    let mut component_count = 0_usize;
    for start in 0..tile_count {
        if river_widths[start].is_none() || component_ids[start].is_some() {
            continue;
        }
        component_ids[start] = Some(component_count);
        let mut pending = VecDeque::from([start]);
        while let Some(index) = pending.pop_front() {
            let x = (index % width) as i32;
            let y = (index / width) as i32;
            for dy in -1_i32..=1 {
                for dx in -1_i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let next_x = x + dx;
                    let next_y = y + dy;
                    if next_x < 0
                        || next_y < 0
                        || next_x >= i32::from(map.width)
                        || next_y >= i32::from(map.height)
                    {
                        continue;
                    }
                    let next = next_y as usize * width + next_x as usize;
                    if river_widths[next].is_some() && component_ids[next].is_none() {
                        component_ids[next] = Some(component_count);
                        pending.push_back(next);
                    }
                }
            }
        }
        component_count += 1;
    }
    if component_count == 0 {
        return;
    }
    let preferred_by_component = preferred_river_crossings_by_component(
        &river_widths,
        &component_ids,
        component_count,
        map.width,
        map.height,
        preferred_crossings,
    );

    let mut best = preferred_by_component
        .iter()
        .map(|targets| {
            (0..targets.len().max(1))
                .map(|_| None::<RiverCrossingCandidate>)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut crossing_search = RiverCrossingSearch {
        map,
        river_widths: &river_widths,
        component_ids: &component_ids,
        best: &mut best,
        preferred_by_component: &preferred_by_component,
    };

    // Search horizontal bank-to-bank runs.
    for y in 1..map.height.saturating_sub(1) {
        let mut x = 2_u16;
        while x < map.width.saturating_sub(1) {
            let index = usize::from(y) * width + usize::from(x);
            if river_widths[index].is_none() {
                x += 1;
                continue;
            }
            let bank_before = GridPosition { x: x - 1, y };
            let before_index = usize::from(y) * width + usize::from(bank_before.x);
            if river_widths[before_index].is_some() || !map.is_walkable(bank_before) {
                while x < map.width.saturating_sub(1)
                    && river_widths[usize::from(y) * width + usize::from(x)].is_some()
                {
                    x += 1;
                }
                continue;
            }
            let mut tiles = Vec::new();
            while x < map.width.saturating_sub(1)
                && river_widths[usize::from(y) * width + usize::from(x)].is_some()
            {
                tiles.push(GridPosition { x, y });
                x += 1;
            }
            if x < map.width.saturating_sub(1) {
                let bank_after = GridPosition { x, y };
                crossing_search.consider(tiles, (bank_before, bank_after), 0);
            }
        }
    }

    // Search vertical bank-to-bank runs.
    for x in 1..map.width.saturating_sub(1) {
        let mut y = 2_u16;
        while y < map.height.saturating_sub(1) {
            let index = usize::from(y) * width + usize::from(x);
            if river_widths[index].is_none() {
                y += 1;
                continue;
            }
            let bank_before = GridPosition { x, y: y - 1 };
            let before_index = usize::from(bank_before.y) * width + usize::from(x);
            if river_widths[before_index].is_some() || !map.is_walkable(bank_before) {
                while y < map.height.saturating_sub(1)
                    && river_widths[usize::from(y) * width + usize::from(x)].is_some()
                {
                    y += 1;
                }
                continue;
            }
            let mut tiles = Vec::new();
            while y < map.height.saturating_sub(1)
                && river_widths[usize::from(y) * width + usize::from(x)].is_some()
            {
                tiles.push(GridPosition { x, y });
                y += 1;
            }
            if y < map.height.saturating_sub(1) {
                let bank_after = GridPosition { x, y };
                crossing_search.consider(tiles, (bank_before, bank_after), 1);
            }
        }
    }

    for component_candidates in best {
        for candidate in component_candidates.into_iter().flatten() {
            let crossing_terrain = match candidate.width {
                RiverWidthClass::Narrow | RiverWidthClass::Medium => Terrain::Ford,
                RiverWidthClass::Wide | RiverWidthClass::VeryWide => Terrain::Bridge,
            };
            for position in candidate.tiles {
                let index = usize::from(position.y) * width + usize::from(position.x);
                let tile = &mut map.terrain[index];
                // Distinct crossings may meet on a narrow bend. Keep every
                // selected bank-to-bank span, and never downgrade a bridge.
                if *tile != Terrain::Bridge || crossing_terrain == Terrain::Bridge {
                    *tile = crossing_terrain;
                }
            }
        }
    }
}

#[derive(Debug)]
struct RiverCrossingCandidate {
    tiles: Vec<GridPosition>,
    width: RiverWidthClass,
    axis_order: u8,
    preference_distance: Option<u32>,
}

struct RiverCrossingSearch<'a> {
    map: &'a LocalMap,
    river_widths: &'a [Option<RiverWidthClass>],
    component_ids: &'a [Option<usize>],
    best: &'a mut [Vec<Option<RiverCrossingCandidate>>],
    preferred_by_component: &'a [Vec<GridPosition>],
}

impl RiverCrossingSearch<'_> {
    fn consider(
        &mut self,
        tiles: Vec<GridPosition>,
        banks: (GridPosition, GridPosition),
        axis_order: u8,
    ) {
        let (bank_before, bank_after) = banks;
        if tiles.is_empty()
            || !self.map.is_walkable(bank_before)
            || !self.map.is_walkable(bank_after)
        {
            return;
        }
        let width = usize::from(self.map.width);
        let first = tiles[0];
        let first_index = usize::from(first.y) * width + usize::from(first.x);
        let Some(component_id) = self.component_ids[first_index] else {
            return;
        };
        if tiles.iter().any(|position| {
            self.component_ids[usize::from(position.y) * width + usize::from(position.x)]
                != Some(component_id)
        }) {
            return;
        }
        let Some(crossing_width) = tiles
            .iter()
            .filter_map(|position| {
                self.river_widths[usize::from(position.y) * width + usize::from(position.x)]
            })
            .max_by_key(|width| river_width_rank(*width))
        else {
            return;
        };

        let preferred_targets = self
            .preferred_by_component
            .get(component_id)
            .cloned()
            .unwrap_or_default();
        if preferred_targets.is_empty() {
            self.consider_for_target(component_id, 0, tiles, crossing_width, axis_order, None);
        } else {
            for (target_index, target) in preferred_targets.into_iter().enumerate() {
                self.consider_for_target(
                    component_id,
                    target_index,
                    tiles.clone(),
                    crossing_width,
                    axis_order,
                    Some(target),
                );
            }
        }
    }

    fn consider_for_target(
        &mut self,
        component_id: usize,
        target_index: usize,
        tiles: Vec<GridPosition>,
        width: RiverWidthClass,
        axis_order: u8,
        target: Option<GridPosition>,
    ) {
        let preference_distance = target.map(|target| {
            tiles
                .iter()
                .map(|position| {
                    let dx = i32::from(position.x) - i32::from(target.x);
                    let dy = i32::from(position.y) - i32::from(target.y);
                    (dx * dx + dy * dy) as u32
                })
                .min()
                .unwrap_or(u32::MAX)
        });
        let candidate = RiverCrossingCandidate {
            tiles,
            width,
            axis_order,
            preference_distance,
        };
        let candidate_key = river_crossing_candidate_key(&candidate);
        let Some(best) = self
            .best
            .get_mut(component_id)
            .and_then(|candidates| candidates.get_mut(target_index))
        else {
            return;
        };
        let replace = best
            .as_ref()
            .is_none_or(|current| candidate_key < river_crossing_candidate_key(current));
        if replace {
            *best = Some(candidate);
        }
    }
}

fn river_crossing_candidate_key(
    candidate: &RiverCrossingCandidate,
) -> (bool, u32, usize, u16, u16, u8) {
    (
        candidate.preference_distance.is_none(),
        candidate.preference_distance.unwrap_or_default(),
        candidate.tiles.len(),
        candidate.tiles[0].y,
        candidate.tiles[0].x,
        candidate.axis_order,
    )
}

fn preferred_river_crossings_by_component(
    river_widths: &[Option<RiverWidthClass>],
    component_ids: &[Option<usize>],
    component_count: usize,
    map_width: u16,
    map_height: u16,
    preferred_crossings: &[GridPosition],
) -> Vec<Vec<GridPosition>> {
    let width = usize::from(map_width);
    let mut selected = vec![Vec::new(); component_count];
    let mut targets = preferred_crossings.to_vec();
    targets.sort_by_key(|position| (position.y, position.x));
    targets.dedup();

    for target in targets {
        let mut nearest = None::<(u32, u16, u16, usize)>;
        let min_x = target.x.saturating_sub(2);
        let max_x = target.x.saturating_add(2).min(map_width.saturating_sub(1));
        let min_y = target.y.saturating_sub(2);
        let max_y = target.y.saturating_add(2).min(map_height.saturating_sub(1));
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let index = usize::from(y) * width + usize::from(x);
                let Some(component_id) = component_ids.get(index).copied().flatten() else {
                    continue;
                };
                if river_widths.get(index).copied().flatten().is_none() {
                    continue;
                }
                let dx = i32::from(x) - i32::from(target.x);
                let dy = i32::from(y) - i32::from(target.y);
                let distance = (dx * dx + dy * dy) as u32;
                let candidate = (distance, y, x, component_id);
                if nearest.is_none_or(|current| candidate < current) {
                    nearest = Some(candidate);
                }
            }
        }
        if let Some((_, _, _, component_id)) = nearest {
            selected[component_id].push(target);
        }
    }

    for targets in &mut selected {
        targets.sort_by_key(|position| (position.y, position.x));
        targets.dedup();
    }
    selected
}

fn river_width_rank(width: RiverWidthClass) -> u8 {
    match width {
        RiverWidthClass::Narrow => 0,
        RiverWidthClass::Medium => 1,
        RiverWidthClass::Wide => 2,
        RiverWidthClass::VeryWide => 3,
    }
}

fn local_surface_terrain(sample: crate::geography::local_surface::LocalSurfaceSample) -> Terrain {
    match sample.water() {
        SurfaceWaterFeature::Ocean | SurfaceWaterFeature::Lake => Terrain::Water,
        SurfaceWaterFeature::Land => match sample.biome() {
            crate::geography::climate::Biome::Coast | crate::geography::climate::Biome::Desert => {
                Terrain::Sand
            }
            crate::geography::climate::Biome::Alpine => Terrain::Rubble,
            _ if sample.is_mountain_barrier() => Terrain::Rubble,
            _ => Terrain::Floor,
        },
    }
}

/// Overlay the first authored room template. The chamber is intentionally
/// compact and sits above the guaranteed east-west corridor, so entry-to-POI
/// and edge-passage routes remain clear. Layout geometry is renderer-neutral.
fn apply_shrine_chamber(map: &mut LocalMap) {
    // The chamber remains a compact authored landmark within the larger outdoor space.
    if map.width < MIN_SHRINE_LAYOUT_WIDTH || map.height < 12 {
        return;
    }

    let left = 2_u16;
    let right = 7_u16;
    let top = 2_u16;
    let bottom = 7_u16;
    let doorway_x = 5_u16;

    // Remove random props that overlap any part of the authored room.
    map.props.retain(|prop| {
        let prop_right_exclusive = prop.position.x.saturating_add(prop.kind.footprint_width());
        !(prop.position.y >= top
            && prop.position.y <= bottom
            && prop.position.x <= right
            && prop_right_exclusive > left)
    });

    for y in top..=bottom {
        for x in left..=right {
            let position = GridPosition { x, y };
            let doorway = position.x == doorway_x && position.y == bottom;
            let boundary = x == left || x == right || y == top || y == bottom;
            let terrain = if doorway {
                Terrain::Floor
            } else if boundary {
                Terrain::Wall
            } else {
                Terrain::Floor
            };
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = terrain;
        }
    }

    let approach_tile = GridPosition {
        x: doorway_x,
        y: bottom + 1,
    };
    if map.contains(approach_tile) {
        map.props.retain(|prop| !prop.occupies(approach_tile));
        let index =
            usize::from(approach_tile.y) * usize::from(map.width) + usize::from(approach_tile.x);
        map.terrain[index] = Terrain::Floor;
    }

    map.props.push(SpatialProp {
        id: format!("{}.room.pillar", map.location_id),
        kind: SpatialPropKind::Pillar,
        position: GridPosition { x: 3, y: 5 },
    });
    map.props.push(SpatialProp {
        id: format!("{}.room.table", map.location_id),
        kind: SpatialPropKind::Table,
        position: GridPosition { x: 5, y: 5 },
    });

    let chamber_id = format!("{}.room.chamber", map.location_id);
    let approach_id = format!("{}.room.approach", map.location_id);
    let chamber_cells = (top + 1..bottom)
        .flat_map(|y| (left + 1..right).map(move |x| GridPosition { x, y }))
        .chain([GridPosition {
            x: doorway_x,
            y: bottom,
        }])
        .filter(|position| map.is_walkable(*position))
        .collect::<Vec<_>>();
    let approach_cells = (bottom + 1..map.height - 1)
        .flat_map(|y| (1..map.width - 1).map(move |x| GridPosition { x, y }))
        .filter(|position| map.is_walkable(*position))
        .collect::<Vec<_>>();
    map.rooms = vec![
        SpatialRoom {
            id: chamber_id.clone(),
            cells: chamber_cells,
        },
        SpatialRoom {
            id: approach_id.clone(),
            cells: approach_cells,
        },
    ];
    map.doors = vec![SpatialDoor {
        id: format!("{}.door.chamber_threshold", map.location_id),
        edge: GridEdge::new(
            GridPosition {
                x: doorway_x,
                y: bottom,
            },
            GridPosition {
                x: doorway_x,
                y: bottom + 1,
            },
        )
        .expect("shrine threshold cells are adjacent"),
        room_a: chamber_id,
        room_b: approach_id,
        state: DoorState::Open,
    }];
}

/// Build the Ashen Gate approach and road beyond its broken towers.
/// The open threshold keeps the connected route usable while still making
/// the gate a real, closable room boundary for traversal and camera framing.
fn apply_ashen_gate_causeway(map: &mut LocalMap) {
    let gate_x = map.width / 2;
    let gate_y = map.entry.y;

    map.props.clear();
    for y in 1..map.height - 1 {
        for x in 1..map.width - 1 {
            let terrain = if (u32::from(x) * 3 + u32::from(y) * 5) % 13 == 0 {
                Terrain::Rubble
            } else {
                Terrain::Ash
            };
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = terrain;
        }
    }

    // The gate wall separates the western approach from the dead road.
    // Its only opening is the explicit grid-edge doorway at the road.
    for y in 1..map.height - 1 {
        let index = usize::from(y) * usize::from(map.width) + usize::from(gate_x);
        map.terrain[index] = if y == gate_y {
            Terrain::Floor
        } else {
            Terrain::Wall
        };
    }
    map.terrain[usize::from(gate_y) * usize::from(map.width) + usize::from(gate_x - 1)] =
        Terrain::Floor;

    // Broken masonry around the gate's two tower bases. The clear road remains
    // on the entry row and the side of the gate remains traversable.
    let tower_stones = [
        (gate_x - 4, 3),
        (gate_x - 3, 3),
        (gate_x - 4, 4),
        (gate_x + 3, 3),
        (gate_x + 4, 3),
        (gate_x + 4, 4),
    ];
    for (x, y) in tower_stones {
        let position = GridPosition { x, y };
        if map.contains(position) {
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = Terrain::Wall;
        }
    }

    let western_room = format!("{}.room.gate_approach", map.location_id);
    let eastern_room = format!("{}.room.dead_road", map.location_id);
    let western_cells = (1..gate_x)
        .flat_map(|x| (1..map.height - 1).map(move |y| GridPosition { x, y }))
        .filter(|position| map.is_walkable(*position))
        .collect();
    let eastern_cells = (gate_x..map.width - 1)
        .flat_map(|x| (1..map.height - 1).map(move |y| GridPosition { x, y }))
        .filter(|position| map.is_walkable(*position))
        .collect();

    map.rooms = vec![
        SpatialRoom {
            id: western_room.clone(),
            cells: western_cells,
        },
        SpatialRoom {
            id: eastern_room.clone(),
            cells: eastern_cells,
        },
    ];
    map.doors = vec![SpatialDoor {
        id: format!("{}.door.cracked_gate", map.location_id),
        edge: GridEdge::new(
            GridPosition {
                x: gate_x - 1,
                y: gate_y,
            },
            GridPosition {
                x: gate_x,
                y: gate_y,
            },
        )
        .expect("gate threshold cells are adjacent"),
        room_a: western_room,
        room_b: eastern_room,
        state: DoorState::Open,
    }];
}

/// Build the abandoned market court. Existing table and pillar assets are used
/// as first-pass stall counters and unlit lantern posts; dedicated market art
/// can replace these through the existing mod-aware asset paths later.
fn apply_hollow_market_square(map: &mut LocalMap) {
    let gate_x = map.width / 5;
    let gate_y = map.entry.y;

    map.props.clear();
    for y in 1..map.height - 1 {
        for x in 1..map.width - 1 {
            let terrain = if y == gate_y {
                Terrain::Floor
            } else if (u32::from(x) * 7 + u32::from(y) * 3) % 11 == 0 {
                Terrain::Rubble
            } else {
                Terrain::Ash
            };
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = terrain;
        }
    }

    // A broken arcade wall marks the threshold from the approach into the
    // market square. The threshold stays open and every graph exit routes to it.
    for y in 1..map.height - 1 {
        let index = usize::from(y) * usize::from(map.width) + usize::from(gate_x);
        map.terrain[index] = if y == gate_y {
            Terrain::Floor
        } else {
            Terrain::Wall
        };
    }

    let stall_positions = [
        (map.width * 35 / 100, map.height * 25 / 100),
        (map.width * 50 / 100, map.height * 25 / 100),
        (map.width * 65 / 100, map.height * 25 / 100),
        (map.width * 35 / 100, map.height * 70 / 100),
        (map.width * 50 / 100, map.height * 70 / 100),
        (map.width * 65 / 100, map.height * 70 / 100),
    ];
    for (index, (x, y)) in stall_positions.into_iter().enumerate() {
        let position = GridPosition { x, y };
        if map.contains(position) && x + SpatialPropKind::Table.footprint_width() < map.width {
            map.props.push(SpatialProp {
                id: format!("{}.market.stall.{}", map.location_id, index + 1),
                kind: SpatialPropKind::Table,
                position,
            });
        }
    }

    for (index, position) in [
        GridPosition {
            x: map.width * 42 / 100,
            y: map.height * 38 / 100,
        },
        GridPosition {
            x: map.width * 58 / 100,
            y: map.height * 58 / 100,
        },
    ]
    .into_iter()
    .enumerate()
    {
        if map.contains(position) && map.terrain_at(position).is_some_and(Terrain::is_walkable) {
            map.props.push(SpatialProp {
                id: format!("{}.market.unlit_lantern.{}", map.location_id, index + 1),
                kind: SpatialPropKind::Pillar,
                position,
            });
        }
    }

    let approach_room = format!("{}.room.market_approach", map.location_id);
    let market_room = format!("{}.room.market_court", map.location_id);
    let approach_cells = (1..gate_x)
        .flat_map(|x| (1..map.height - 1).map(move |y| GridPosition { x, y }))
        .filter(|position| map.is_walkable(*position))
        .collect();
    let market_cells = (gate_x..map.width - 1)
        .flat_map(|x| (1..map.height - 1).map(move |y| GridPosition { x, y }))
        .filter(|position| map.is_walkable(*position))
        .collect();

    map.rooms = vec![
        SpatialRoom {
            id: approach_room.clone(),
            cells: approach_cells,
        },
        SpatialRoom {
            id: market_room.clone(),
            cells: market_cells,
        },
    ];
    map.doors = vec![SpatialDoor {
        id: format!("{}.door.market_arch", map.location_id),
        edge: GridEdge::new(
            GridPosition {
                x: gate_x - 1,
                y: gate_y,
            },
            GridPosition {
                x: gate_x,
                y: gate_y,
            },
        )
        .expect("market threshold cells are adjacent"),
        room_a: approach_room,
        room_b: market_room,
        state: DoorState::Open,
    }];
}

/// Build the roofless shrine's exterior forecourt around one open threshold.
/// The threshold occupies the centre tile so its global position can coincide
/// exactly with the interior chamber's authored doorway.
fn apply_old_shrine_forecourt(map: &mut LocalMap) {
    if map.width < 24 || map.height < 16 {
        return;
    }

    let centre_x = map.width / 2;
    let threshold_y = map.height / 2;
    let facade_start = 3_u16;
    let facade_end = map.width - 4;

    map.props.clear();
    map.rooms.clear();
    map.doors.clear();

    // Keep a clear, walkable approach through the roofless structure.
    for y in 2..map.height - 1 {
        let index = usize::from(y) * usize::from(map.width) + usize::from(centre_x);
        map.terrain[index] = Terrain::Floor;
    }

    // The surviving facade frames one open doorway; side returns read as
    // broken masonry without creating alternate passages through the wall.
    for x in facade_start..=facade_end {
        let index = usize::from(threshold_y) * usize::from(map.width) + usize::from(x);
        map.terrain[index] = if x == centre_x {
            Terrain::Floor
        } else {
            Terrain::Wall
        };
    }
    for y in threshold_y.saturating_sub(2)..=(threshold_y + 3).min(map.height - 2) {
        for x in [facade_start, facade_end] {
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = Terrain::Wall;
        }
    }

    // The forecourt path widens outside the doorway while preserving a clear
    // central crossing tile.
    for y in threshold_y + 1..map.height - 1 {
        for x in centre_x.saturating_sub(1)..=(centre_x + 1).min(map.width - 2) {
            let index = usize::from(y) * usize::from(map.width) + usize::from(x);
            map.terrain[index] = if x == centre_x {
                Terrain::Floor
            } else {
                Terrain::Rubble
            };
        }
    }
}

/// Overlay a supported authored layout onto a map whose terrain was generated
/// from the global surface. The sampled surface remains the physical height and
/// collision authority; this function supplies the authored local topology.
pub(crate) fn apply_local_map_layout(map: &mut LocalMap, layout: Option<&str>) -> bool {
    let layout_id = match layout {
        Some("shrine_chamber") if map.width >= MIN_SHRINE_LAYOUT_WIDTH && map.height >= 12 => {
            "shrine_chamber"
        }
        Some("ashen_gate_causeway") if map.width >= DEFAULT_MAP_WIDTH && map.height >= 16 => {
            "ashen_gate_causeway"
        }
        Some("hollow_market_square") if map.width >= DEFAULT_MAP_WIDTH && map.height >= 16 => {
            "hollow_market_square"
        }
        Some("old_shrine_forecourt") if map.width >= 24 && map.height >= 16 => {
            "old_shrine_forecourt"
        }
        _ => return false,
    };
    map.layout_id = Some(layout_id.to_string());
    match layout_id {
        "shrine_chamber" => apply_shrine_chamber(map),
        "ashen_gate_causeway" => apply_ashen_gate_causeway(map),
        "hollow_market_square" => apply_hollow_market_square(map),
        "old_shrine_forecourt" => apply_old_shrine_forecourt(map),
        _ => return false,
    }
    true
}

fn authored_gate_barrier_x(map: &LocalMap) -> Option<u16> {
    match map.layout_id.as_deref() {
        Some("ashen_gate_causeway") => Some(map.width / 2),
        Some("hollow_market_square") => Some(map.width / 5),
        _ => None,
    }
}

/// Return route waypoints that preserve the authored threshold instead of
/// cutting a new corridor through its wall when map-edge passages are added.
fn authored_gate_exit_waypoints(
    map: &LocalMap,
    exit: GridPosition,
    side: usize,
) -> Option<Vec<GridPosition>> {
    let barrier_x = authored_gate_barrier_x(map)?;
    let market_side_x = barrier_x + 1;
    match side {
        0 => Some(vec![
            GridPosition {
                x: exit.x,
                y: map.entry.y,
            },
            GridPosition {
                x: market_side_x,
                y: map.entry.y,
            },
            map.entry,
        ]),
        2 | 3 if exit.x >= barrier_x => {
            let edge_y = if side == 2 { 1 } else { map.height - 2 };
            Some(vec![
                GridPosition {
                    x: market_side_x,
                    y: edge_y,
                },
                GridPosition {
                    x: market_side_x,
                    y: map.entry.y,
                },
                map.entry,
            ])
        }
        _ => None,
    }
}

/// Add a sparse deterministic set of props outside the guaranteed
/// entry-to-discovery route. Props are persisted and are not regenerated for
/// an already established local map.
fn populate_generated_props(map: &mut LocalMap, rng: &mut DeterministicRng) {
    let target_count = (usize::from(map.width) * usize::from(map.height) / 96).clamp(1, 24);

    for index in 0..target_count {
        let mut kind = if index % 2 == 0 {
            SpatialPropKind::Pillar
        } else {
            SpatialPropKind::Table
        };
        let mut candidates = prop_candidates(map, kind);
        if candidates.is_empty() && kind == SpatialPropKind::Table {
            kind = SpatialPropKind::Pillar;
            candidates = prop_candidates(map, kind);
        }
        if candidates.is_empty() {
            break;
        }

        let position = candidates[rng.gen_range(0..candidates.len())];
        map.props.push(SpatialProp {
            id: format!("{}.prop.{index}", map.location_id),
            kind,
            position,
        });
    }
}

fn reachable_walkable_tiles(map: &LocalMap) -> HashSet<GridPosition> {
    let mut reachable = HashSet::new();
    if !map.is_walkable(map.entry) {
        return reachable;
    }

    let mut pending = VecDeque::from([map.entry]);
    reachable.insert(map.entry);
    while let Some(position) = pending.pop_front() {
        for (dx, dy) in [(0_i32, -1_i32), (1, 0), (0, 1), (-1, 0)] {
            let x = i32::from(position.x) + dx;
            let y = i32::from(position.y) + dy;
            if x < 0 || y < 0 || x >= i32::from(map.width) || y >= i32::from(map.height) {
                continue;
            }
            let neighbour = GridPosition {
                x: x as u16,
                y: y as u16,
            };
            if map.is_walkable(neighbour) && reachable.insert(neighbour) {
                pending.push_back(neighbour);
            }
        }
    }
    reachable
}

/// Replace the prototype discovery with campaign-authored discoveries on a
/// newly generated map. Positions are selected deterministically from reachable
/// walkable cells and avoid the entry, exits, props, and existing actors.
/// Empty definitions leave the legacy fallback intact for older/base content.
pub fn apply_authored_spatial_discoveries(
    map: &mut LocalMap,
    definitions: &[SpatialDiscoveryDefinition],
) -> usize {
    if definitions.is_empty() {
        return 0;
    }

    let fallback_id = format!("{}.poi.initial_discovery", map.location_id);
    let fallback = map
        .points_of_interest
        .iter()
        .find(|poi| poi.id == fallback_id)
        .cloned();
    map.points_of_interest.retain(|poi| poi.id != fallback_id);

    let mut candidates = reachable_walkable_tiles(map)
        .into_iter()
        .filter(|position| *position != map.entry)
        .filter(|position| position.x.abs_diff(map.entry.x) + position.y.abs_diff(map.entry.y) >= 5)
        .filter(|position| {
            !map.exits.iter().any(|exit| exit.position == *position)
                && !map
                    .interactables
                    .iter()
                    .any(|actor| actor.position == *position)
                && !map
                    .points_of_interest
                    .iter()
                    .any(|poi| poi.position == *position)
        })
        .collect::<Vec<_>>();
    candidates.sort_by_key(|position| (position.y, position.x));

    let mut rng = DeterministicRng::new(map.seed ^ 0xA076_1D64_78BD_642F);
    let mut placed_positions = Vec::new();

    for definition in definitions {
        if candidates.is_empty() {
            break;
        }

        let spaced_candidates = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                placed_positions.iter().all(|placed: &GridPosition| {
                    candidate.x.abs_diff(placed.x) + candidate.y.abs_diff(placed.y) >= 3
                })
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let eligible = if spaced_candidates.is_empty() {
            (0..candidates.len()).collect::<Vec<_>>()
        } else {
            spaced_candidates
        };
        let selected = eligible[rng.gen_range(0..eligible.len())];
        let position = candidates.swap_remove(selected);
        placed_positions.push(position);
        map.points_of_interest.push(PointOfInterest {
            id: definition.id.clone(),
            position,
            title: definition.title.clone(),
            description: definition.description.clone(),
            discovered: false,
            interacted: false,
            prerequisites: definition.prerequisites.clone(),
            any_prerequisites: definition.any_prerequisites.clone(),
            conclusion_prerequisites: definition.conclusion_prerequisites.clone(),
        });
    }

    if placed_positions.is_empty() {
        if let Some(fallback) = fallback {
            map.points_of_interest.push(fallback);
        }
    }

    placed_positions.len()
}

/// Add missing NPC/corpse placements without moving any placement already
/// persisted on the local map. Candidate selection is stable for a map seed
/// and entity ID, and avoids terrain, props, exits, points of interest, and
/// other placed entities. Only cells reachable from the entry are considered.
/// Snapshot of the authored encounter profile used when materializing a
/// persistent encounter on a local map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialEncounterDefinition {
    pub id: String,
    pub quest_id: Option<String>,
    pub spawn_group: Option<String>,
    pub enemy_name: String,
    pub description: String,
    pub max_hp: i32,
    pub power: i32,
    pub trophy_item_name: String,
}

/// Add one persistent encounter to a map. Candidate cells are chosen
/// deterministically from the map seed and encounter identity, and must be
/// reachable without overlapping existing authored or persistent content.
pub fn ensure_spatial_encounter(
    map: &mut LocalMap,
    id: String,
    enemy_name: String,
    description: String,
    max_hp: i32,
    power: i32,
    trophy_item_name: String,
) -> bool {
    ensure_spatial_encounter_avoiding(
        map,
        SpatialEncounterDefinition {
            id,
            quest_id: None,
            spawn_group: None,
            enemy_name,
            description,
            max_hp,
            power,
            trophy_item_name,
        },
        None,
    )
}

/// As above, while reserving the character's current saved tile when first
/// materializing an encounter on a previously explored map.
pub fn ensure_spatial_encounter_avoiding(
    map: &mut LocalMap,
    definition: SpatialEncounterDefinition,
    avoid_position: Option<GridPosition>,
) -> bool {
    let SpatialEncounterDefinition {
        id,
        quest_id,
        spawn_group,
        enemy_name,
        description,
        max_hp,
        power,
        trophy_item_name,
    } = definition;
    if id.trim().is_empty()
        || enemy_name.trim().is_empty()
        || description.trim().is_empty()
        || trophy_item_name.trim().is_empty()
        || quest_id.as_deref().is_some_and(|id| id.trim().is_empty())
        || spawn_group
            .as_deref()
            .is_some_and(|group| group.trim().is_empty())
        || max_hp <= 0
        || power < 0
        || map.encounters.iter().any(|encounter| encounter.id == id)
    {
        return false;
    }
    let reachable = reachable_walkable_tiles(map);
    let candidates = (1..map.height.saturating_sub(1))
        .flat_map(|y| (1..map.width.saturating_sub(1)).map(move |x| GridPosition { x, y }))
        .filter(|position| reachable.contains(position))
        .filter(|position| position.x.abs_diff(map.entry.x) + position.y.abs_diff(map.entry.y) >= 2)
        .filter(|position| Some(*position) != avoid_position)
        .filter(|position| map.encounter_placement_is_valid(*position, None))
        .filter(|position| {
            !map.props
                .iter()
                .any(|prop| prop.footprint_contains(*position, map.width))
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return false;
    }

    let offset = stable_text_hash(&id) as usize % candidates.len();
    let position = (0..candidates.len())
        .map(|step| candidates[(offset + step) % candidates.len()])
        .find(|position| map.encounter_placement_is_valid(*position, None));
    let Some(position) = position else {
        return false;
    };

    map.place_spatial_encounter(SpatialEncounter {
        id,
        quest_id,
        spawn_group,
        position,
        enemy_name,
        description,
        current_hp: max_hp,
        max_hp,
        power,
        trophy_item_name,
        status: SpatialEncounterStatus::Active,
        behaviour: EncounterBehaviour::default(),
        home_position: Some(position),
        home_area_id: None,
        awareness: EncounterAwareness::Unaware,
        last_known_player_position: None,
        last_known_player_area_id: None,
        next_action_at_minute: 0,
    })
}

fn stable_text_hash(value: &str) -> u64 {
    value.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn ensure_spatial_entity_placements(map: &mut LocalMap, entities: &[(u64, SpatialEntityKind)]) {
    let mut entities = entities.to_vec();
    entities.sort_by_key(|(entity_id, kind)| {
        (*entity_id, matches!(*kind, SpatialEntityKind::Corpse) as u8)
    });

    let reachable = reachable_walkable_tiles(map);
    for (entity_id, kind) in entities {
        if map
            .interactables
            .iter()
            .any(|placement| placement.entity_id == entity_id && placement.kind == kind)
        {
            continue;
        }

        let candidates = (1..map.height.saturating_sub(1))
            .flat_map(|y| (1..map.width.saturating_sub(1)).map(move |x| GridPosition { x, y }))
            .filter(|position| reachable.contains(position))
            .filter(|position| {
                position.x.abs_diff(map.entry.x) + position.y.abs_diff(map.entry.y) >= 2
            })
            .filter(|position| {
                !map.points_of_interest
                    .iter()
                    .any(|poi| poi.position == *position)
            })
            .filter(|position| !map.exits.iter().any(|exit| exit.position == *position))
            .filter(|position| {
                !map.interactables
                    .iter()
                    .any(|placement| placement.position == *position)
            })
            .filter(|position| {
                !map.encounters
                    .iter()
                    .any(|encounter| encounter.position == *position)
            })
            .collect::<Vec<_>>();

        if candidates.is_empty() {
            continue;
        }
        let start = (map.seed.wrapping_add(entity_id.wrapping_mul(0x9E37_79B9))
            % candidates.len() as u64) as usize;
        let position = candidates[start];
        map.interactables.push(SpatialEntityPlacement {
            entity_id,
            kind,
            position,
        });
    }
}

/// Project the map's persistent world-owned actor placements into global surface
/// coordinates. The caller is responsible for invoking this only for generic
/// outdoor maps with a calibrated surface projection.
/// Project persistent area placements into global millimetre coordinates.
pub fn project_spatial_area_entity_global_positions(
    area: &SpatialArea,
) -> Vec<(u64, SpatialEntityKind, GlobalSpatialPosition)> {
    let mut positions = area
        .geometry
        .interactables
        .iter()
        .filter_map(|placement| {
            area.transform
                .global_position_at_tile_center(placement.position)
                .map(|position| (placement.entity_id, placement.kind, position))
        })
        .collect::<Vec<_>>();
    positions.sort_by_key(|(entity_id, kind, _)| {
        (*entity_id, matches!(*kind, SpatialEntityKind::Corpse) as u8)
    });
    positions
}

/// Reconcile actor placements against a calibrated local-to-global area transform.
/// Interior/underground areas constrain the physical floor datum; continuous
/// surface areas can disable that constraint while retaining authored offsets.
pub fn reconcile_spatial_area_entity_placements(
    map: &mut LocalMap,
    entities: &[(u64, SpatialEntityKind, Option<GlobalSpatialPosition>)],
    transform: &SpatialAreaTransform,
) {
    reconcile_spatial_area_entity_placements_with_floor_constraint(map, entities, transform, true);
}

pub fn reconcile_spatial_area_entity_placements_with_floor_constraint(
    map: &mut LocalMap,
    entities: &[(u64, SpatialEntityKind, Option<GlobalSpatialPosition>)],
    transform: &SpatialAreaTransform,
    constrain_floor: bool,
) {
    if transform.tile_size_mm == 0
        || transform.reference_tile.is_none()
        || transform.reference_global_position.is_none()
    {
        return;
    }

    let mut entities = entities.to_vec();
    entities.sort_by_key(|(entity_id, kind, _)| {
        (*entity_id, matches!(*kind, SpatialEntityKind::Corpse) as u8)
    });

    let mut legacy_entities = Vec::new();
    for (entity_id, kind, global_position) in entities {
        let Some(global_position) = global_position else {
            legacy_entities.push((entity_id, kind));
            continue;
        };

        let position = transform.local_tile_at_global_position(
            global_position,
            map.width,
            map.height,
            constrain_floor,
        );
        let valid = position
            .is_some_and(|position| map.interactable_placement_is_valid(position, Some(entity_id)));

        if let Some(position) = position.filter(|_| valid) {
            if let Some(existing) = map
                .interactables
                .iter_mut()
                .find(|existing| existing.entity_id == entity_id && existing.kind == kind)
            {
                existing.position = position;
            } else {
                map.interactables.push(SpatialEntityPlacement {
                    entity_id,
                    kind,
                    position,
                });
            }
        } else {
            map.interactables
                .retain(|existing| !(existing.entity_id == entity_id && existing.kind == kind));
        }
    }

    ensure_spatial_entity_placements(map, &legacy_entities);
}

pub fn project_spatial_entity_global_positions(
    map: &LocalMap,
    surface: &LocalSurfaceMap,
) -> Vec<(u64, SpatialEntityKind, GlobalSpatialPosition)> {
    let mut positions = map
        .interactables
        .iter()
        .filter_map(|placement| {
            surface
                .global_position_at_tile_center(placement.position.x, placement.position.y)
                .map(|position| (placement.entity_id, placement.kind, position))
        })
        .collect::<Vec<_>>();
    positions.sort_by_key(|(entity_id, kind, _)| {
        (*entity_id, matches!(*kind, SpatialEntityKind::Corpse) as u8)
    });
    positions
}

/// Reconcile the local interaction placements for actors whose global positions
/// are already authoritative. Actors without a global position retain their
/// existing local placement or receive the established deterministic fallback.
/// An actor with a global position outside this map or on an invalid local cell
/// is not relocated to an unrelated tile.
pub fn reconcile_surface_spatial_entity_placements(
    map: &mut LocalMap,
    entities: &[(u64, SpatialEntityKind, Option<GlobalSpatialPosition>)],
    surface: &LocalSurfaceMap,
) {
    let mut entities = entities.to_vec();
    entities.sort_by_key(|(entity_id, kind, _)| {
        (*entity_id, matches!(*kind, SpatialEntityKind::Corpse) as u8)
    });

    let mut legacy_entities = Vec::new();
    for (entity_id, kind, global_position) in entities {
        let Some(global_position) = global_position else {
            legacy_entities.push((entity_id, kind));
            continue;
        };

        let matches_surface_height = surface
            .map_offset_mm_at_global_position(global_position)
            .and_then(|(offset_x_mm, offset_z_mm)| {
                surface.global_position_at_map_offset_mm(offset_x_mm, offset_z_mm)
            })
            .is_some_and(|ground| ground.y_mm == global_position.y_mm);
        let tile = matches_surface_height
            .then(|| surface.tile_for_global_position(global_position))
            .flatten();
        let position = tile.map(|tile| GridPosition {
            x: tile.x,
            y: tile.y,
        });
        let valid = position
            .is_some_and(|position| map.interactable_placement_is_valid(position, Some(entity_id)));

        if valid {
            let position = position.expect("a valid actor placement has a position");
            if let Some(existing) = map
                .interactables
                .iter_mut()
                .find(|existing| existing.entity_id == entity_id && existing.kind == kind)
            {
                existing.position = position;
            } else {
                map.interactables.push(SpatialEntityPlacement {
                    entity_id,
                    kind,
                    position,
                });
            }
        } else {
            map.interactables
                .retain(|existing| !(existing.entity_id == entity_id && existing.kind == kind));
        }
    }

    ensure_spatial_entity_placements(map, &legacy_entities);
}

fn prop_candidates(map: &LocalMap, kind: SpatialPropKind) -> Vec<GridPosition> {
    let poi = map.points_of_interest.first().map(|poi| poi.position);
    let mut candidates = Vec::new();

    for y in 1..map.height.saturating_sub(1) {
        for x in 1..map.width.saturating_sub(1) {
            let last_x = x.saturating_add(kind.footprint_width().saturating_sub(1));
            if last_x >= map.width.saturating_sub(1) {
                continue;
            }

            let footprint = (x..=last_x)
                .map(|cell_x| GridPosition { x: cell_x, y })
                .collect::<Vec<_>>();
            let conflicts_with_route = footprint
                .iter()
                .any(|cell| reserved_discovery_corridor(map.entry, poi, *cell));
            let overlaps_prop = footprint.iter().any(|cell| {
                map.props
                    .iter()
                    .any(|prop| prop.footprint_contains(*cell, map.width))
            });
            let terrain_walkable = footprint
                .iter()
                .all(|cell| map.terrain_at(*cell).is_some_and(Terrain::is_walkable));

            if terrain_walkable && !conflicts_with_route && !overlaps_prop {
                candidates.push(GridPosition { x, y });
            }
        }
    }
    candidates
}

fn reserved_discovery_corridor(
    entry: GridPosition,
    poi: Option<GridPosition>,
    position: GridPosition,
) -> bool {
    let Some(poi) = poi else {
        return false;
    };
    let horizontal = position.y == entry.y && position.x >= entry.x && position.x <= poi.x;
    let (first_y, last_y) = if entry.y <= poi.y {
        (entry.y, poi.y)
    } else {
        (poi.y, entry.y)
    };
    let vertical = position.x == poi.x && position.y >= first_y && position.y <= last_y;
    horizontal || vertical
}

/// Place a physical map-edge passage for each connected world location.
///
/// Compatibility helper for older callers which only know destination IDs.
pub fn configure_map_exits(map: &mut LocalMap, target_location_ids: &[u64]) {
    let mut targets = target_location_ids.to_vec();
    targets.sort_unstable();
    targets.dedup();
    let routes = targets
        .into_iter()
        .map(|target_location_id| MapRouteDestination {
            // Fixed-width decimal keeps compatibility routes numerically ordered
            // when the authoritative reconciliation sorts by stable route ID.
            route_id: format!("route.compat.target.{target_location_id:020}"),
            target_location_id,
            profile: None,
            preferred_side: None,
            preferred_edge_offset_q16: None,
            frontier_id: None,
        })
        .collect::<Vec<_>>();
    configure_map_routes(map, &routes);
}

/// Order edge cells from the projected macro-route intersection outward.
fn edge_positions_near_offset(
    map: &LocalMap,
    side: MapExitSide,
    offset_q16: u16,
) -> Vec<GridPosition> {
    let mut positions = edge_positions_center_out(map, side);
    let count = positions.len().saturating_sub(1);
    let offset =
        (u32::from(offset_q16) * count as u32 + u32::from(u16::MAX) / 2) / u32::from(u16::MAX);
    let target = 1 + offset as u16;
    positions.sort_by_key(|position| {
        let coordinate = match side {
            MapExitSide::North | MapExitSide::South => position.x,
            MapExitSide::East | MapExitSide::West => position.y,
        };
        (coordinate.abs_diff(target), coordinate)
    });
    positions
}

/// Build a stable map-exit ID for one direction of an authored area passage.
pub fn spatial_area_connection_exit_id(
    connection_id: &str,
    reverse: bool,
    endpoint_exit_id: &str,
) -> String {
    format!(
        "spatial-area-connection.{connection_id}.{}.{}",
        if reverse { "reverse" } else { "forward" },
        endpoint_exit_id
    )
}

/// Reconcile persistent area connections into one area's geometry. Invalid or
/// blocked authored endpoints remain absent rather than becoming unreachable exits.
pub fn configure_map_area_connections(
    map: &mut LocalMap,
    connections: &[SpatialAreaConnection],
    area_id: &str,
    owner_location_id: u64,
) {
    map.exits
        .retain(|exit| !exit.id.starts_with("spatial-area-connection."));
    let mut applicable = connections
        .iter()
        .filter(|connection| connection.owner_location_id == owner_location_id)
        .filter_map(|connection| {
            if connection.source_area_id == area_id {
                Some((connection, false))
            } else if connection.bidirectional && connection.destination_area_id == area_id {
                Some((connection, true))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    applicable.sort_by(|(left, left_reverse), (right, right_reverse)| {
        left.id.cmp(&right.id).then(left_reverse.cmp(right_reverse))
    });

    for (connection, reverse) in applicable {
        let (position, endpoint_exit_id) = if reverse {
            (
                connection.destination_position,
                connection.destination_exit_id.as_str(),
            )
        } else {
            (
                connection.source_position,
                connection.source_exit_id.as_str(),
            )
        };
        if !map.area_connection_position_is_valid(position, None) {
            continue;
        }
        let exit = MapExit {
            id: spatial_area_connection_exit_id(&connection.id, reverse, endpoint_exit_id),
            route_id: None,
            route_profile: None,
            frontier: None,
            cave_target: None,
            position,
            target_location_id: owner_location_id,
        };
        map.exits.push(exit);
    }
    map.exits.sort_by(|left, right| left.id.cmp(&right.id));
}

/// Add pending physical passages for deterministic adjacent frontiers.
///
/// These passages are not world graph edges. They only become connected routes
/// after the player reaches and uses one of them.
pub fn configure_map_frontiers(map: &mut LocalMap, frontiers: &[FrontierTarget]) {
    let mut frontiers = frontiers.to_vec();
    frontiers.sort_by(|left, right| left.id.cmp(&right.id));
    frontiers.dedup_by(|left, right| left.id == right.id);

    for frontier in frontiers {
        if map.exits.iter().any(|exit| {
            exit.frontier
                .as_ref()
                .is_some_and(|existing| existing.id == frontier.id)
        }) {
            continue;
        }
        let side = match frontier.direction {
            FrontierDirection::North => MapExitSide::North,
            FrontierDirection::East => MapExitSide::East,
            FrontierDirection::South => MapExitSide::South,
            FrontierDirection::West => MapExitSide::West,
        };
        for position in frontier_edge_positions(map, side) {
            let exit = MapExit {
                id: format!("{}.{}", map.location_id, frontier.id),
                route_id: None,
                route_profile: None,
                frontier: Some(frontier.clone()),
                cave_target: None,
                position,
                target_location_id: 0,
            };
            if map.place_frontier_exit(exit) {
                break;
            }
        }
    }
}

fn frontier_edge_positions(map: &LocalMap, side: MapExitSide) -> Vec<GridPosition> {
    edge_positions_center_out(map, side)
}

/// Order valid edge cells from the middle outward. New passages therefore
/// approach through broad, legible map edges instead of clustering at corners.
fn edge_positions_center_out(map: &LocalMap, side: MapExitSide) -> Vec<GridPosition> {
    let (start, end) = match side {
        MapExitSide::North | MapExitSide::South => {
            let start = authored_gate_barrier_x(map)
                .map(|barrier_x| barrier_x.saturating_add(1))
                .unwrap_or(1)
                .max(1)
                .min(map.width.saturating_sub(1));
            (start, map.width.saturating_sub(1))
        }
        MapExitSide::East | MapExitSide::West => (1, map.height.saturating_sub(1)),
    };
    if start >= end {
        return Vec::new();
    }

    let center = start + (end - start - 1) / 2;
    let mut axis = Vec::with_capacity(usize::from(end - start));
    axis.push(center);
    for offset in 1..(end - start) {
        if let Some(right) = center.checked_add(offset).filter(|value| *value < end) {
            axis.push(right);
        }
        if let Some(left) = center.checked_sub(offset).filter(|value| *value >= start) {
            axis.push(left);
        }
    }

    axis.into_iter()
        .map(|value| match side {
            MapExitSide::North => GridPosition { x: value, y: 0 },
            MapExitSide::East => GridPosition {
                x: map.width.saturating_sub(1),
                y: value,
            },
            MapExitSide::South => GridPosition {
                x: value,
                y: map.height.saturating_sub(1),
            },
            MapExitSide::West => GridPosition { x: 0, y: value },
        })
        .collect()
}

/// Compatibility reconciliation for maps without a calibrated area transform.
pub fn configure_map_cave_connections(
    map: &mut LocalMap,
    targets: &[CaveConnectionTarget],
    routes: &[MapRouteDestination],
) {
    configure_map_cave_connections_inner(
        map,
        targets,
        routes,
        None,
        SpatialEnvironment::Uncalibrated,
        true,
    );
}

/// Reconcile cave passages at the local tile occupied by their absolute physical
/// source endpoint. A link outside this area's footprint or on an unreachable
/// cell is not presented as an interactable local passage.
pub fn configure_map_cave_connections_with_transform(
    map: &mut LocalMap,
    targets: &[CaveConnectionTarget],
    routes: &[MapRouteDestination],
    transform: &SpatialAreaTransform,
    environment: SpatialEnvironment,
) {
    configure_map_cave_connections_inner(map, targets, routes, Some(transform), environment, false);
}

fn configure_map_cave_connections_inner(
    map: &mut LocalMap,
    targets: &[CaveConnectionTarget],
    routes: &[MapRouteDestination],
    transform: Option<&SpatialAreaTransform>,
    environment: SpatialEnvironment,
    allow_legacy_placement: bool,
) {
    let mut targets = targets.to_vec();
    targets.sort_by(|left, right| left.id.cmp(&right.id));
    targets.dedup_by(|left, right| left.id == right.id);
    let target_ids = targets
        .iter()
        .map(|target| target.id.as_str())
        .collect::<HashSet<_>>();
    map.exits.retain(|exit| {
        exit.cave_target
            .as_ref()
            .is_none_or(|target| target_ids.contains(target.id.as_str()))
    });

    for target in targets {
        let route_id = target.route_id();
        let established = routes.iter().find(|route| route.route_id == route_id);
        let source_tile = transform.and_then(|transform| {
            transform.local_tile_at_global_position(
                target.source_position,
                map.width,
                map.height,
                environment == SpatialEnvironment::Interior,
            )
        });
        let target_location_id = established
            .map(|route| route.target_location_id)
            .unwrap_or(0);

        if let Some(existing_index) = map.exits.iter().position(|exit| {
            exit.cave_target
                .as_ref()
                .is_some_and(|value| value.id == target.id)
        }) {
            let existing_id = map.exits[existing_index].id.clone();
            if let Some(source_tile) = source_tile {
                let previous_position = map.exits[existing_index].position;
                if map.cave_exit_position_is_available(source_tile, Some(&existing_id)) {
                    if map.is_tile_discovered(previous_position) {
                        map.mark_tile_discovered(source_tile);
                    }
                    map.exits[existing_index].position = source_tile;
                } else {
                    map.exits.remove(existing_index);
                    continue;
                }
            } else if !allow_legacy_placement {
                map.exits.remove(existing_index);
                continue;
            }
            let existing = &mut map.exits[existing_index];
            existing.cave_target = Some(target);
            existing.target_location_id = target_location_id;
            existing.route_id = established.map(|route| route.route_id.clone());
            existing.route_profile = established.and_then(|route| route.profile);
            continue;
        }

        let exit = MapExit {
            id: format!("{}.cave.{}", map.location_id, target.id),
            route_id: established.map(|route| route.route_id.clone()),
            route_profile: established.and_then(|route| route.profile),
            frontier: None,
            cave_target: Some(target),
            position: source_tile.unwrap_or(map.entry),
            target_location_id,
        };
        match source_tile {
            Some(position) => {
                map.place_cave_exit_at_position(exit, position);
            }
            None if allow_legacy_placement => {
                map.place_cave_exit(exit);
            }
            None => {}
        }
    }
    map.generator_version = LOCAL_MAP_GENERATOR_VERSION;
}

/// Reconcile authoritative world routes into an established local map.
///
/// Existing passage IDs, positions, terrain, props, discoveries, and encounter
/// state are never reset or relocated. A legacy passage without a route ID is
/// attached to the first stable route leading to its destination; additional
/// parallel routes receive new passages in the first available edge positions.
pub fn configure_map_routes(map: &mut LocalMap, destinations: &[MapRouteDestination]) {
    let mut routes = destinations
        .iter()
        .filter(|route| {
            !route.route_id.trim().is_empty() && !route.route_id.starts_with("route.cave.")
        })
        .cloned()
        .collect::<Vec<_>>();
    routes.sort_by(|left, right| left.route_id.cmp(&right.route_id));
    routes.dedup_by(|left, right| left.route_id == right.route_id);

    let mut valid_targets = routes
        .iter()
        .map(|route| route.target_location_id)
        .collect::<Vec<_>>();
    valid_targets.sort_unstable();
    valid_targets.dedup();

    for route in routes {
        if let Some(frontier_id) = route.frontier_id.as_deref() {
            if let Some(frontier_passage) = map.exits.iter_mut().find(|exit| {
                exit.frontier
                    .as_ref()
                    .is_some_and(|frontier| frontier.id == frontier_id)
            }) {
                frontier_passage.route_id = Some(route.route_id.clone());
                frontier_passage.route_profile = route.profile;
                frontier_passage.frontier = None;
                frontier_passage.target_location_id = route.target_location_id;
                continue;
            }
        }

        if let Some(existing_passage) = map
            .exits
            .iter_mut()
            .find(|exit| exit.route_id.as_deref() == Some(route.route_id.as_str()))
        {
            if existing_passage.route_profile.is_none() {
                existing_passage.route_profile = route.profile;
            }
            continue;
        }

        if let Some(legacy_passage) = map.exits.iter_mut().find(|exit| {
            exit.route_id.is_none() && exit.target_location_id == route.target_location_id
        }) {
            legacy_passage.route_id = Some(route.route_id);
            if legacy_passage.route_profile.is_none() {
                legacy_passage.route_profile = route.profile;
            }
            continue;
        }

        // Allocate one slot per compass side before using a second slot on
        // any side. This keeps authored onward/return routes spatially distinct.
        let compass_sides = match route.preferred_side {
            Some(MapExitSide::North) => [
                MapExitSide::North,
                MapExitSide::East,
                MapExitSide::West,
                MapExitSide::South,
            ],
            Some(MapExitSide::East) => [
                MapExitSide::East,
                MapExitSide::North,
                MapExitSide::South,
                MapExitSide::West,
            ],
            Some(MapExitSide::South) => [
                MapExitSide::South,
                MapExitSide::East,
                MapExitSide::West,
                MapExitSide::North,
            ],
            Some(MapExitSide::West) => [
                MapExitSide::West,
                MapExitSide::North,
                MapExitSide::South,
                MapExitSide::East,
            ],
            None => [
                MapExitSide::East,
                MapExitSide::West,
                MapExitSide::North,
                MapExitSide::South,
            ],
        };
        let positions = if let Some(offset_q16) = route.preferred_edge_offset_q16 {
            route
                .preferred_side
                .map(|side| edge_positions_near_offset(map, side, offset_q16))
                .unwrap_or_default()
        } else {
            let side_positions = compass_sides.map(|side| edge_positions_center_out(map, side));
            let max_slots = side_positions.iter().map(Vec::len).max().unwrap_or(0);
            (0..max_slots)
                .flat_map(|slot| {
                    side_positions
                        .iter()
                        .filter_map(move |positions| positions.get(slot).copied())
                })
                .collect::<Vec<_>>()
        };

        let passage_id = format!("{}.route.{}", map.location_id, route.route_id);
        for position in positions {
            let exit = MapExit {
                id: passage_id.clone(),
                route_id: Some(route.route_id.clone()),
                route_profile: route.profile,
                frontier: None,
                cave_target: None,
                position,
                target_location_id: route.target_location_id,
            };
            if map.place_map_exit(exit, &valid_targets) {
                break;
            }
        }
    }
}

/// Route passages around the authored chamber so extra graph connections do
/// not punch arbitrary holes through its walls or remove its furniture.
fn carve_shrine_chamber_exit_corridor(map: &mut LocalMap, exit: GridPosition, side: usize) -> bool {
    let (left, right, top, bottom) = (2_u16, 7_u16, 2_u16, 7_u16);
    let bypass_x = right + 1;
    let entry = map.entry;
    let mut position = exit;
    carve_generated_floor(map, position);

    match side {
        // East passages aligned with the chamber detour around its east wall.
        0 if (top..=bottom).contains(&exit.y) => {
            let row = position.y;
            carve_toward(
                map,
                &mut position,
                GridPosition {
                    x: bypass_x,
                    y: row,
                },
            );
            carve_toward(
                map,
                &mut position,
                GridPosition {
                    x: bypass_x,
                    y: entry.y,
                },
            );
            carve_toward(map, &mut position, entry);
            true
        }
        // North/south passages aligned with the room bypass its right side.
        2 if (left..=right).contains(&exit.x) => {
            let column = position.x;
            carve_toward(map, &mut position, GridPosition { x: column, y: 1 });
            carve_toward(map, &mut position, GridPosition { x: bypass_x, y: 1 });
            carve_toward(
                map,
                &mut position,
                GridPosition {
                    x: bypass_x,
                    y: entry.y,
                },
            );
            carve_toward(map, &mut position, entry);
            true
        }
        3 if (left..=right).contains(&exit.x) => {
            let column = position.x;
            let bypass_y = map.height - 2;
            carve_toward(
                map,
                &mut position,
                GridPosition {
                    x: column,
                    y: bypass_y,
                },
            );
            carve_toward(
                map,
                &mut position,
                GridPosition {
                    x: bypass_x,
                    y: bypass_y,
                },
            );
            carve_toward(
                map,
                &mut position,
                GridPosition {
                    x: bypass_x,
                    y: entry.y,
                },
            );
            carve_toward(map, &mut position, entry);
            true
        }
        _ => false,
    }
}

fn carve_toward(map: &mut LocalMap, position: &mut GridPosition, target: GridPosition) {
    while position.x != target.x {
        position.x = if position.x > target.x {
            position.x - 1
        } else {
            position.x + 1
        };
        carve_generated_floor(map, *position);
    }
    while position.y != target.y {
        position.y = if position.y > target.y {
            position.y - 1
        } else {
            position.y + 1
        };
        carve_generated_floor(map, *position);
    }
}

fn map_exit_side(map: &LocalMap, position: GridPosition) -> Option<usize> {
    if position.x == map.width.saturating_sub(1)
        && position.y > 0
        && position.y < map.height.saturating_sub(1)
    {
        Some(0)
    } else if position.x == 0 && position.y > 0 && position.y < map.height.saturating_sub(1) {
        Some(1)
    } else if position.y == 0 && position.x > 0 && position.x < map.width.saturating_sub(1) {
        Some(2)
    } else if position.y == map.height.saturating_sub(1)
        && position.x > 0
        && position.x < map.width.saturating_sub(1)
    {
        Some(3)
    } else {
        None
    }
}

fn passage_corridor_positions(
    map: &LocalMap,
    exit: GridPosition,
    ignored_exit_id: Option<&str>,
) -> Option<Vec<GridPosition>> {
    let side = map_exit_side(map, exit).expect("passage route requires an edge position");
    if map.terrain.contains(&Terrain::Water) {
        return water_safe_passage_corridor(map, exit, ignored_exit_id);
    }
    let mut positions = vec![exit];
    let mut position = exit;
    let mut route = Vec::new();

    if let Some(waypoints) = authored_gate_exit_waypoints(map, exit, side) {
        for target in waypoints {
            extend_passage_path(&mut positions, &mut position, target);
        }
        return Some(positions);
    }

    if map.layout_id.as_deref() == Some("shrine_chamber") {
        let (left, right, top, bottom) = (2_u16, 7_u16, 2_u16, 7_u16);
        let bypass_x = right + 1;
        match side {
            0 if (top..=bottom).contains(&exit.y) => {
                route.push(GridPosition {
                    x: bypass_x,
                    y: exit.y,
                });
                route.push(GridPosition {
                    x: bypass_x,
                    y: map.entry.y,
                });
                route.push(map.entry);
            }
            2 if (left..=right).contains(&exit.x) => {
                route.push(GridPosition { x: exit.x, y: 1 });
                route.push(GridPosition { x: bypass_x, y: 1 });
                route.push(GridPosition {
                    x: bypass_x,
                    y: map.entry.y,
                });
                route.push(map.entry);
            }
            3 if (left..=right).contains(&exit.x) => {
                let bypass_y = map.height - 2;
                route.push(GridPosition {
                    x: exit.x,
                    y: bypass_y,
                });
                route.push(GridPosition {
                    x: bypass_x,
                    y: bypass_y,
                });
                route.push(GridPosition {
                    x: bypass_x,
                    y: map.entry.y,
                });
                route.push(map.entry);
            }
            _ => {}
        }
    }

    if route.is_empty() {
        route.push(match side {
            0 | 1 => GridPosition {
                x: map.entry.x,
                y: exit.y,
            },
            _ => GridPosition {
                x: exit.x,
                y: map.entry.y,
            },
        });
        route.push(map.entry);
    }

    for target in route {
        extend_passage_path(&mut positions, &mut position, target);
    }
    Some(positions)
}

fn water_safe_passage_corridor(
    map: &LocalMap,
    exit: GridPosition,
    ignored_exit_id: Option<&str>,
) -> Option<Vec<GridPosition>> {
    if map.terrain_at(exit) == Some(Terrain::Water)
        || map.terrain_at(map.entry) == Some(Terrain::Water)
    {
        return None;
    }
    let tile_count = usize::from(map.width).checked_mul(usize::from(map.height))?;
    if map.terrain.len() != tile_count || !map.contains(exit) || !map.contains(map.entry) {
        return None;
    }
    let index_of = |position: GridPosition| {
        usize::from(position.y) * usize::from(map.width) + usize::from(position.x)
    };
    let start = index_of(exit);
    let goal = index_of(map.entry);
    let mut previous = vec![None::<usize>; tile_count];
    let mut visited = vec![false; tile_count];
    let mut queue = VecDeque::from([start]);
    visited[start] = true;

    while let Some(index) = queue.pop_front() {
        if index == goal {
            break;
        }
        let position = GridPosition {
            x: (index % usize::from(map.width)) as u16,
            y: (index / usize::from(map.width)) as u16,
        };
        for (dx, dy) in [(0_i32, -1_i32), (1, 0), (0, 1), (-1, 0)] {
            let x = i32::from(position.x) + dx;
            let y = i32::from(position.y) + dy;
            if x < 0 || y < 0 || x >= i32::from(map.width) || y >= i32::from(map.height) {
                continue;
            }
            let next = GridPosition {
                x: x as u16,
                y: y as u16,
            };
            let is_start_or_goal = next == exit || next == map.entry;
            if !is_start_or_goal
                && (next.x == 0
                    || next.y == 0
                    || next.x >= map.width.saturating_sub(1)
                    || next.y >= map.height.saturating_sub(1))
            {
                continue;
            }
            let next_index = index_of(next);
            if visited[next_index]
                || map.terrain.get(next_index).copied() == Some(Terrain::Water)
                || !map.can_cross_edge(position, next)
                || (!is_start_or_goal && corridor_tile_reserved(map, next, ignored_exit_id))
            {
                continue;
            }
            visited[next_index] = true;
            previous[next_index] = Some(index);
            queue.push_back(next_index);
        }
    }
    if !visited[goal] {
        return None;
    }

    let mut path = vec![map.entry];
    let mut cursor = goal;
    while cursor != start {
        cursor = previous[cursor]?;
        let position = GridPosition {
            x: (cursor % usize::from(map.width)) as u16,
            y: (cursor / usize::from(map.width)) as u16,
        };
        path.push(position);
    }
    path.reverse();
    Some(path)
}

fn edge_interior_position(map: &LocalMap, edge: GridPosition) -> Option<GridPosition> {
    match map_exit_side(map, edge)? {
        0 => edge.x.checked_sub(1).map(|x| GridPosition { x, y: edge.y }),
        1 => edge.x.checked_add(1).map(|x| GridPosition { x, y: edge.y }),
        2 => edge.y.checked_add(1).map(|y| GridPosition { x: edge.x, y }),
        3 => edge.y.checked_sub(1).map(|y| GridPosition { x: edge.x, y }),
        _ => None,
    }
}

fn walkable_arrival_path(
    map: &LocalMap,
    start_position: GridPosition,
    ignored_exit_id: Option<&str>,
) -> Option<Vec<GridPosition>> {
    if !map.contains(start_position)
        || !map.contains(map.entry)
        || !map.is_walkable(start_position)
        || !map.is_walkable(map.entry)
        || (start_position != map.entry
            && corridor_tile_reserved(map, start_position, ignored_exit_id))
    {
        return None;
    }
    let tile_count = usize::from(map.width).checked_mul(usize::from(map.height))?;
    if map.terrain.len() != tile_count {
        return None;
    }
    let index_of = |position: GridPosition| {
        usize::from(position.y) * usize::from(map.width) + usize::from(position.x)
    };
    let start = index_of(start_position);
    let goal = index_of(map.entry);
    let mut previous = vec![None::<usize>; tile_count];
    let mut visited = vec![false; tile_count];
    let mut queue = VecDeque::from([start]);
    visited[start] = true;

    while let Some(index) = queue.pop_front() {
        if index == goal {
            break;
        }
        let position = GridPosition {
            x: (index % usize::from(map.width)) as u16,
            y: (index / usize::from(map.width)) as u16,
        };
        for (dx, dy) in [(0_i32, -1_i32), (1, 0), (0, 1), (-1, 0)] {
            let x = i32::from(position.x) + dx;
            let y = i32::from(position.y) + dy;
            if x < 0 || y < 0 || x >= i32::from(map.width) || y >= i32::from(map.height) {
                continue;
            }
            let next = GridPosition {
                x: x as u16,
                y: y as u16,
            };
            let is_start_or_goal = next == start_position || next == map.entry;
            if !is_start_or_goal
                && (next.x == 0
                    || next.y == 0
                    || next.x >= map.width.saturating_sub(1)
                    || next.y >= map.height.saturating_sub(1))
            {
                continue;
            }
            let next_index = index_of(next);
            if visited[next_index]
                || !map.is_walkable(next)
                || !map.can_cross_edge(position, next)
                || (!is_start_or_goal && corridor_tile_reserved(map, next, ignored_exit_id))
            {
                continue;
            }
            visited[next_index] = true;
            previous[next_index] = Some(index);
            queue.push_back(next_index);
        }
    }
    if !visited[goal] {
        return None;
    }

    let mut path = vec![map.entry];
    let mut cursor = goal;
    while cursor != start {
        cursor = previous[cursor]?;
        let position = GridPosition {
            x: (cursor % usize::from(map.width)) as u16,
            y: (cursor / usize::from(map.width)) as u16,
        };
        path.push(position);
    }
    path.reverse();
    Some(path)
}

fn corridor_tile_reserved(
    map: &LocalMap,
    position: GridPosition,
    ignored_exit_id: Option<&str>,
) -> bool {
    map.exits
        .iter()
        .any(|exit| Some(exit.id.as_str()) != ignored_exit_id && exit.position == position)
        || map
            .points_of_interest
            .iter()
            .any(|point| point.position == position)
        || map
            .interactables
            .iter()
            .any(|actor| actor.position == position)
        || map
            .encounters
            .iter()
            .any(|encounter| encounter.position == position)
        || map
            .props
            .iter()
            .any(|prop| prop.footprint_contains(position, map.width))
}

fn extend_passage_path(
    positions: &mut Vec<GridPosition>,
    position: &mut GridPosition,
    target: GridPosition,
) {
    while position.x != target.x {
        position.x = if position.x > target.x {
            position.x - 1
        } else {
            position.x + 1
        };
        positions.push(*position);
    }
    while position.y != target.y {
        position.y = if position.y > target.y {
            position.y - 1
        } else {
            position.y + 1
        };
        positions.push(*position);
    }
}

fn carve_exit_corridor(
    map: &mut LocalMap,
    exit: GridPosition,
    side: usize,
    ignored_exit_id: Option<&str>,
) -> bool {
    if map.terrain.contains(&Terrain::Water) {
        let Some(path) = water_safe_passage_corridor(map, exit, ignored_exit_id) else {
            return false;
        };
        for position in path {
            carve_generated_floor(map, position);
        }
        return true;
    }
    if let Some(waypoints) = authored_gate_exit_waypoints(map, exit, side) {
        let mut position = exit;
        carve_generated_floor(map, position);
        for target in waypoints {
            carve_toward(map, &mut position, target);
        }
        return true;
    }

    if map.layout_id.as_deref() == Some("shrine_chamber")
        && carve_shrine_chamber_exit_corridor(map, exit, side)
    {
        return true;
    }

    let mut position = exit;
    carve_generated_floor(map, position);
    match side {
        // Reach the entry column before joining the central entry corridor.
        0 | 1 => {
            while position.x != map.entry.x {
                position.x = if position.x > map.entry.x {
                    position.x - 1
                } else {
                    position.x + 1
                };
                carve_generated_floor(map, position);
            }
            while position.y != map.entry.y {
                position.y = if position.y > map.entry.y {
                    position.y - 1
                } else {
                    position.y + 1
                };
                carve_generated_floor(map, position);
            }
        }
        // North/south passages first move inward, then join the entry corridor.
        _ => {
            while position.y != map.entry.y {
                position.y = if position.y > map.entry.y {
                    position.y - 1
                } else {
                    position.y + 1
                };
                carve_generated_floor(map, position);
            }
            while position.x != map.entry.x {
                position.x = if position.x > map.entry.x {
                    position.x - 1
                } else {
                    position.x + 1
                };
                carve_generated_floor(map, position);
            }
        }
    }
    true
}

fn carve_generated_floor(map: &mut LocalMap, position: GridPosition) {
    // Generated exit corridors are authoritative; remove any obstacle whose
    // footprint would overlap a required corridor cell.
    let map_width = map.width;
    map.props
        .retain(|prop| !prop.footprint_contains(position, map_width));
    let terrain = map.terrain_at(position);
    if terrain.is_some_and(|terrain| {
        terrain != Terrain::Water && !matches!(terrain, Terrain::Ford | Terrain::Bridge)
    }) {
        map.set_terrain(position, Terrain::Floor);
    }
}

pub(crate) fn local_map_seed(world_seed: u64, location_id: &str) -> u64 {
    // FNV-1a over the stable location ID, mixed with the campaign seed. This
    // avoids dependence on process-randomized hashers or display names.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in location_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^ world_seed.rotate_left(23)
}

/// Return whether a walkable path exists between two map positions.
pub fn has_walkable_path(map: &LocalMap, start: GridPosition, goal: GridPosition) -> bool {
    if !map.is_walkable(start) || !map.is_walkable(goal) {
        return false;
    }
    let mut visited = vec![false; usize::from(map.width) * usize::from(map.height)];
    let index_of = |position: GridPosition| {
        usize::from(position.y) * usize::from(map.width) + usize::from(position.x)
    };
    let mut queue = VecDeque::new();
    visited[index_of(start)] = true;
    queue.push_back(start);

    while let Some(position) = queue.pop_front() {
        if position == goal {
            return true;
        }
        let neighbors = [
            position
                .x
                .checked_sub(1)
                .map(|x| GridPosition { x, y: position.y }),
            position
                .x
                .checked_add(1)
                .filter(|x| *x < map.width)
                .map(|x| GridPosition { x, y: position.y }),
            position
                .y
                .checked_sub(1)
                .map(|y| GridPosition { x: position.x, y }),
            position
                .y
                .checked_add(1)
                .filter(|y| *y < map.height)
                .map(|y| GridPosition { x: position.x, y }),
        ];
        for neighbor in neighbors.into_iter().flatten() {
            let index = index_of(neighbor);
            if !visited[index]
                && map.is_walkable(neighbor)
                && map.can_cross_edge(position, neighbor)
            {
                visited[index] = true;
                queue.push_back(neighbor);
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "../tests/unit/spatial.rs"]
mod tests;
