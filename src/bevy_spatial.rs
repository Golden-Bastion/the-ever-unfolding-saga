//! World-first local spatial exploration and contextual interaction presentation.
//!
//! The renderer-neutral map model and character session remain separate from
//! Bevy presentation. Persistent maps and actor placements are synchronized with
//! world state, while the character's continuous position belongs to the session.

use std::collections::{HashMap, HashSet};
use std::fs;

use bevy::asset::RenderAssetUsages;
use bevy::camera::Viewport;
use bevy::ecs::system::SystemParam;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::{Justify, LineBreak, TextLayout};
use bevy::ui::{Pressed, UiTransform};
use bevy::ui_widgets::Button;
use bevy::window::PrimaryWindow;

use crate::bevy_lifecycle::{LifecyclePhase, LifecycleState};
use crate::bevy_presentation::{
    self, BevyScreenRoot, GameplayInputQueue, NavigationState, ScreenId, UiButtonActivation,
};
use crate::character_appearance::{
    actor_appearance_seed, character_spatial_part_ids, generate_character_spatial_layers,
    resolve_character_spatial_layers, resolve_character_spatial_snapshot_layers,
    CharacterSpatialLayer,
};
use crate::geography::climate::{self, Biome};
use crate::geography::frontier;
use crate::geography::geology::{self, GeologicalMaterial};
use crate::geography::local_surface::{
    GlobalSurfaceSampler, LocalSurfaceMap, LocalSurfaceSample, SurfaceWaterFeature,
    LOCAL_SURFACE_TILE_SIZE_MM,
};
use crate::geography::routes::{
    RouteCrossingKind, RouteHeading, RouteInfrastructure, RouteLandscapeKind, RouteLandscapeSample,
    RouteProfile,
};
use crate::geography::GEOGRAPHY_RULESET_VERSION;
use crate::input::InputEvent;
use crate::interaction_actions::{
    discover_available_interactions, AvailableInteraction, InteractionActionKind, InteractionTarget,
};
use crate::model::{
    Condition, EntityId, ExplorationPosition, GameState, SurfaceVertexModification,
};
use crate::spatial::{
    apply_authored_spatial_discoveries, configure_map_area_connections,
    configure_map_cave_connections_with_transform, configure_map_frontiers, configure_map_routes,
    ensure_spatial_entity_placements, generate_local_map_with_layout,
    generate_local_map_with_surface_and_crossings, project_spatial_area_entity_global_positions,
    project_spatial_entity_global_positions, reconcile_spatial_area_entity_placements,
    reconcile_surface_spatial_entity_placements, ExplorationSession, GridPosition, LocalMap,
    LocalMapConfig, MapExit, MapExitVisualKind, MapRouteDestination, SpatialAreaBlueprint,
    SpatialAreaTransform, SpatialDiscoveryDefinition, SpatialEncounterStatus, SpatialEntityKind,
    SpatialEnvironment, SpatialPropKind, Terrain,
};
use crate::spatial_chunks::{
    GlobalSpatialPosition, SpatialChunkCoordinate, SpatialOrigin, SPATIAL_CHUNK_EDGE_MM,
};
use crate::spatial_streaming::{
    SpatialAreaDescriptor, SpatialAreaLoadTier, SpatialAreaStreamingConfig,
    SpatialAreaStreamingPlan, SurfaceChunkCoordinate, SurfaceChunkResidency,
    SurfaceChunkStreamingConfig, SurfaceChunkStreamingPlan, SurfaceHeightfieldChunk,
};
use verdandi::prelude::realistic::{EnvironmentalAmbienceProfile, FootstepSurface};
use verdandi::prelude::{WeaponHandlingKind, WeaponHandlingMaterial};

use crate::spatial_animation::{
    PlayerAnimation, PlayerAnimationConfig, PLAYER_ANIMATION_MANIFEST_REFERENCE,
    PLAYER_ANIMATION_SHEET_REFERENCE,
};
use crate::spatial_character::{
    authored_or_placeholder_layer_pixels, compose_rgba_layers, BoundedLruCache, RgbaLayer,
};

mod physics;

const MAX_INACTIVE_SPATIAL_AREAS_PER_WORLD_MINUTE: usize = 8;
const TILE_HALF_WIDTH: f32 = 24.0;
const TILE_HALF_HEIGHT: f32 = 12.0;
const WALL_HEIGHT: f32 = 24.0;
const GEOLOGY_TILE_WIDTH_PX: u32 = 48;
const GEOLOGY_TILE_HEIGHT_PX: u32 = 24;
const GEOLOGY_TILE_COLUMNS: u32 = 3;
const GEOLOGY_TILE_ROWS: u32 = 2;
const CAVE_ENTRANCE_TILE_WIDTH_PX: u32 = 32;
const CAVE_ENTRANCE_TILE_HEIGHT_PX: u32 = 48;
const CAVE_ENTRANCE_TILE_COLUMNS: u32 = 3;
const CAVE_ENTRANCE_TILE_ROWS: u32 = 2;
const PLAYER_SPRITE_WIDTH: f32 = 16.0;
const PLAYER_SPRITE_HEIGHT: f32 = 24.0;
const PLAYER_COLLISION_HALF_EXTENT: f32 = 0.15;
const PLAYER_SPEED: f32 = 180.0; // Screen-space pixels per second.
const FOOTSTEP_STRIDE_DISTANCE_PX: f32 = 70.0;
#[cfg(any(target_os = "android", test))]
const JOYSTICK_RADIUS_PX: f32 = 68.0;
#[cfg(any(target_os = "android", test))]
const JOYSTICK_DEAD_ZONE: f32 = 0.16;
#[cfg(target_os = "android")]
const JOYSTICK_MARGIN_PX: f32 = 20.0;
#[cfg(target_os = "android")]
const JOYSTICK_THUMB_RADIUS_PX: f32 = 20.0;
#[cfg(target_os = "android")]
const JOYSTICK_THUMB_TRAVEL_PX: f32 = 36.0;
const CAMERA_LERP_SPEED: f32 = 8.0;
const SPATIAL_ROOT_PADDING_PX: f32 = 8.0;
const SPATIAL_ROOT_GAP_PX: f32 = 8.0;
const SPATIAL_HEADER_HEIGHT_PX: f32 = 88.0;
const SPATIAL_HEADER_ROW_HEIGHT_PX: f32 = 64.0;
const SPATIAL_HEALTH_GAUGE_HEIGHT_PX: f32 = 20.0;
const LOCATION_NOTICE_DURATION_SECONDS: f32 = 4.0;
const ROUTE_CROSSING_DURATION_SECONDS: f32 = 3.8;
const ROUTE_JOURNEY_DURATION_SECONDS: f32 = 3.2;
const ROUTE_APPROACH_SECONDS: f32 = 0.8;
const ROUTE_EXIT_START_SECONDS: f32 = 3.0;
const SHAFT_FADE_IN_SECONDS: f32 = 0.55;
const SHAFT_TRANSITION_SECONDS: f32 = 0.70;
const SHAFT_FADE_OUT_START_SECONDS: f32 = 0.82;
const SHAFT_TRAVERSAL_DURATION_SECONDS: f32 = 1.35;
const CAMERA_DEAD_ZONE_FRACTION: f32 = 0.15;
#[cfg(test)]
const MAX_MOVEMENT_FRAME_DELTA_SECONDS: f32 = 0.20;
#[cfg(test)]
const MAX_MOVEMENT_STEP_DISTANCE: f32 = PLAYER_COLLISION_HALF_EXTENT * 0.5;
const DEPTH_STEP: f32 = 0.08;
const GROUND_TERRAIN_DEPTH: f32 = -1.0;
const MAX_SURFACE_DETAILS_PER_MAP: usize = 256;
/// Physical elevation mapped into the current isometric screen-space vertical axis.
const SURFACE_HEIGHT_SCREEN_SCALE: f32 = 0.08;
// Provisional camera-coverage bounds for the current 4 m isometric local-map renderer.
// These are not production memory/performance budgets; device profiling must tune them.
const SURFACE_CHUNK_ACTIVE_RADIUS: u8 = 3;
const SURFACE_CHUNK_PREFETCH_RADIUS: u8 = 4;
const SURFACE_CHUNK_MAX_RESIDENT: usize = 81;
/// Persistent authored areas are loaded around the active world window. The old
/// location anchor is not a movement or presentation boundary.
const SPATIAL_AREA_ACTIVE_RADIUS_MM: u64 =
    (SurfaceChunkStreamingConfig::MAX_RADIUS as u64 + 1) * SPATIAL_CHUNK_EDGE_MM as u64;
const SPATIAL_AREA_PREFETCH_RADIUS_MM: u64 =
    (SurfaceChunkStreamingConfig::MAX_RADIUS as u64 + 2) * SPATIAL_CHUNK_EDGE_MM as u64;
const SPATIAL_AREA_MAX_RESIDENT: usize = 8;
pub(crate) const SURFACE_CHUNK_ACTIVE_TILE_SPAN: u16 = ((SURFACE_CHUNK_ACTIVE_RADIUS as u16) * 2
    + 1)
    * (SPATIAL_CHUNK_EDGE_MM / LOCAL_SURFACE_TILE_SIZE_MM) as u16
    * 2;
const WALL_TOP_DEPTH_BIAS: f32 = 0.002;
const WALL_FACE_DEPTH_BIAS: f32 = -0.002;
const PLAYER_DEPTH_OFFSET: f32 = 0.04;
const INTERACTION_WHEEL_ANIMATION_SECONDS: f32 = 0.16;
const INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS: f32 = 0.18;
const INTERACTION_WHEEL_SIZE_PX: f32 = 300.0;
const INTERACTION_WHEEL_BUTTON_HEIGHT_PX: f32 = 48.0;
const INTERACTION_WHEEL_OUTER_RING_ENTRIES: usize = 8;
const INTERACTION_WHEEL_OUTER_RING_RADIUS_PX: f32 = 112.0;
const INTERACTION_WHEEL_INNER_RING_RADIUS_PX: f32 = 58.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CelestialBody {
    Sun,
    Moon,
}

#[derive(Debug, Clone, Copy)]
struct SkyVisual {
    background: Color,
    celestial: CelestialBody,
    celestial_x: f32,
    celestial_y: f32,
    warm_horizon: bool,
}

#[derive(Resource, Default)]
pub(crate) struct CelestialArtAssets {
    pub(crate) image: Option<Handle<Image>>,
    pub(crate) sun_rect: Option<Rect>,
    pub(crate) moon_rect: Option<Rect>,
}

#[derive(Component)]
struct SpatialWorldEntity;

#[derive(Component)]
struct SpatialAtmosphere;

#[derive(Component)]
struct SpatialSkyPanel {
    celestial_visual: Option<Entity>,
}

#[derive(Component)]
struct SpatialSkyHorizon;

#[derive(Component)]
struct SpatialTimeReadout;

#[derive(Component)]
pub(crate) struct SpatialSceneRoot;

#[derive(Component)]
pub(crate) struct SpatialWorldCamera;

#[derive(Component)]
struct SpatialActorEntity;

#[derive(Component)]
struct SpatialPlayer;

#[derive(Component, Clone, Copy)]
struct SpatialTile(GridPosition);

#[derive(Component, Clone, Copy)]
struct SpatialWallSide {
    tile: GridPosition,
}

#[derive(Component)]
struct SpatialControlButton;

#[derive(Component)]
struct SpatialInteractionWheelRoot;

#[derive(Component, Clone, Copy)]
struct SpatialWheelEntry(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InteractionWheelPhase {
    Opening,
    Open,
    Closing,
}

struct SpatialInteractionWheel {
    entries: Vec<AvailableInteraction>,
    selected: usize,
    phase: InteractionWheelPhase,
    elapsed: f32,
    selection_elapsed: f32,
    pending: Option<AvailableInteraction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteTransitStage {
    Boarding,
    Crossing,
    Landing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteTransitKind {
    Ferry,
    Ford,
    Bridge,
}

#[derive(Debug, Clone)]
struct RouteTransitCrossing {
    horizontal: bool,
    kind: RouteTransitKind,
}

#[derive(Debug, Clone)]
struct RouteJourney {
    samples: Vec<RouteLandscapeSample>,
    elapsed_seconds: f32,
}

#[derive(Debug, Clone)]
struct RouteTransit {
    target_location_id: EntityId,
    route_id: String,
    destination_name: String,
    journey: Option<RouteJourney>,
    crossings: Vec<RouteTransitCrossing>,
    crossing_index: usize,
    elapsed_seconds: f32,
    stage: RouteTransitStage,
}

#[derive(Debug, Clone)]
struct ShaftTransit {
    target_location_id: EntityId,
    route_id: String,
    destination_position: GlobalSpatialPosition,
    ascending: bool,
    elapsed_seconds: f32,
    transitioned: bool,
}

#[derive(Debug, Clone)]
struct SpatialConnectorTraversal {
    connection_id: String,
    source_area_id: String,
    destination_area_id: String,
    source_position: GridPosition,
    destination_position: GridPosition,
    reverse: bool,
    path: Vec<GlobalSpatialPosition>,
    source_presentation_origin: Option<SpatialOrigin>,
    source_presentation_offset: Vec2,
}

#[derive(Component)]
struct SpatialShaftTransitOverlay;

#[derive(Component)]
struct SpatialShaftTransitCaption;

#[derive(Component)]
struct SpatialTransitMarker(bool);

#[derive(Component)]
struct SpatialJoystickRoot;

#[cfg(target_os = "android")]
#[derive(Component)]
struct SpatialJoystickThumb;

#[derive(Resource, Default)]
struct SpatialJoystickState {
    #[cfg(target_os = "android")]
    active_touch: Option<u64>,
    direction: Vec2,
}

#[derive(Resource, Default)]
struct SpatialControlTouchState {
    active: Option<ActiveSpatialControlTouch>,
}

#[derive(Clone, Copy)]
struct ActiveSpatialControlTouch {
    #[cfg(any(target_os = "android", test))]
    id: u64,
    #[cfg(any(target_os = "android", test))]
    button: Entity,
    #[cfg(any(target_os = "android", test))]
    start: Vec2,
    #[cfg(any(target_os = "android", test))]
    dragging: bool,
    #[cfg(any(target_os = "android", test))]
    choice_button: bool,
    #[cfg(any(target_os = "android", test))]
    world_map_button: bool,
}

#[derive(Component)]
struct SpatialInteractionPrompt;

#[derive(Component)]
struct SpatialPromptLabel;

/// Request to start an interaction with a world-owned actor. The scene remains
/// active; the interaction adapter presents the conversation/search overlay.
#[derive(Message, Debug, Clone, Copy)]
pub(crate) enum SpatialInteractionRequest {
    Talk(EntityId),
    SearchRemains(EntityId),
}

#[derive(Resource, Default)]
struct SpatialRenderAssets {
    tile_images: [Option<Handle<Image>>; 4],
    geology_tile_image: Option<Handle<Image>>,
    geology_tile_layout: Option<Handle<TextureAtlasLayout>>,
    cave_entrance_image: Option<Handle<Image>>,
    cave_entrance_layout: Option<Handle<TextureAtlasLayout>>,
    wall_face_images: [Option<Handle<Image>>; 2],
    player_image: Option<Handle<Image>>,
    passage_image: Option<Handle<Image>>,
    poi_image: Option<Handle<Image>>,
    npc_actor_image: Option<Handle<Image>>,
    hostile_actor_image: Option<Handle<Image>>,
    corpse_actor_image: Option<Handle<Image>>,
    prop_images: [Option<Handle<Image>>; 2],
    terrain_material: Handle<ColorMaterial>,
    water_material: Handle<ColorMaterial>,
    terrain_backdrop_material: Handle<ColorMaterial>,
    player_animation_image: Option<Handle<Image>>,
    player_animation_layout: Option<Handle<TextureAtlasLayout>>,
    player_animation_config: PlayerAnimationConfig,
}

#[derive(Clone)]
struct CachedSpatialCharacterAtlas {
    image: Handle<Image>,
    rgba_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SurfaceTerrainMeshCacheKey {
    world_seed: u64,
    ruleset_version: u32,
}

impl SurfaceTerrainMeshCacheKey {
    fn new(surface: &LocalSurfaceMap) -> Self {
        Self {
            world_seed: surface.world_seed(),
            ruleset_version: surface.ruleset_version(),
        }
    }
}

/// Keeps render meshes only for chunks that remain in the bounded residency window.
/// Prefetch-only chunks intentionally do not receive a mesh or GPU upload.
#[derive(Resource, Default)]
struct SurfaceTerrainMeshCache {
    key: Option<SurfaceTerrainMeshCacheKey>,
    meshes: HashMap<SurfaceChunkCoordinate, Handle<Mesh>>,
    water_meshes: HashMap<SurfaceChunkCoordinate, Handle<Mesh>>,
    backdrop_meshes: HashMap<SurfaceChunkCoordinate, Handle<Mesh>>,
    modification_signatures: HashMap<SurfaceChunkCoordinate, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GroundArtKey {
    biome: Biome,
    kind: u8,
    variant: u8,
}

#[derive(Resource, Default)]
struct ProceduralGroundArtCache {
    images: HashMap<GroundArtKey, Handle<Image>>,
}

#[derive(Default)]
struct SpatialCharacterCompositionProfile {
    composition_requests: u64,
    requested_layers_total: u64,
    requested_layers_max: u64,
    cache_hits: u64,
    cache_misses: u64,
    compositions: u64,
    evictions: u64,
    failures: u64,
    composition_time_micros_total: u64,
    composition_time_micros_max: u64,
}

impl SpatialCharacterCompositionProfile {
    fn record_duration(&mut self, duration: std::time::Duration) {
        let micros = duration.as_micros().min(u128::from(u64::MAX)) as u64;
        self.composition_time_micros_total =
            self.composition_time_micros_total.saturating_add(micros);
        self.composition_time_micros_max = self.composition_time_micros_max.max(micros);
    }
}

#[derive(Resource)]
struct SpatialCharacterCompositionCache {
    composed: BoundedLruCache<Vec<String>, CachedSpatialCharacterAtlas>,
    source_assets: HashMap<String, Handle<Image>>,
    unavailable_assets: HashSet<String>,
    cached_rgba_bytes: usize,
    profile: SpatialCharacterCompositionProfile,
}

impl Default for SpatialCharacterCompositionCache {
    fn default() -> Self {
        Self {
            composed: BoundedLruCache::new(MAX_CACHED_SPATIAL_CHARACTER_ATLASES),
            source_assets: HashMap::new(),
            unavailable_assets: HashSet::new(),
            cached_rgba_bytes: 0,
            profile: SpatialCharacterCompositionProfile::default(),
        }
    }
}

#[derive(Component)]
struct SpatialActorAnimation(PlayerAnimation);

#[derive(Component, Clone, Copy)]
enum SpatialAction {
    Interact,
    Investigate,
    Exit,
    SelectInteraction(usize),
    CloseWheel,
}

#[derive(Debug, Clone, Copy)]
struct LocalSpatialAreaOrigin {
    global_position: GlobalSpatialPosition,
    local_position: Vec2,
    tile_size_mm: u32,
}

fn global_position_from_local_area(
    origin: LocalSpatialAreaOrigin,
    local_position: Vec2,
) -> Option<GlobalSpatialPosition> {
    let tile_size_mm = f64::from(origin.tile_size_mm);
    let delta_x_mm = f64::from(local_position.x - origin.local_position.x) * tile_size_mm;
    let delta_z_mm = f64::from(local_position.y - origin.local_position.y) * tile_size_mm;
    if !delta_x_mm.is_finite()
        || !delta_z_mm.is_finite()
        || delta_x_mm.abs() > i64::MAX as f64
        || delta_z_mm.abs() > i64::MAX as f64
    {
        return None;
    }
    Some(GlobalSpatialPosition {
        x_mm: origin
            .global_position
            .x_mm
            .checked_add(delta_x_mm.round() as i64)?,
        y_mm: origin.global_position.y_mm,
        z_mm: origin
            .global_position
            .z_mm
            .checked_add(delta_z_mm.round() as i64)?,
    })
}

fn area_uses_continuous_surface_projection(game: &GameState, area_id: &str) -> bool {
    game.world
        .spatial_area_by_id(area_id)
        .is_some_and(area_requires_surface_projection)
        || game
            .world
            .spatial_area_blueprint_by_id(area_id)
            .is_some_and(blueprint_requires_surface_projection)
}

fn global_position_at_area_tile(
    game: &GameState,
    location_id: EntityId,
    area_id: &str,
    map: &LocalMap,
    tile: GridPosition,
) -> Option<GlobalSpatialPosition> {
    let origin = location_entry_spatial_origin(
        game,
        location_id,
        area_id,
        map.width,
        map.height,
        map.entry,
    )?;
    let mut position = global_position_from_local_area(
        origin,
        Vec2::new(f32::from(tile.x) + 0.5, f32::from(tile.y) + 0.5),
    )?;
    if area_uses_continuous_surface_projection(game, area_id) {
        let (world_seed, ruleset_version) = world_surface_context(game);
        let floor_level_offset_mm = game
            .world
            .spatial_area_by_id(area_id)
            .map(|area| area.transform.floor_level_offset_mm)
            .or_else(|| {
                game.world
                    .spatial_area_blueprint_by_id(area_id)
                    .map(|blueprint| blueprint.floor_level_offset_mm)
            })
            .unwrap_or(0);
        position.y_mm = crate::geography::local_surface::sample_surface_height_above_sea_level_mm(
            world_seed,
            ruleset_version,
            position.x_mm,
            position.z_mm,
        )?
        .checked_add(floor_level_offset_mm)?;
    }
    Some(position)
}

#[derive(Resource, Default)]
pub(crate) struct SpatialExplorationState {
    /// Runtime copies of persistent authored maps selected by the area streamer.
    maps: HashMap<String, LocalMap>,
    /// Calibrated global surface projections for active resident outdoor areas.
    area_surfaces: HashMap<String, LocalSurfaceMap>,
    area_streaming_plan: Option<SpatialAreaStreamingPlan>,
    area_streaming_center: Option<SpatialChunkCoordinate>,
    session: Option<ExplorationSession>,
    /// Current-area-relative coordinates for legacy map systems; never authoritative globally.
    position: Vec2,
    position_valid_for_area: bool,
    physics_global_position: Option<GlobalSpatialPosition>,
    /// Runtime transform for flat local interiors/caves with a calibrated floor datum.
    local_spatial_origin: Option<LocalSpatialAreaOrigin>,
    /// Chunk-centred presentation frame, independent of the current named area.
    presentation_origin: Option<SpatialOrigin>,
    camera_rebase_pending: bool,
    message: Option<String>,
    location_notice: Option<String>,
    location_notice_remaining_seconds: f32,
    interaction_wheel: Option<SpatialInteractionWheel>,
    route_transit: Option<RouteTransit>,
    shaft_transit: Option<ShaftTransit>,
    connector_traversal: Option<SpatialConnectorTraversal>,
    connector_presentation_offset: Vec2,
    sandbox_map: Option<LocalMap>,
    sandbox_actor_entities: Vec<(EntityId, SpatialEntityKind)>,
    sandbox_mode: bool,
    benchmark_mode: bool,
    benchmark_map: Option<LocalMap>,
    benchmark_previous_position: Option<Vec2>,
    benchmark_previous_surface: Option<LocalSurfaceMap>,
    benchmark_previous_surface_sampler: Option<GlobalSurfaceSampler>,
    benchmark_cleanup_pending: bool,
    dirty: bool,
    last_navigation_screen: Option<ScreenId>,
    player_animation: PlayerAnimation,
    last_threat_available: Option<bool>,
    last_world_time: Option<(u32, u32, u8)>,
    clock_elapsed_seconds: f64,
    biome: Option<Biome>,
    surface: Option<LocalSurfaceMap>,
    surface_sampler: Option<GlobalSurfaceSampler>,
    surface_chunk_residency: SurfaceChunkResidency,
    geology: Option<(GeologicalMaterial, crate::geography::MacroCoordinate)>,
    footstep_distance_remainder: f32,
    footstep_sequence: u64,
}

impl SpatialExplorationState {
    /// Current continuous global position used by the live spatial simulation.
    /// This is more precise than the persisted character snapshot while moving.
    pub(crate) fn current_global_surface_position_mm(&self) -> Option<(i64, i64)> {
        self.physics_global_position
            .map(|position| (position.x_mm, position.z_mm))
    }

    pub(crate) fn request_presentation_refresh(&mut self) {
        self.dirty = true;
    }

    pub(crate) fn outdoor_ambience_active(&self) -> bool {
        self.surface_sampler.is_some()
            && !self.sandbox_mode
            && !self.benchmark_mode
            && self.route_transit.is_none()
            && self.shaft_transit.is_none()
    }

    /// Select a continuous ambience profile only from the active area's authored
    /// environment, sampled surface water, or deterministic biome classification.
    pub(crate) fn environmental_ambience_profile(
        &self,
        game: &GameState,
    ) -> Option<EnvironmentalAmbienceProfile> {
        if self.sandbox_mode
            || self.benchmark_mode
            || self.route_transit.is_some()
            || self.shaft_transit.is_some()
        {
            return None;
        }

        let session = self.session.as_ref()?;
        let area = game
            .world
            .spatial_areas
            .iter()
            .find(|area| area.id == session.area_id);
        let location = game.world.location_by_id(game.character.location_id);
        let layout = area
            .and_then(|area| area.generation.layout_id.as_deref())
            .or_else(|| location.and_then(|location| location.spatial_layout.as_deref()));
        let environment = area
            .map(|area| area.environment)
            .or_else(|| location.and_then(|location| location.spatial_environment))
            .unwrap_or_else(|| {
                if self.surface_sampler.is_some() {
                    SpatialEnvironment::Surface
                } else {
                    SpatialEnvironment::Uncalibrated
                }
            });

        match environment {
            SpatialEnvironment::Underground => Some(EnvironmentalAmbienceProfile::Cave),
            SpatialEnvironment::Interior
                if matches!(
                    layout,
                    Some("settlement" | "village" | "town" | "city" | "hollow_market_square")
                ) =>
            {
                Some(EnvironmentalAmbienceProfile::Settlement)
            }
            SpatialEnvironment::Surface => {
                if self.nearby_surface_water() {
                    return Some(EnvironmentalAmbienceProfile::Shoreline);
                }
                match self.biome {
                    Some(Biome::TemperateForest | Biome::Taiga) => {
                        Some(EnvironmentalAmbienceProfile::Woodland)
                    }
                    Some(Biome::Grassland) => Some(EnvironmentalAmbienceProfile::Meadow),
                    _ => None,
                }
            }
            SpatialEnvironment::Uncalibrated if self.surface_sampler.is_some() => {
                if self.nearby_surface_water() {
                    Some(EnvironmentalAmbienceProfile::Shoreline)
                } else {
                    match self.biome {
                        Some(Biome::TemperateForest | Biome::Taiga) => {
                            Some(EnvironmentalAmbienceProfile::Woodland)
                        }
                        Some(Biome::Grassland) => Some(EnvironmentalAmbienceProfile::Meadow),
                        _ => None,
                    }
                }
            }
            SpatialEnvironment::Interior | SpatialEnvironment::Uncalibrated => None,
        }
    }

    fn nearby_surface_water(&self) -> bool {
        let Some(surface) = self.surface.as_ref() else {
            return false;
        };
        let center_x = self.position.x.floor() as i32;
        let center_y = self.position.y.floor() as i32;
        (-2..=2).any(|offset_y| {
            (-2..=2).any(|offset_x| {
                let x = center_x + offset_x;
                let y = center_y + offset_y;
                x >= 0
                    && y >= 0
                    && surface
                        .sample_at_tile(x as u16, y as u16)
                        .is_some_and(|sample| sample.water() != SurfaceWaterFeature::Land)
            })
        })
    }
}

/// Temporarily renders a generated map through the normal spatial scene
/// renderer while Benchmark Lab is open. Campaign and World Lab state remain
/// untouched.
fn benchmark_surface_anchor(seed: u64) -> crate::geography::MacroCoordinate {
    (-32_768..32_768)
        .step_by(1_024)
        .flat_map(|y| {
            (-32_768..32_768)
                .step_by(1_024)
                .map(move |x| crate::geography::MacroCoordinate::new(x, y))
        })
        .find(|coordinate| {
            crate::geography::terrain::sample_surface(seed, GEOGRAPHY_RULESET_VERSION, *coordinate)
                .is_some_and(|sample| sample.is_land() && sample.elevation_q16() > 8_192)
        })
        .unwrap_or(crate::geography::MacroCoordinate::ORIGIN)
}

pub(crate) fn start_benchmark_scene(state: &mut SpatialExplorationState, map: LocalMap) {
    if state.benchmark_previous_position.is_none() {
        state.benchmark_previous_position = Some(state.position);
    }
    state.position = Vec2::new(f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5);
    if !state.benchmark_mode {
        state.benchmark_previous_surface = state.surface.take();
        state.benchmark_previous_surface_sampler = state.surface_sampler.take();
    }
    state.surface = LocalSurfaceMap::sample_location(
        map.seed,
        GEOGRAPHY_RULESET_VERSION,
        benchmark_surface_anchor(map.seed),
        map.width,
        map.height,
    );
    state.surface_sampler = state
        .surface
        .as_ref()
        .map(|_| GlobalSurfaceSampler::new(map.seed, GEOGRAPHY_RULESET_VERSION));
    state.surface_chunk_residency.clear();
    if let Some(surface) = state.surface.as_ref() {
        let entry_has_calibrated_surface =
            global_surface_position_at_local_position(surface, state.position).is_some();
        if !entry_has_calibrated_surface {
            if let Some(position) = (0..map.height)
                .flat_map(|y| (0..map.width).map(move |x| GridPosition { x, y }))
                .find(|position| {
                    map.is_walkable(*position)
                        && global_surface_position_at_local_position(
                            surface,
                            Vec2::new(f32::from(position.x) + 0.5, f32::from(position.y) + 0.5),
                        )
                        .is_some()
                })
            {
                state.position =
                    Vec2::new(f32::from(position.x) + 0.5, f32::from(position.y) + 0.5);
            }
        }
    }
    state.benchmark_map = Some(map);
    state.benchmark_mode = true;
    state.benchmark_cleanup_pending = false;
    state.dirty = true;
}

pub(crate) fn stop_benchmark_scene(state: &mut SpatialExplorationState) {
    if !state.benchmark_mode {
        return;
    }
    state.benchmark_mode = false;
    state.benchmark_map = None;
    state.surface = state.benchmark_previous_surface.take();
    state.surface_sampler = state.benchmark_previous_surface_sampler.take();
    state.surface_chunk_residency.clear();
    if let Some(position) = state.benchmark_previous_position.take() {
        state.position = position;
    }
    state.benchmark_cleanup_pending = true;
    state.dirty = true;
}

fn cleanup_benchmark_spatial_scene(
    mut commands: Commands,
    mut state: ResMut<SpatialExplorationState>,
    roots: Query<Entity, With<SpatialSceneRoot>>,
    world_entities: Query<Entity, With<SpatialWorldEntity>>,
) {
    if !state.benchmark_cleanup_pending {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    for entity in &world_entities {
        commands.entity(entity).despawn();
    }
    state.benchmark_cleanup_pending = false;
}

fn announce_location(state: &mut SpatialExplorationState, location_name: &str) {
    state.location_notice = Some(format!("You arrive at {location_name}."));
    state.location_notice_remaining_seconds = LOCATION_NOTICE_DURATION_SECONDS;
    state.dirty = true;
}

fn advance_location_notice(state: &mut SpatialExplorationState, delta_seconds: f32) {
    if state.location_notice.is_none() {
        return;
    }

    let elapsed = if delta_seconds.is_finite() {
        delta_seconds.max(0.0)
    } else {
        0.0
    };
    if elapsed == 0.0 {
        return;
    }

    state.location_notice_remaining_seconds =
        (state.location_notice_remaining_seconds - elapsed).max(0.0);
    if state.location_notice_remaining_seconds <= f32::EPSILON {
        state.location_notice = None;
        state.location_notice_remaining_seconds = 0.0;
        state.dirty = true;
    }
}

// The panel faces south: east is left and west is right. The sun's daytime
// arc and the moon's night path both travel left-to-right across fixed
// two-hour world-clock anchors, with minute-level interpolation while the
// same celestial body remains in the sky.
fn sky_visual_at(time_points: u32, minutes_into_time_point: u8) -> SkyVisual {
    let mut current = sky_visual_slot(time_points);
    let next = sky_visual_slot(time_points % 12 + 1);
    if current.celestial == next.celestial {
        let progress = f32::from(minutes_into_time_point.min(119)) / 120.0;
        current.celestial_x += (next.celestial_x - current.celestial_x) * progress;
        current.celestial_y += (next.celestial_y - current.celestial_y) * progress;
    }
    current
}

fn sky_visual_slot(time_points: u32) -> SkyVisual {
    match time_points % 12 {
        0 => SkyVisual {
            background: bevy_presentation::THEME_SKY_NIGHT,
            celestial: CelestialBody::Moon,
            celestial_x: 70.0,
            celestial_y: 9.0,
            warm_horizon: false,
        },
        1 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DAWN,
            celestial: CelestialBody::Moon,
            celestial_x: 82.0,
            celestial_y: 13.0,
            warm_horizon: true,
        },
        2 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DAWN,
            celestial: CelestialBody::Sun,
            celestial_x: 22.0,
            celestial_y: 18.0,
            warm_horizon: true,
        },
        3 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DAY,
            celestial: CelestialBody::Sun,
            celestial_x: 34.0,
            celestial_y: 13.0,
            warm_horizon: false,
        },
        4 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DAY,
            celestial: CelestialBody::Sun,
            celestial_x: 46.0,
            celestial_y: 9.0,
            warm_horizon: false,
        },
        5 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DAY,
            celestial: CelestialBody::Sun,
            celestial_x: 58.0,
            celestial_y: 7.0,
            warm_horizon: false,
        },
        6 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DAY,
            celestial: CelestialBody::Sun,
            celestial_x: 70.0,
            celestial_y: 9.0,
            warm_horizon: false,
        },
        7 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DUSK,
            celestial: CelestialBody::Sun,
            celestial_x: 82.0,
            celestial_y: 18.0,
            warm_horizon: true,
        },
        8 => SkyVisual {
            background: bevy_presentation::THEME_SKY_DUSK,
            celestial: CelestialBody::Moon,
            celestial_x: 22.0,
            celestial_y: 18.0,
            warm_horizon: true,
        },
        9 => SkyVisual {
            background: bevy_presentation::THEME_SKY_NIGHT,
            celestial: CelestialBody::Moon,
            celestial_x: 34.0,
            celestial_y: 13.0,
            warm_horizon: false,
        },
        10 => SkyVisual {
            background: bevy_presentation::THEME_SKY_NIGHT,
            celestial: CelestialBody::Moon,
            celestial_x: 46.0,
            celestial_y: 9.0,
            warm_horizon: false,
        },
        11 => SkyVisual {
            background: bevy_presentation::THEME_SKY_NIGHT,
            celestial: CelestialBody::Moon,
            celestial_x: 58.0,
            celestial_y: 7.0,
            warm_horizon: false,
        },
        _ => unreachable!(),
    }
}

fn load_celestial_art(
    mut images: ResMut<Assets<Image>>,
    mut celestial: ResMut<CelestialArtAssets>,
) {
    const REFERENCE: &str = "world/celestial/sun-moon.png";
    match crate::asset_loading::load_image_from_data(&mut images, REFERENCE) {
        Ok(image) => {
            let Some(source) = images.get(&image) else {
                warn!("Could not inspect celestial world art {REFERENCE}");
                return;
            };
            let Some((sun_rect, moon_rect)) = celestial_source_rects(source.size()) else {
                warn!("Celestial world art {REFERENCE} must be a landscape two-panel image");
                return;
            };
            celestial.image = Some(image);
            celestial.sun_rect = Some(sun_rect);
            celestial.moon_rect = Some(moon_rect);
        }
        Err(error) => warn!("Could not load celestial world art {REFERENCE}: {error}"),
    }
}

fn celestial_source_rects(size: UVec2) -> Option<(Rect, Rect)> {
    if size.x <= size.y || size.x < 2 || size.y == 0 {
        return None;
    }
    let width = size.x as f32;
    let height = size.y as f32;
    Some((
        Rect::new(width * 0.04, height * 0.10, width * 0.49, height * 0.90),
        Rect::new(width * 0.52, height * 0.10, width * 0.98, height * 0.90),
    ))
}

fn spatial_header_label(sandbox_mode: bool, map_seed: u64) -> Option<String> {
    sandbox_mode.then(|| format!("WORLD LAB - PLAY TEST / SEED {map_seed}"))
}

pub(crate) fn sandbox_map(state: &SpatialExplorationState) -> Option<&LocalMap> {
    state.sandbox_map.as_ref()
}

pub(crate) fn sandbox_map_mut(state: &mut SpatialExplorationState) -> Option<&mut LocalMap> {
    if state.sandbox_mode {
        return None;
    }
    state.dirty = true;
    state.sandbox_map.as_mut()
}

pub(crate) fn set_sandbox_map(state: &mut SpatialExplorationState, map: LocalMap) {
    if state.sandbox_mode {
        return;
    }
    state.sandbox_map = Some(map);
    state.sandbox_actor_entities.clear();
    state.dirty = true;
}

pub(crate) fn set_sandbox_actor_entities(
    state: &mut SpatialExplorationState,
    entities: &[(EntityId, SpatialEntityKind)],
) {
    if state.sandbox_mode {
        return;
    }
    state.sandbox_actor_entities = entities.to_vec();
    state.dirty = true;
}

pub(crate) fn start_sandbox_playtest(
    state: &mut SpatialExplorationState,
    navigation: &mut NavigationState,
) -> bool {
    let Some(map) = state.sandbox_map.clone() else {
        return false;
    };
    let location_id = map.location_id.clone();
    let area_id = format!("sandbox-area.{location_id}");
    let position = Vec2::new(f32::from(map.entry.x) + 0.5, f32::from(map.entry.y) + 0.5);

    state.maps.clear();
    state.maps.insert(area_id.clone(), map);
    state.position = position;
    state.session = Some(ExplorationSession {
        area_id,
        location_id,
        position: GridPosition {
            x: position.x.floor() as u16,
            y: position.y.floor() as u16,
        },
    });
    state.interaction_wheel = None;
    state.sandbox_mode = true;
    state.biome = None;
    state.surface = None;
    state.surface_sampler = None;
    state.surface_chunk_residency.clear();
    state.geology = None;
    state.location_notice = None;
    state.location_notice_remaining_seconds = 0.0;
    state.message =
        Some("Play-test the generated space. Back returns to the World Lab editor.".to_string());
    state.dirty = true;
    map_mark_discovered(state, position);

    navigation.return_screen = Some(ScreenId::WorldLab);
    navigation.current_screen = Some(ScreenId::SpatialExploration);
    navigation.selected = 0;
    true
}

fn should_refresh_spatial_scene(
    previous_screen: Option<ScreenId>,
    current_screen: Option<ScreenId>,
) -> bool {
    current_screen == Some(ScreenId::SpatialExploration)
        && previous_screen != Some(ScreenId::SpatialExploration)
}

fn refresh_spatial_scene_on_reentry(
    navigation: Res<NavigationState>,
    lifecycle: Res<LifecycleState>,
    mut state: ResMut<SpatialExplorationState>,
) {
    if should_refresh_spatial_scene(state.last_navigation_screen, navigation.current_screen) {
        let area_id = state
            .session
            .as_ref()
            .map(|session| session.area_id.clone());
        if let (Some(area_id), Some(game_session)) = (area_id, lifecycle.session.as_ref()) {
            let saved_map = game_session
                .state
                .world
                .spatial_area_by_id(&area_id)
                .map(|area| area.geometry.clone());
            if let Some(saved_map) = saved_map {
                state.maps.insert(area_id, saved_map);
            }
        }
        state.dirty = true;
    }
    state.last_navigation_screen = navigation.current_screen;
}

fn spatial_camera_viewport_top(scale_factor: f32) -> u32 {
    ((SPATIAL_ROOT_PADDING_PX + SPATIAL_HEADER_HEIGHT_PX + SPATIAL_ROOT_GAP_PX)
        * scale_factor.max(1.0))
    .round() as u32
}

fn sync_spatial_camera_viewport(
    navigation: Res<NavigationState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<&mut Camera, With<SpatialWorldCamera>>,
) {
    let active = navigation.current_screen == Some(ScreenId::SpatialExploration);
    let viewport = if active {
        let Ok(window) = windows.single() else {
            return;
        };
        let top = spatial_camera_viewport_top(window.resolution.scale_factor());
        let width = window.resolution.physical_width();
        let height = window.resolution.physical_height();
        let top = top.min(height.saturating_sub(1));
        Some(Viewport {
            physical_position: UVec2::new(0, top),
            physical_size: UVec2::new(width.max(1), height.saturating_sub(top).max(1)),
            depth: 0.0..1.0,
        })
    } else {
        None
    };

    for mut camera in &mut cameras {
        camera.viewport = viewport.clone();
    }
}

fn update_spatial_location_notice(
    time: Res<Time>,
    navigation: Res<NavigationState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    mut state: ResMut<SpatialExplorationState>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration) || runtime_state.is_paused()
    {
        return;
    }
    advance_location_notice(&mut state, time.delta_secs());
}

fn update_shaft_transit(
    time: Res<Time>,
    mut state: ResMut<SpatialExplorationState>,
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    mut overlays: Query<&mut BackgroundColor, With<SpatialShaftTransitOverlay>>,
    mut captions: Query<&mut Text, With<SpatialShaftTransitCaption>>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration) {
        return;
    }
    let mut pending_transition = None;
    if let Some(transit) = state.shaft_transit.as_mut() {
        let delta = time.delta_secs();
        transit.elapsed_seconds += if delta.is_finite() {
            delta.clamp(0.0, 0.1)
        } else {
            0.0
        };
        if !transit.transitioned && transit.elapsed_seconds >= SHAFT_TRANSITION_SECONDS {
            transit.transitioned = true;
            pending_transition = Some(transit.clone());
            state.dirty = true;
        }
    }
    if let Some(transit) = pending_transition {
        if let Err(message) = travel_to_location(
            &mut state,
            &mut lifecycle,
            &mut navigation,
            transit.target_location_id,
            Some(&transit.route_id),
            Some(transit.destination_position),
            "The vertical passage could not be traversed.",
        ) {
            state.message = Some(message.to_string());
        }
        state.player_animation.set_motion(
            0.0,
            if transit.ascending { -1.0 } else { 1.0 },
            true,
            1.0,
        );
        state.dirty = true;
    }

    let Some(transit) = state.shaft_transit.as_ref() else {
        return;
    };
    if transit.elapsed_seconds >= SHAFT_TRAVERSAL_DURATION_SECONDS {
        state.shaft_transit = None;
        state.player_animation.stop();
        state.dirty = true;
        return;
    }

    let alpha = if transit.elapsed_seconds < SHAFT_FADE_IN_SECONDS {
        (transit.elapsed_seconds / SHAFT_FADE_IN_SECONDS).clamp(0.0, 1.0)
    } else if transit.elapsed_seconds < SHAFT_FADE_OUT_START_SECONDS {
        1.0
    } else {
        1.0 - ((transit.elapsed_seconds - SHAFT_FADE_OUT_START_SECONDS)
            / (SHAFT_TRAVERSAL_DURATION_SECONDS - SHAFT_FADE_OUT_START_SECONDS))
            .clamp(0.0, 1.0)
    };
    if let Ok(mut background) = overlays.single_mut() {
        *background = BackgroundColor(Color::srgba(0.0, 0.0, 0.0, alpha));
    }
    if let Ok(mut caption) = captions.single_mut() {
        *caption = Text::new(if transit.transitioned {
            "Emerging on the other side..."
        } else if transit.ascending {
            "Climbing out..."
        } else {
            "Climbing down..."
        });
    }
}

fn update_route_transit(
    time: Res<Time>,
    mut state: ResMut<SpatialExplorationState>,
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    mut boat: Query<(&SpatialTransitMarker, &mut Node)>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration) {
        return;
    }

    let mut completed = false;
    let mut rebuild_scene = false;
    let mut progress = 0.15_f32;
    if let Some(transit) = state.route_transit.as_mut() {
        let delta = time.delta_secs();
        let delta_seconds = if delta.is_finite() {
            delta.max(0.0)
        } else {
            0.0
        };

        if transit.journey.is_some() {
            let journey_finished = if let Some(journey) = transit.journey.as_mut() {
                journey.elapsed_seconds += delta_seconds;
                progress = 0.15
                    + (journey.elapsed_seconds / ROUTE_JOURNEY_DURATION_SECONDS).clamp(0.0, 1.0)
                        * 0.70;
                journey.elapsed_seconds >= ROUTE_JOURNEY_DURATION_SECONDS
            } else {
                false
            };
            if journey_finished {
                transit.journey = None;
                transit.elapsed_seconds = 0.0;
                if transit.crossings.is_empty() {
                    completed = true;
                } else {
                    rebuild_scene = true;
                }
            }
        } else if transit.crossing_index < transit.crossings.len() {
            transit.elapsed_seconds += delta_seconds;
            let elapsed = transit.elapsed_seconds;
            let stage = if elapsed < ROUTE_APPROACH_SECONDS {
                RouteTransitStage::Boarding
            } else if elapsed < ROUTE_EXIT_START_SECONDS {
                RouteTransitStage::Crossing
            } else {
                RouteTransitStage::Landing
            };
            if stage != transit.stage {
                transit.stage = stage;
                rebuild_scene = true;
            }
            progress = 0.15 + (elapsed / ROUTE_CROSSING_DURATION_SECONDS).clamp(0.0, 1.0) * 0.70;
            if elapsed >= ROUTE_CROSSING_DURATION_SECONDS {
                transit.crossing_index += 1;
                transit.elapsed_seconds = 0.0;
                transit.stage = RouteTransitStage::Boarding;
                if transit.crossing_index >= transit.crossings.len() {
                    completed = true;
                } else {
                    rebuild_scene = true;
                    progress = 0.15;
                }
            }
        } else {
            completed = true;
        }
    }

    for (marker_visual, mut node) in &mut boat {
        if marker_visual.0 {
            node.left = percent(progress * 100.0);
        } else {
            node.top = percent(progress * 100.0);
        }
    }
    if rebuild_scene {
        state.dirty = true;
    }
    if completed {
        let Some(transit) = state.route_transit.take() else {
            return;
        };
        state.dirty = true;
        if let Err(message) = travel_to_location(
            &mut state,
            &mut lifecycle,
            &mut navigation,
            transit.target_location_id,
            Some(&transit.route_id),
            None,
            "The route crossing could not be completed.",
        ) {
            state.message = Some(message.to_string());
            state.dirty = true;
        }
    }
}

pub(crate) fn install(app: &mut App) {
    physics::install(app);
    app.add_message::<SpatialInteractionRequest>()
        .init_resource::<SpatialExplorationState>()
        .init_resource::<SpatialJoystickState>()
        .init_resource::<SpatialControlTouchState>()
        .init_resource::<SpatialCharacterCompositionCache>()
        .init_resource::<SurfaceTerrainMeshCache>()
        .init_resource::<ProceduralGroundArtCache>()
        .init_resource::<CelestialArtAssets>()
        .add_systems(
            Startup,
            (setup_spatial_render_assets, load_celestial_art).chain(),
        )
        .add_systems(
            Update,
            (
                (
                    refresh_spatial_scene_on_reentry,
                    update_spatial_location_notice,
                    update_route_transit,
                    update_shaft_transit,
                    physics::prepare_physics_world,
                    spatial_input,
                    physics::apply_character_input,
                )
                    .chain()
                    .before(physics::PhysicsSet::SyncBackend),
                physics::commit_character_position.after(physics::PhysicsSet::Writeback),
                (
                    (
                        update_spatial_wheel_animation,
                        advance_spatial_world_clock,
                        sync_spatial_camera_viewport,
                        update_spatial_world,
                        update_spatial_context_prompt,
                        update_spatial_control_feedback,
                        refresh_spatial_investigation_control,
                    )
                        .chain(),
                    ((
                        (
                            (cleanup_benchmark_spatial_scene, render_spatial_screen).chain(),
                            (
                                advance_spatial_actor_animations,
                                sync_spatial_time_presentation,
                            )
                                .chain(),
                        )
                            .chain(),
                        (sync_spatial_interaction_wheel, update_spatial_wheel_anchor).chain(),
                    )
                        .chain(),)
                        .chain()
                        .after(physics::commit_character_position),
                ),
            ),
        );
    #[cfg(target_os = "android")]
    app.add_systems(
        Update,
        (update_virtual_joystick, spatial_control_touch_input)
            .chain()
            .before(spatial_input),
    );
}

fn location_entry_spatial_origin(
    game: &GameState,
    location_id: EntityId,
    area_id: &str,
    map_width: u16,
    map_height: u16,
    entry_tile: GridPosition,
) -> Option<LocalSpatialAreaOrigin> {
    if let Some(area) = game.world.spatial_area_by_id(area_id).filter(|area| {
        area.owner_location_id == Some(location_id)
            && area.environment != SpatialEnvironment::Uncalibrated
    }) {
        if let Some(global_position) = area.transform.global_position_at_tile_center(entry_tile) {
            return Some(LocalSpatialAreaOrigin {
                global_position,
                local_position: Vec2::new(
                    f32::from(entry_tile.x) + 0.5,
                    f32::from(entry_tile.y) + 0.5,
                ),
                tile_size_mm: area.transform.tile_size_mm.max(1),
            });
        }
    }

    let world = &game.world;
    let location = world.location_by_id(location_id)?;
    let seed = world
        .geography_seed
        .or_else(|| world.generation.as_ref().map(|generation| generation.seed))?;
    let anchor = world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)?
        .anchor;
    let blueprint = world.spatial_area_blueprint_by_id(area_id);
    let environment = if anchor.stratum < 0 {
        SpatialEnvironment::Underground
    } else {
        blueprint
            .map(|blueprint| blueprint.environment)
            .or(location.spatial_environment)
            .unwrap_or(match location.spatial_layout.as_deref() {
                Some("shrine_chamber") => SpatialEnvironment::Interior,
                Some(_) => SpatialEnvironment::Uncalibrated,
                None => SpatialEnvironment::Surface,
            })
    };
    let tile_size_mm = blueprint.map_or_else(
        || {
            if environment == SpatialEnvironment::Surface && location.spatial_layout.is_none() {
                u32::try_from(LOCAL_SURFACE_TILE_SIZE_MM).ok()
            } else {
                Some(1_000)
            }
        },
        |blueprint| Some(blueprint.tile_size_mm),
    )?;

    let continuous_surface = environment == SpatialEnvironment::Surface
        && i64::from(tile_size_mm) == LOCAL_SURFACE_TILE_SIZE_MM;
    let global_position = if continuous_surface {
        if map_width == 0
            || map_height == 0
            || entry_tile.x >= map_width
            || entry_tile.y >= map_height
        {
            return None;
        }
        let surface_anchor = anchor.surface_reference_position()?;
        let tile_size_mm_i64 = i64::from(tile_size_mm);
        let width_mm = i64::from(map_width).checked_mul(tile_size_mm_i64)?;
        let height_mm = i64::from(map_height).checked_mul(tile_size_mm_i64)?;
        let entry_center_x_mm = i64::from(entry_tile.x)
            .checked_mul(tile_size_mm_i64)?
            .checked_add(tile_size_mm_i64 / 2)?;
        let entry_center_z_mm = i64::from(entry_tile.y)
            .checked_mul(tile_size_mm_i64)?
            .checked_add(tile_size_mm_i64 / 2)?;
        let x_mm = surface_anchor
            .x_mm
            .checked_add(blueprint.map_or(0, |value| value.horizontal_offset_x_mm))?
            .checked_add(entry_center_x_mm.checked_sub(width_mm / 2)?)?;
        let z_mm = surface_anchor
            .z_mm
            .checked_add(blueprint.map_or(0, |value| value.horizontal_offset_z_mm))?
            .checked_add(entry_center_z_mm.checked_sub(height_mm / 2)?)?;
        let (_, ruleset_version) = world_surface_context(game);
        let y_mm = crate::geography::local_surface::sample_surface_height_above_sea_level_mm(
            seed,
            ruleset_version,
            x_mm,
            z_mm,
        )?
        .checked_add(blueprint.map_or(0, |value| value.floor_level_offset_mm))?;
        GlobalSpatialPosition { x_mm, y_mm, z_mm }
    } else {
        let mut global_position = match environment {
            SpatialEnvironment::Underground if anchor.stratum < 0 => {
                crate::geography::cave_elevation::position_for_macro_coordinate_with_version(
                    seed,
                    world.geography_ruleset_version,
                    world.cave_elevation_model_version,
                    anchor,
                )?
            }
            SpatialEnvironment::Surface | SpatialEnvironment::Interior if anchor.stratum == 0 => {
                let surface = crate::geography::terrain::sample_surface(
                    seed,
                    world.geography_ruleset_version,
                    anchor,
                )?;
                anchor.surface_position_at_elevation(surface.elevation_q16())?
            }
            SpatialEnvironment::Uncalibrated
            | SpatialEnvironment::Underground
            | SpatialEnvironment::Surface
            | SpatialEnvironment::Interior => return None,
        };
        global_position.x_mm = global_position
            .x_mm
            .checked_add(blueprint.map_or(0, |value| value.horizontal_offset_x_mm))?;
        global_position.z_mm = global_position
            .z_mm
            .checked_add(blueprint.map_or(0, |value| value.horizontal_offset_z_mm))?;
        global_position.y_mm = global_position
            .y_mm
            .checked_add(blueprint.map_or(0, |value| value.floor_level_offset_mm))?;
        global_position
    };

    Some(LocalSpatialAreaOrigin {
        global_position,
        local_position: Vec2::new(f32::from(entry_tile.x) + 0.5, f32::from(entry_tile.y) + 0.5),
        tile_size_mm,
    })
}

pub(crate) fn enter(
    state: &mut SpatialExplorationState,
    game: &GameState,
    navigation: &mut NavigationState,
) {
    state.surface_chunk_residency.clear();
    state.session = None;
    let previous_maps = std::mem::take(&mut state.maps);
    state.area_surfaces.clear();
    state.area_streaming_plan = None;
    state.area_streaming_center = None;
    state.presentation_origin = None;
    state.camera_rebase_pending = false;
    state.position_valid_for_area = false;
    state.physics_global_position = None;
    state.local_spatial_origin = None;
    state.connector_traversal = None;
    state.connector_presentation_offset = Vec2::ZERO;
    state.surface_sampler = None;
    state.sandbox_mode = false;
    state.route_transit = None;
    state.clock_elapsed_seconds = 0.0;
    let Some(location) = game.world.location_by_id(game.character.location_id) else {
        warn!(
            character_location_id = game.character.location_id,
            world_id = game.world.id,
            "Cannot enter spatial exploration because the character's location is missing"
        );
        state.biome = None;
        state.surface = None;
        state.surface_sampler = None;
        state.geology = None;
        state.message =
            Some("The character's starting location is missing from this world.".to_string());
        state.dirty = true;
        return;
    };
    let location_id = format!("location.{}", location.id);
    let map_frontiers = frontier::frontier_targets_for_location(&game.world, location.id);
    let mut map_routes = game
        .world
        .routes_from(location.id)
        .map(|(route, target_location_id)| {
            let geography = route.geography.as_ref();
            let profile = geography
                .map(|geography| geography.profile)
                .filter(|profile| *profile != RouteProfile::Unavailable);
            let authored_preference = game.campaign_content.as_ref().and_then(|content| {
                let source = content
                    .world
                    .locations
                    .iter()
                    .find(|entry| entry.name == location.name)?;
                let target_name = game.world.location_by_id(target_location_id)?.name.as_str();
                let target = content
                    .world
                    .locations
                    .iter()
                    .find(|entry| entry.name == target_name)?;
                source.exit_preference(&target.id)
            });
            let preferred_side = authored_preference.map(|(side, _)| side).or_else(|| {
                geography
                    .and_then(|geography| {
                        geography.heading_from(route.location_a_id == location.id)
                    })
                    .map(|heading| match heading {
                        RouteHeading::North => crate::spatial::MapExitSide::North,
                        RouteHeading::East => crate::spatial::MapExitSide::East,
                        RouteHeading::South => crate::spatial::MapExitSide::South,
                        RouteHeading::West => crate::spatial::MapExitSide::West,
                    })
            });
            MapRouteDestination {
                route_id: route.id.clone(),
                target_location_id,
                profile,
                preferred_side,
                preferred_edge_offset_q16: authored_preference.and_then(|(_, offset)| offset),
                frontier_id: route
                    .id
                    .strip_prefix("route.")
                    .filter(|id| id.starts_with("frontier."))
                    .map(str::to_string),
            }
        })
        .collect::<Vec<_>>();
    let world_seed = game
        .world
        .generation
        .map(|generation| generation.seed)
        .unwrap_or(game.world.id);

    let requested_area_id = game
        .character
        .exploration_session
        .as_ref()
        .filter(|session| session.location_id == location_id)
        .map(|session| session.area_id.clone())
        .filter(|area_id| {
            game.world
                .spatial_area_by_id(area_id)
                .is_some_and(|area| area.owner_location_id == Some(location.id))
                || game
                    .world
                    .spatial_area_blueprint_by_id(area_id)
                    .is_some_and(|blueprint| blueprint.owner_location_id == location.id)
        });
    let area_id =
        requested_area_id.unwrap_or_else(|| game.world.primary_spatial_area_id(location.id));
    let existing_area = game
        .world
        .spatial_area_by_id(&area_id)
        .filter(|area| area.owner_location_id == Some(location.id));
    let blueprint = game.world.spatial_area_blueprint_by_id(&area_id);
    let area_environment = blueprint
        .map(|blueprint| blueprint.environment)
        .or_else(|| existing_area.map(|area| area.environment))
        .or(location.spatial_environment)
        .unwrap_or(match location.spatial_layout.as_deref() {
            Some("shrine_chamber") => SpatialEnvironment::Interior,
            Some(_) => SpatialEnvironment::Uncalibrated,
            None => SpatialEnvironment::Surface,
        });
    if area_environment == SpatialEnvironment::Surface {
        map_routes.retain(|route| {
            game.world
                .location_by_id(route.target_location_id)
                .is_none_or(|target| {
                    target.spatial_environment != Some(SpatialEnvironment::Surface)
                })
        });
    }
    let area_layout_id = blueprint
        .and_then(|blueprint| blueprint.layout_id.as_deref())
        .or_else(|| existing_area.and_then(|area| area.geometry.layout_id.as_deref()))
        .or(location.spatial_layout.as_deref());
    let map_config = blueprint
        .map(|blueprint| LocalMapConfig {
            width: blueprint.width,
            height: blueprint.height,
        })
        .or_else(|| {
            existing_area.map(|area| LocalMapConfig {
                width: area.geometry.width,
                height: area.geometry.height,
            })
        })
        .unwrap_or_else(|| local_map_config_for_layout(area_layout_id));
    let area_is_primary = game.world.primary_spatial_area_id(location.id) == area_id;
    let area_tile_size_mm = blueprint
        .map(|blueprint| blueprint.tile_size_mm)
        .or_else(|| {
            existing_area
                .map(|area| area.transform.tile_size_mm)
                .filter(|tile_size_mm| *tile_size_mm > 0)
        })
        .unwrap_or_else(|| {
            if area_layout_id.is_none() {
                LOCAL_SURFACE_TILE_SIZE_MM as u32
            } else {
                1_000
            }
        });
    let generic_outdoor = area_environment == SpatialEnvironment::Surface
        && area_tile_size_mm == LOCAL_SURFACE_TILE_SIZE_MM as u32;
    let surface = if generic_outdoor {
        location_surface(game, location.id, &area_id, map_config)
    } else {
        None
    };
    let preferred_river_crossings = surface
        .as_ref()
        .map(|surface| route_local_river_crossing_targets(game, location.id, surface))
        .unwrap_or_default();
    if let Some(surface) = surface.as_ref() {
        for map_route in &mut map_routes {
            let authored_preference = game.campaign_content.as_ref().and_then(|content| {
                let source = content
                    .world
                    .locations
                    .iter()
                    .find(|entry| entry.name == location.name)?;
                let target_name = game
                    .world
                    .location_by_id(map_route.target_location_id)?
                    .name
                    .as_str();
                let target = content
                    .world
                    .locations
                    .iter()
                    .find(|entry| entry.name == target_name)?;
                source.exit_preference(&target.id)
            });
            if authored_preference.is_some() {
                continue;
            }
            let Some((geography, from_a)) =
                game.world
                    .route_by_id(&map_route.route_id)
                    .and_then(|route| {
                        route
                            .geography
                            .as_ref()
                            .map(|geography| (geography, route.location_a_id == location.id))
                    })
            else {
                continue;
            };
            if let Some(edge) = surface.route_edge(&geography.path, from_a) {
                map_route.preferred_side = Some(match edge.side {
                    crate::geography::local_surface::LocalSurfaceEdgeSide::North => {
                        crate::spatial::MapExitSide::North
                    }
                    crate::geography::local_surface::LocalSurfaceEdgeSide::East => {
                        crate::spatial::MapExitSide::East
                    }
                    crate::geography::local_surface::LocalSurfaceEdgeSide::South => {
                        crate::spatial::MapExitSide::South
                    }
                    crate::geography::local_surface::LocalSurfaceEdgeSide::West => {
                        crate::spatial::MapExitSide::West
                    }
                });
                map_route.preferred_edge_offset_q16 = Some(edge.offset_q16);
            }
        }
    }
    let generation_key = blueprint.map_or_else(
        || location_id.clone(),
        |blueprint| format!("{location_id}#area:{}", blueprint.local_key),
    );
    let expected_generation_seed = crate::spatial::local_map_seed(world_seed, &generation_key);
    let expected_layout_id = if surface.is_some() {
        area_layout_id.filter(|layout| {
            matches!(
                *layout,
                "ashen_gate_causeway" | "hollow_market_square" | "old_shrine_forecourt"
            )
        })
    } else {
        area_layout_id
    };
    let mut map = if let Some(existing) = existing_area {
        existing.geometry.clone()
    } else if blueprint.is_some()
        && previous_maps.get(&area_id).is_some_and(|prefetched| {
            prefetched.location_id == location_id
                && prefetched.seed == expected_generation_seed
                && prefetched.width == map_config.width
                && prefetched.height == map_config.height
                && prefetched.generator_version == crate::spatial::LOCAL_MAP_GENERATOR_VERSION
                && prefetched.layout_id.as_deref() == expected_layout_id
        })
    {
        previous_maps
            .get(&area_id)
            .expect("prefetched geometry was validated")
            .clone()
    } else {
        let mut generated = if let Some(surface) = surface.as_ref() {
            generate_local_map_with_surface_and_crossings(
                world_seed,
                generation_key,
                map_config,
                surface,
                &preferred_river_crossings,
            )
        } else {
            generate_local_map_with_layout(world_seed, generation_key, map_config, area_layout_id)
        };
        generated.location_id = location_id.clone();
        if surface.is_some() {
            crate::spatial::apply_local_map_layout(&mut generated, area_layout_id);
        }
        if let Some(entry) = blueprint.and_then(|blueprint| blueprint.entry_position) {
            if entry.x < generated.width
                && entry.y < generated.height
                && generated.is_walkable(entry)
            {
                generated.entry = entry;
            }
        }
        if area_is_primary {
            configure_map_routes(&mut generated, &map_routes);
        }

        let discoveries = game
            .campaign_content
            .as_ref()
            .and_then(|content| {
                content
                    .world
                    .locations
                    .iter()
                    .find(|content_location| content_location.name == location.name)
            })
            .map(|content_location| {
                content_location
                    .spatial_discoveries
                    .iter()
                    .map(|discovery| SpatialDiscoveryDefinition {
                        id: discovery.id.clone(),
                        title: discovery.title.clone(),
                        description: discovery.description.clone(),
                        prerequisites: discovery.requires_evidence.clone(),
                        any_prerequisites: discovery.requires_any_evidence.clone(),
                        conclusion_prerequisites: discovery.requires_conclusions.clone(),
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if area_is_primary {
            apply_authored_spatial_discoveries(&mut generated, &discoveries);
        }
        generated
    };
    state.biome = if matches!(
        area_environment,
        SpatialEnvironment::Interior
            | SpatialEnvironment::Underground
            | SpatialEnvironment::Uncalibrated
    ) || map.layout_id.as_deref() == Some("shrine_chamber")
    {
        None
    } else {
        location_biome(game, location.id)
    };
    state.surface = surface;
    state.surface_sampler = state.surface.as_ref().map(|_| world_surface_sampler(game));
    state.geology = if area_environment == SpatialEnvironment::Underground {
        None
    } else {
        location_geology(game, location.id)
    };
    let placement_transform = existing_area
        .filter(|area| area.environment != SpatialEnvironment::Uncalibrated)
        .map(|area| area.transform.clone())
        .or_else(|| {
            location_entry_spatial_origin(
                game,
                location.id,
                &area_id,
                map.width,
                map.height,
                map.entry,
            )
            .and_then(|origin| {
                let blueprint = game.world.spatial_area_blueprint_by_id(&area_id);
                let reference_global_position =
                    crate::spatial_chunks::GlobalSpatialPosition {
                        x_mm: origin.global_position.x_mm.checked_sub(
                            blueprint.map_or(0, |value| value.horizontal_offset_x_mm),
                        )?,
                        y_mm: origin.global_position.y_mm.checked_sub(
                            blueprint.map_or(0, |value| value.floor_level_offset_mm),
                        )?,
                        z_mm: origin.global_position.z_mm.checked_sub(
                            blueprint.map_or(0, |value| value.horizontal_offset_z_mm),
                        )?,
                    };
                Some(SpatialAreaTransform {
                    version: crate::spatial::SPATIAL_AREA_TRANSFORM_VERSION,
                    reference_tile: Some(map.entry),
                    reference_global_position: Some(reference_global_position),
                    tile_size_mm: origin.tile_size_mm,
                    horizontal_offset_x_mm: blueprint
                        .map_or(0, |value| value.horizontal_offset_x_mm),
                    horizontal_offset_z_mm: blueprint
                        .map_or(0, |value| value.horizontal_offset_z_mm),
                    floor_level_offset_mm: blueprint.map_or(0, |value| value.floor_level_offset_mm),
                })
            })
        });
    // Reconcile every authoritative route into an existing map. Established
    // passages retain their IDs and positions; newly added routes append exits.
    if area_is_primary {
        configure_map_routes(&mut map, &map_routes);
        configure_map_frontiers(&mut map, &map_frontiers);
        let cave_targets =
            crate::geography::caves::connection_targets_for_location(&game.world, location.id);
        if let Some(transform) = placement_transform.as_ref() {
            configure_map_cave_connections_with_transform(
                &mut map,
                &cave_targets,
                &map_routes,
                transform,
                area_environment,
            );
        }
    }
    configure_map_area_connections(
        &mut map,
        &game.world.spatial_area_connections,
        &area_id,
        location.id,
    );
    if !location.dangerous {
        let prototype_poi_id = format!("{location_id}.poi.initial_discovery");
        map.points_of_interest
            .retain(|poi| poi.id != prototype_poi_id);
    }
    let avoid_position = game
        .character
        .exploration_session
        .as_ref()
        .filter(|session| session.location_id == location_id && session.area_id == area_id)
        .and(game.character.exploration_position)
        .map(|position| GridPosition {
            x: position
                .x
                .floor()
                .clamp(0.0, f32::from(map.width.saturating_sub(1))) as u16,
            y: position
                .y
                .floor()
                .clamp(0.0, f32::from(map.height.saturating_sub(1))) as u16,
        });
    if area_is_primary {
        crate::game::encounters::ensure_spatial_encounter_on_entry(
            game,
            location,
            &mut map,
            avoid_position,
        );
    }
    sync_map_interactable_placements(
        &mut map,
        game,
        location.id,
        &area_id,
        state.surface.as_ref(),
        placement_transform.as_ref(),
    );
    let surface_land_tiles = state.surface.as_ref().map(|surface| {
        (0..map.height)
            .flat_map(|y| (0..map.width).map(move |x| (x, y)))
            .filter(|(x, y)| {
                surface
                    .sample_at_tile(*x, *y)
                    .is_some_and(|sample| sample.water() == SurfaceWaterFeature::Land)
            })
            .count()
    });
    if surface_land_tiles == Some(0) {
        warn!(
            location = %location.name,
            location_id = location.id,
            area_id = %area_id,
            world_seed,
            "The active outdoor surface contains no land tiles; the generic local-map fallback may be in use"
        );
    }
    let preferred_entry = map.entry;
    let safe_spawn = if let (Some(surface), Some(sampler)) =
        (state.surface.as_ref(), state.surface_sampler.as_mut())
    {
        nearest_walkable_spawn_position(&map, preferred_entry, |position| {
            is_outdoor_position_walkable(&map, surface, sampler, position, None)
        })
    } else {
        nearest_walkable_spawn_position(&map, preferred_entry, |position| {
            is_position_walkable(&map, position)
        })
    };
    if let Some(position) = safe_spawn {
        map.entry = GridPosition {
            x: position.x.floor() as u16,
            y: position.y.floor() as u16,
        };
    } else {
        warn!(
            location = %location.name,
            location_id = location.id,
            area_id = %area_id,
            world_seed,
            surface_land_tiles = ?surface_land_tiles,
            "No safe player spawn position exists in the active spatial area"
        );
    }
    state.maps.insert(area_id.clone(), map);
    let map = state.maps.get(&area_id).expect("map was just inserted");
    let matching_session = game
        .character
        .exploration_session
        .as_ref()
        .filter(|session| session.location_id == location_id && session.area_id == area_id);
    let saved_global_position = matching_session
        .and(game.character.global_spatial_position)
        .and_then(|global_position| {
            let surface = state.surface.as_ref()?;
            let sampler = state.surface_sampler.as_mut()?;
            local_exploration_position_at_global_surface_position(
                map,
                surface,
                sampler,
                global_position,
            )
        })
        .filter(|position| {
            if let (Some(surface), Some(sampler)) =
                (state.surface.as_ref(), state.surface_sampler.as_mut())
            {
                is_outdoor_position_walkable(
                    map,
                    surface,
                    sampler,
                    *position,
                    matching_session.and(game.character.global_spatial_position),
                )
            } else {
                false
            }
        });
    let saved_position = matching_session
        .and(game.character.exploration_position)
        .map(|position| Vec2::new(position.x, position.y))
        .or_else(|| {
            matching_session.map(|session| {
                Vec2::new(
                    f32::from(session.position.x) + 0.5,
                    f32::from(session.position.y) + 0.5,
                )
            })
        });
    let position = saved_global_position
        .or(saved_position)
        .filter(|position| {
            if let (Some(surface), Some(sampler)) =
                (state.surface.as_ref(), state.surface_sampler.as_mut())
            {
                is_outdoor_position_walkable(map, surface, sampler, *position, None)
            } else {
                position.x >= 0.0
                    && position.y >= 0.0
                    && map.is_walkable(GridPosition {
                        x: position.x.floor() as u16,
                        y: position.y.floor() as u16,
                    })
                    && is_position_walkable(map, *position)
            }
        })
        .unwrap_or(Vec2::new(
            f32::from(map.entry.x) + 0.5,
            f32::from(map.entry.y) + 0.5,
        ));
    state.position = position;
    state.position_valid_for_area =
        safe_spawn.is_some() && local_position_is_inside_map(position, map);
    let saved_absolute_position = matching_session.and(game.character.global_spatial_position);
    let area_tile_size_mm = existing_area
        .map(|area| area.transform.tile_size_mm)
        .filter(|tile_size_mm| *tile_size_mm > 0)
        .or_else(|| {
            placement_transform
                .as_ref()
                .map(|transform| transform.tile_size_mm)
        })
        .filter(|tile_size_mm| *tile_size_mm > 0)
        .unwrap_or(1_000);
    let local_origin = saved_absolute_position
        .map(|global_position| LocalSpatialAreaOrigin {
            global_position,
            local_position: position,
            tile_size_mm: area_tile_size_mm,
        })
        .or_else(|| {
            location_entry_spatial_origin(
                game,
                location.id,
                &area_id,
                map.width,
                map.height,
                map.entry,
            )
        });
    let local_floor_position =
        local_origin.and_then(|origin| global_position_from_local_area(origin, position));
    state.physics_global_position = if state.surface.is_some() {
        saved_global_position.and(saved_absolute_position)
    } else {
        local_floor_position
    };
    state.local_spatial_origin = if state.surface.is_none() {
        local_origin
    } else {
        None
    };
    state.interaction_wheel = None;
    state.session = Some(ExplorationSession {
        area_id,
        location_id,
        position: GridPosition {
            x: position
                .x
                .floor()
                .clamp(0.0, f32::from(map.width.saturating_sub(1))) as u16,
            y: position
                .y
                .floor()
                .clamp(0.0, f32::from(map.height.saturating_sub(1))) as u16,
        },
    });
    state.message = Some(if safe_spawn.is_none() {
        format!(
            "This area has no safe starting ground. Movement is disabled. World seed: {world_seed}. Please report this issue."
        )
    } else if surface_land_tiles == Some(0) {
        format!(
            "This area's continuous surface has no land; a local-map fallback may be active. World seed: {world_seed}."
        )
    } else {
        "Explore the area. Move close to people or objects to interact.".to_string()
    });
    resume_spatial_connector_traversal(state, game);
    if state.connector_traversal.is_none() {
        map_mark_discovered(state, position);
    }
    announce_location(state, &location.name);
    state.dirty = true;
    navigation.return_screen = Some(ScreenId::SpatialExploration);
    navigation.current_screen = Some(ScreenId::SpatialExploration);
    navigation.selected = 0;
}

fn sync_map_interactable_placements(
    map: &mut LocalMap,
    game: &GameState,
    location_id: EntityId,
    area_id: &str,
    surface: Option<&LocalSurfaceMap>,
    area_transform: Option<&SpatialAreaTransform>,
) {
    let global_position_matches_area = |position: Option<GlobalSpatialPosition>| {
        let Some(position) = position else {
            return false;
        };
        if let Some(surface) = surface {
            return surface
                .tile_for_global_position(position)
                .is_some_and(|tile| {
                    map.contains(GridPosition {
                        x: tile.x,
                        y: tile.y,
                    })
                });
        }
        area_transform.is_some_and(|transform| {
            transform
                .local_tile_at_global_position(position, map.width, map.height, true)
                .is_some()
        })
    };
    let mut entities = game
        .npcs
        .iter()
        .filter(|npc| {
            game.world.spatial_area_id_for_actor(
                location_id,
                npc.id,
                SpatialEntityKind::Npc,
                npc.global_spatial_position,
            ) == area_id
                || global_position_matches_area(npc.global_spatial_position)
        })
        .map(|npc| (npc.id, SpatialEntityKind::Npc, npc.global_spatial_position))
        .chain(
            game.corpses
                .iter()
                .filter(|corpse| {
                    game.world.spatial_area_id_for_actor(
                        location_id,
                        corpse.id,
                        SpatialEntityKind::Corpse,
                        corpse.global_spatial_position,
                    ) == area_id
                        || global_position_matches_area(corpse.global_spatial_position)
                })
                .map(|corpse| {
                    (
                        corpse.id,
                        SpatialEntityKind::Corpse,
                        corpse.global_spatial_position,
                    )
                }),
        )
        .collect::<Vec<_>>();
    entities.sort_by_key(|(entity_id, kind, _)| {
        (*entity_id, matches!(*kind, SpatialEntityKind::Corpse) as u8)
    });

    if let Some(surface) = surface {
        reconcile_surface_spatial_entity_placements(map, &entities, surface);
    } else if let Some(transform) = area_transform.filter(|transform| {
        transform.tile_size_mm > 0 && transform.reference_global_position.is_some()
    }) {
        reconcile_spatial_area_entity_placements(map, &entities, transform);
    } else {
        let legacy_entities = entities
            .iter()
            .map(|(entity_id, kind, _)| (*entity_id, *kind))
            .collect::<Vec<_>>();
        ensure_spatial_entity_placements(map, &legacy_entities);
    }

    let global_projection_available = surface.is_some()
        || area_transform.is_some_and(|transform| {
            transform.tile_size_mm > 0 && transform.reference_global_position.is_some()
        });
    for ownership in game
        .world
        .spatial_actor_ownership
        .iter()
        .filter(|ownership| ownership.area_id == area_id)
    {
        let actor_has_global_position = entities.iter().any(|(entity_id, kind, global)| {
            *entity_id == ownership.entity_id && *kind == ownership.kind && global.is_some()
        });
        if global_projection_available && actor_has_global_position {
            continue;
        }
        if !map.contains(ownership.position) {
            continue;
        }
        if let Some(existing) = map.interactables.iter_mut().find(|placement| {
            placement.entity_id == ownership.entity_id && placement.kind == ownership.kind
        }) {
            existing.position = ownership.position;
        } else {
            map.interactables
                .push(crate::spatial::SpatialEntityPlacement {
                    entity_id: ownership.entity_id,
                    kind: ownership.kind,
                    position: ownership.position,
                });
        }
    }
    map.interactables.sort_by_key(|placement| {
        (
            placement.entity_id,
            matches!(placement.kind, SpatialEntityKind::Corpse) as u8,
        )
    });
}

fn setup_spatial_render_assets(
    mut commands: Commands,
    mut state: ResMut<SpatialExplorationState>,
    mut images: ResMut<Assets<Image>>,
    mut atlas_layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let player_animation_config = load_player_animation_config();
    state.player_animation = PlayerAnimation::new(player_animation_config);

    let tile_images = [
        load_spatial_image(&mut images, "spatial/terrain_floor.png"),
        load_spatial_image(&mut images, "spatial/terrain_ash.png"),
        load_spatial_image(&mut images, "spatial/terrain_rubble.png"),
        load_spatial_image(&mut images, "spatial/terrain_wall_top.png"),
    ];
    let geology_tile_image =
        load_spatial_image(&mut images, "spatial/geology_tiles.png").and_then(|image| {
            let valid = images.get(&image).is_some_and(|image| {
                image.texture_descriptor.size.width
                    == GEOLOGY_TILE_WIDTH_PX * GEOLOGY_TILE_COLUMNS
                    && image.texture_descriptor.size.height
                        == GEOLOGY_TILE_HEIGHT_PX * GEOLOGY_TILE_ROWS
            });
            if valid {
                Some(image)
            } else {
                warn!(
                    "Spatial geology tile sheet must be {}x{} pixels; using generic underground stone art instead",
                    GEOLOGY_TILE_WIDTH_PX * GEOLOGY_TILE_COLUMNS,
                    GEOLOGY_TILE_HEIGHT_PX * GEOLOGY_TILE_ROWS
                );
                None
            }
        });
    let geology_tile_layout = geology_tile_image.as_ref().map(|_| {
        atlas_layouts.add(TextureAtlasLayout::from_grid(
            UVec2::new(GEOLOGY_TILE_WIDTH_PX, GEOLOGY_TILE_HEIGHT_PX),
            GEOLOGY_TILE_COLUMNS,
            GEOLOGY_TILE_ROWS,
            None,
            None,
        ))
    });
    let cave_entrance_image =
        load_spatial_image(&mut images, "spatial/cave_entrances.png").and_then(|image| {
            let valid = images.get(&image).is_some_and(|image| {
                cave_entrance_atlas_has_expected_size(UVec2::new(
                    image.texture_descriptor.size.width,
                    image.texture_descriptor.size.height,
                ))
            });
            if valid {
                Some(image)
            } else {
                warn!(
                    "Spatial cave entrance sheet must be {}x{} pixels; using generic passage art instead",
                    CAVE_ENTRANCE_TILE_WIDTH_PX * CAVE_ENTRANCE_TILE_COLUMNS,
                    CAVE_ENTRANCE_TILE_HEIGHT_PX * CAVE_ENTRANCE_TILE_ROWS
                );
                None
            }
        });
    let cave_entrance_layout = cave_entrance_image.as_ref().map(|_| {
        atlas_layouts.add(TextureAtlasLayout::from_grid(
            UVec2::new(CAVE_ENTRANCE_TILE_WIDTH_PX, CAVE_ENTRANCE_TILE_HEIGHT_PX),
            CAVE_ENTRANCE_TILE_COLUMNS,
            CAVE_ENTRANCE_TILE_ROWS,
            None,
            None,
        ))
    });
    let wall_face_images = [
        load_spatial_image(&mut images, "spatial/wall_face_left.png"),
        load_spatial_image(&mut images, "spatial/wall_face_right.png"),
    ];
    let player_image = load_spatial_image(&mut images, "spatial/player_oathbound.png");
    let (expected_sheet_width, expected_sheet_height) = player_animation_config.sheet_dimensions();
    let player_animation_image =
        load_spatial_image(&mut images, PLAYER_ANIMATION_SHEET_REFERENCE).and_then(|image| {
            let valid = images.get(&image).is_some_and(|image| {
                image.texture_descriptor.size.width == expected_sheet_width
                    && image.texture_descriptor.size.height == expected_sheet_height
            });
            if valid {
                Some(image)
            } else {
                warn!(
                    "Spatial player animation sheet must be {}x{} pixels; using the static player sprite instead",
                    expected_sheet_width,
                    expected_sheet_height
                );
                None
            }
        });
    let player_animation_layout = Some(atlas_layouts.add(TextureAtlasLayout::from_grid(
        UVec2::new(
            player_animation_config.frame_width(),
            player_animation_config.frame_height(),
        ),
        player_animation_config.columns(),
        player_animation_config.rows(),
        None,
        None,
    )));
    let passage_image = load_spatial_image(&mut images, "spatial/passage.png");
    let poi_image = load_spatial_image(&mut images, "icons/ui/investigate.png");
    let actor_fallback_image = player_image
        .clone()
        .or_else(|| load_spatial_image(&mut images, "icons/ui/character.png"));
    let remains_fallback_image = load_spatial_image(&mut images, "icons/ui/remains.png");
    let npc_actor_image = load_spatial_actor_image(
        &mut images,
        SpatialActorVisualKind::Npc,
        actor_fallback_image.clone(),
    );
    let hostile_actor_image = load_spatial_actor_image(
        &mut images,
        SpatialActorVisualKind::HostileEncounter,
        actor_fallback_image,
    );
    let corpse_actor_image = load_spatial_actor_image(
        &mut images,
        SpatialActorVisualKind::Corpse,
        remains_fallback_image,
    );
    let prop_images = [
        load_spatial_image(&mut images, "spatial/prop_pillar.png"),
        load_spatial_image(&mut images, "spatial/prop_table.png"),
    ];
    // These shared materials give streamed terrain a complete ground layer.
    // The land relief sits behind authored floor sprites; the sea-level water
    // plane is presentation-only and does not imply known ocean bathymetry.
    let terrain_material = materials.add(ColorMaterial::from_color(Color::srgba(
        0.31, 0.38, 0.27, 0.98,
    )));
    let water_material = materials.add(ColorMaterial::from_color(Color::srgba(
        0.10, 0.18, 0.22, 0.98,
    )));
    let terrain_backdrop_material = materials.add(ColorMaterial::from_color(Color::srgba(
        0.07, 0.09, 0.08, 1.0,
    )));

    commands.insert_resource(SpatialRenderAssets {
        tile_images,
        geology_tile_image,
        geology_tile_layout,
        cave_entrance_image,
        cave_entrance_layout,
        wall_face_images,
        player_image,
        passage_image,
        poi_image,
        npc_actor_image,
        hostile_actor_image,
        corpse_actor_image,
        prop_images,
        terrain_material,
        water_material,
        terrain_backdrop_material,
        player_animation_image,
        player_animation_layout,
        player_animation_config,
    });
}

fn cave_entrance_atlas_has_expected_size(size: UVec2) -> bool {
    size == UVec2::new(
        CAVE_ENTRANCE_TILE_WIDTH_PX * CAVE_ENTRANCE_TILE_COLUMNS,
        CAVE_ENTRANCE_TILE_HEIGHT_PX * CAVE_ENTRANCE_TILE_ROWS,
    )
}

fn cave_exit_atlas_index(visual_kind: MapExitVisualKind) -> Option<usize> {
    match visual_kind {
        MapExitVisualKind::CaveEntrance => Some(2),
        MapExitVisualKind::VerticalShaft => Some(3),
        MapExitVisualKind::CavePassage => Some(5),
        _ => None,
    }
}

fn load_spatial_image(images: &mut Assets<Image>, reference: &str) -> Option<Handle<Image>> {
    match crate::asset_loading::load_image_from_data(images, reference) {
        Ok(image) => Some(image),
        Err(error) => {
            warn!("Could not load spatial asset {reference}: {error}");
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpatialActorVisualKind {
    Npc,
    HostileEncounter,
    Corpse,
    DefeatedEncounter,
}

impl SpatialActorVisualKind {
    const fn asset_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Npc => &[
                "spatial/actors/npc.png",
                "spatial/player_oathbound.png",
                "icons/ui/character.png",
            ],
            Self::HostileEncounter => &[
                "spatial/actors/hostile.png",
                "spatial/player_oathbound.png",
                "icons/ui/character.png",
            ],
            Self::Corpse | Self::DefeatedEncounter => {
                &["spatial/actors/corpse.png", "icons/ui/remains.png"]
            }
        }
    }

    fn sprite_size(self) -> Vec2 {
        match self {
            Self::Npc | Self::HostileEncounter => Vec2::new(17.0, 22.0),
            Self::Corpse | Self::DefeatedEncounter => Vec2::new(21.0, 13.0),
        }
    }

    fn tint(self) -> Color {
        match self {
            Self::Npc => Color::srgb(0.76, 0.80, 0.84),
            Self::HostileEncounter => Color::srgb(0.82, 0.29, 0.24),
            Self::Corpse => Color::srgb(0.76, 0.43, 0.38),
            Self::DefeatedEncounter => Color::srgb(0.55, 0.43, 0.39),
        }
    }

    fn ground_contact_offset(self) -> f32 {
        match self {
            Self::Npc | Self::HostileEncounter => 11.0,
            Self::Corpse | Self::DefeatedEncounter => 5.0,
        }
    }
}

fn try_load_spatial_image(images: &mut Assets<Image>, reference: &str) -> Option<Handle<Image>> {
    crate::asset_loading::load_image_from_data(images, reference).ok()
}

fn load_spatial_actor_image(
    images: &mut Assets<Image>,
    visual_kind: SpatialActorVisualKind,
    fallback: Option<Handle<Image>>,
) -> Option<Handle<Image>> {
    let dedicated_reference = visual_kind.asset_candidates()[0];
    let image = try_load_spatial_image(images, dedicated_reference).or(fallback);
    if image.is_none() {
        warn!("No available image for spatial actor visual role {visual_kind:?}");
    }
    image
}

struct SpatialActorProjection<'a> {
    map: &'a LocalMap,
    surface: Option<&'a LocalSurfaceMap>,
    origin: Option<SpatialOrigin>,
    local_origin: Option<LocalSpatialAreaOrigin>,
    presentation_offset: Vec2,
}

fn spawn_spatial_actor(
    commands: &mut Commands,
    position: GridPosition,
    visual_kind: SpatialActorVisualKind,
    animated_image: Option<Handle<Image>>,
    assets: &SpatialRenderAssets,
    projection: SpatialActorProjection<'_>,
) {
    let image = match visual_kind {
        SpatialActorVisualKind::Npc => assets.npc_actor_image.clone(),
        SpatialActorVisualKind::HostileEncounter => assets.hostile_actor_image.clone(),
        SpatialActorVisualKind::Corpse | SpatialActorVisualKind::DefeatedEncounter => {
            assets.corpse_actor_image.clone()
        }
    };
    let grid_position = Vec2::new(f32::from(position.x) + 0.5, f32::from(position.y) + 0.5);
    let projected = map_to_world_in_area_frame(
        grid_position,
        projection.map,
        projection.surface,
        projection.origin,
        projection.local_origin,
        projection.presentation_offset,
    );
    if let (Some(image), Some(layout)) = (animated_image, assets.player_animation_layout.clone()) {
        let mut sprite = Sprite::from_atlas_image(
            image,
            TextureAtlas {
                layout,
                index: if visual_kind == SpatialActorVisualKind::Corpse {
                    0
                } else {
                    PlayerAnimation::new(assets.player_animation_config).frame_index()
                },
            },
        );
        sprite.custom_size = Some(Vec2::new(
            assets.player_animation_config.frame_width() as f32,
            assets.player_animation_config.frame_height() as f32,
        ));
        if visual_kind == SpatialActorVisualKind::Corpse {
            // Keep a corpse static and subdued. The first atlas frame supplies
            // the former character's equipment silhouette; this is not a
            // substitute for a future authored downed-pose animation.
            sprite.color = Color::srgb(0.58, 0.55, 0.53);
            commands.spawn((
                SpatialWorldEntity,
                SpatialActorEntity,
                sprite,
                Transform::from_xyz(
                    projected.x,
                    projected.y + assets.player_animation_config.frame_width() as f32 * 0.5,
                    depth_for_position(grid_position) + PLAYER_DEPTH_OFFSET - 0.005,
                )
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            ));
        } else {
            let animation = PlayerAnimation::new(assets.player_animation_config);
            commands.spawn((
                SpatialWorldEntity,
                SpatialActorEntity,
                SpatialActorAnimation(animation),
                sprite,
                Transform::from_xyz(
                    projected.x,
                    projected.y + assets.player_animation_config.frame_height() as f32 * 0.5,
                    depth_for_position(grid_position) + PLAYER_DEPTH_OFFSET - 0.005,
                ),
            ));
        }
        return;
    }
    let Some(image) = image else {
        return;
    };
    let mut sprite = Sprite::from_image(image);
    sprite.custom_size = Some(visual_kind.sprite_size());
    sprite.color = visual_kind.tint();
    commands.spawn((
        SpatialWorldEntity,
        SpatialActorEntity,
        sprite,
        Transform::from_xyz(
            projected.x,
            projected.y + visual_kind.ground_contact_offset(),
            depth_for_position(grid_position) + PLAYER_DEPTH_OFFSET - 0.005,
        ),
    ));
}

const MAX_CACHED_SPATIAL_CHARACTER_ATLASES: usize = 128;

fn stable_appearance_actor_id(value: &str) -> u64 {
    value.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn spatial_character_cache_key(
    layers: &[CharacterSpatialLayer],
    config: PlayerAnimationConfig,
) -> Vec<String> {
    let mut key = vec![format!(
        "atlas:{}x{}:{}x{}",
        config.frame_width(),
        config.frame_height(),
        config.columns(),
        config.rows()
    )];
    key.extend(layers.iter().map(|layer| {
        format!(
            "{}:{}:{}:{}:{:?}",
            layer.id,
            layer.slot,
            layer.layer,
            layer.asset.as_deref().unwrap_or("placeholder"),
            layer.placeholder_color
        )
    }));
    key
}

fn composed_spatial_character_image(
    layers: &[CharacterSpatialLayer],
    config: PlayerAnimationConfig,
    images: &mut Assets<Image>,
    cache: &mut SpatialCharacterCompositionCache,
) -> Option<Handle<Image>> {
    if layers.is_empty() {
        return None;
    }
    let requested_layers = layers.len() as u64;
    cache.profile.composition_requests = cache.profile.composition_requests.saturating_add(1);
    cache.profile.requested_layers_total = cache
        .profile
        .requested_layers_total
        .saturating_add(requested_layers);
    cache.profile.requested_layers_max = cache.profile.requested_layers_max.max(requested_layers);
    let key = spatial_character_cache_key(layers, config);
    let cached_image = cache.composed.get(&key).map(|cached| cached.image.clone());
    if let Some(image) = cached_image {
        cache.profile.cache_hits = cache.profile.cache_hits.saturating_add(1);
        return Some(image);
    }

    cache.profile.cache_misses = cache.profile.cache_misses.saturating_add(1);
    let composition_started = std::time::Instant::now();
    let (width, height) = config.sheet_dimensions();
    let mut pixel_layers = Vec::with_capacity(layers.len());
    for layer in layers {
        let authored_pixels = layer.asset.as_deref().and_then(|reference| {
            let handle = if let Some(handle) = cache.source_assets.get(reference) {
                Some(handle.clone())
            } else {
                match crate::asset_loading::load_image_from_data(images, reference) {
                    Ok(handle) => {
                        cache.source_assets.insert(reference.to_string(), handle.clone());
                        Some(handle)
                    }
                    Err(error) => {
                        if cache.unavailable_assets.insert(reference.to_string()) {
                            warn!(
                                "Could not load spatial character layer {} ({}): {}; using a geometric placeholder",
                                layer.id, reference, error
                            );
                        }
                        None
                    }
                }
            }?;
            let image = images.get(&handle)?;
            let size = image.texture_descriptor.size;
            if size.width != width
                || size.height != height
                || image.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb
            {
                if cache.unavailable_assets.insert(reference.to_string()) {
                    warn!(
                        "Spatial character layer {} must be a {}x{} RGBA8 sRGB atlas; using a geometric placeholder",
                        layer.id, width, height
                    );
                }
                return None;
            }
            image
                .data
                .as_ref()
                .filter(|data| data.len() == (width * height * 4) as usize)
                .cloned()
        });
        let pixels = match authored_or_placeholder_layer_pixels(
            width,
            height,
            config.frame_width(),
            config.frame_height(),
            config.columns(),
            config.rows(),
            &layer.slot,
            layer.placeholder_color,
            authored_pixels,
        ) {
            Ok(pixels) => pixels,
            Err(_) => {
                cache.profile.failures = cache.profile.failures.saturating_add(1);
                cache.profile.record_duration(composition_started.elapsed());
                return None;
            }
        };
        pixel_layers.push(RgbaLayer {
            id: layer.id.clone(),
            slot: layer.slot.clone(),
            layer: layer.layer,
            width,
            height,
            pixels,
        });
    }
    let pixels = match compose_rgba_layers(width, height, pixel_layers) {
        Ok(pixels) => pixels,
        Err(_) => {
            cache.profile.failures = cache.profile.failures.saturating_add(1);
            cache.profile.record_duration(composition_started.elapsed());
            return None;
        }
    };
    let rgba_bytes = pixels.len();
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::nearest();
    let handle = images.add(image);
    cache.profile.compositions = cache.profile.compositions.saturating_add(1);
    cache.profile.record_duration(composition_started.elapsed());

    let (removed, was_evicted) = cache.composed.insert(
        key,
        CachedSpatialCharacterAtlas {
            image: handle.clone(),
            rgba_bytes,
        },
    );
    if let Some(removed) = removed {
        cache.cached_rgba_bytes = cache.cached_rgba_bytes.saturating_sub(removed.rgba_bytes);
    }
    if was_evicted {
        cache.profile.evictions = cache.profile.evictions.saturating_add(1);
    }
    cache.cached_rgba_bytes = cache.cached_rgba_bytes.saturating_add(rgba_bytes);
    Some(handle)
}

fn advance_spatial_actor_animations(
    time: Res<Time>,
    navigation: Res<NavigationState>,
    mut actors: Query<(&mut Sprite, &mut SpatialActorAnimation)>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration) {
        return;
    }
    let delta = time.delta_secs();
    for (mut sprite, mut animation) in &mut actors {
        if let Some(atlas) = sprite.texture_atlas.as_mut() {
            atlas.index = animation.0.advance(delta);
        }
    }
}

fn load_player_animation_config() -> PlayerAnimationConfig {
    let manifest = crate::mod_manager::resolve_asset_reference(PLAYER_ANIMATION_MANIFEST_REFERENCE)
        .map_err(|error| error.to_string())
        .and_then(|path| fs::read_to_string(path).map_err(|error| error.to_string()))
        .and_then(|json| PlayerAnimationConfig::from_json(&json));

    match manifest {
        Ok(config) => config,
        Err(error) => {
            warn!(
                "Could not load player animation manifest {PLAYER_ANIMATION_MANIFEST_REFERENCE}: {error}; using built-in animation defaults"
            );
            PlayerAnimationConfig::default()
        }
    }
}

fn spatial_player_sprite_size(
    assets: &SpatialRenderAssets,
    composed_animation_available: bool,
) -> Vec2 {
    if (assets.player_animation_image.is_some() || composed_animation_available)
        && assets.player_animation_layout.is_some()
    {
        Vec2::new(
            assets.player_animation_config.frame_width() as f32,
            assets.player_animation_config.frame_height() as f32,
        )
    } else {
        Vec2::new(PLAYER_SPRITE_WIDTH, PLAYER_SPRITE_HEIGHT)
    }
}

#[allow(clippy::too_many_arguments)]
fn spatial_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    mut gameplay: ResMut<crate::bevy_gameplay::GameplayMenuState>,
    mut runtime_state: ResMut<crate::bevy_gameplay::GameplayRuntimeState>,
    mut combat_state: ResMut<crate::bevy_combat::CombatState>,
    mut queue: ResMut<GameplayInputQueue>,
    mut state: ResMut<SpatialExplorationState>,
    mut audio_events: ResMut<crate::bevy_audio_events::AudioEventQueue>,
    joystick: Res<SpatialJoystickState>,
    mut physics_input: ResMut<physics::SpatialPhysicsInput>,
    interaction_state: Res<crate::bevy_interactions::BevyInteractionState>,
    mut activations: MessageReader<UiButtonActivation>,
    action_buttons: Query<&SpatialAction>,
) {
    if (!state.sandbox_mode && lifecycle.phase != LifecyclePhase::Complete)
        || navigation.current_screen != Some(ScreenId::SpatialExploration)
        || crate::bevy_interactions::spatial_overlay_open(&interaction_state)
    {
        state.player_animation.stop();
        return;
    }

    if state.route_transit.is_some() || state.shaft_transit.is_some() {
        let _ = activations.read().count();
        queue.0.clear();
        if state.route_transit.is_some() {
            state.player_animation.stop();
        }
        return;
    }

    if runtime_state.is_paused() {
        let _ = activations.read().count();
        state.player_animation.stop();
        return;
    }

    let activated_buttons = activations
        .read()
        .map(|activation| activation.0)
        .collect::<Vec<_>>();

    for button in activated_buttons {
        let Ok(action) = action_buttons.get(button) else {
            continue;
        };
        match *action {
            SpatialAction::Interact if !state.sandbox_mode => {
                open_interaction_wheel(&mut state, &lifecycle);
            }
            SpatialAction::Interact => {}
            SpatialAction::Investigate => {
                let encounter_id = state
                    .session
                    .as_ref()
                    .and_then(|session| state.maps.get(&session.area_id))
                    .zip(lifecycle.session.as_ref())
                    .and_then(|(map, game_session)| {
                        available_interactions(map, &game_session.state, state.position)
                            .into_iter()
                            .find_map(|interaction| {
                                match (interaction.action, interaction.target) {
                                    (
                                        InteractionActionKind::EngageEncounter,
                                        InteractionTarget::Encounter(id),
                                    ) => Some(id),
                                    _ => None,
                                }
                            })
                    });
                if encounter_id.is_some() {
                    sync_spatial_to_game(&mut state, &mut lifecycle);
                }
                let result = encounter_id.as_deref().and_then(|encounter_id| {
                    lifecycle.session.as_mut().map(|session| {
                        crate::bevy_combat::begin_spatial(
                            &mut session.state,
                            &mut combat_state,
                            encounter_id,
                        )
                    })
                });
                match result {
                    Some(Ok(())) => {
                        let seed = lifecycle
                            .session
                            .as_ref()
                            .and_then(|session| {
                                session
                                    .state
                                    .world
                                    .generation
                                    .map(|generation| generation.seed)
                            })
                            .or_else(|| {
                                lifecycle
                                    .session
                                    .as_ref()
                                    .and_then(|session| session.state.world.geography_seed)
                            })
                            .unwrap_or(1);
                        audio_events.weapon_handling(
                            WeaponHandlingKind::Draw,
                            WeaponHandlingMaterial::Metal,
                            seed ^ 0x4452_4157,
                        );
                        navigation.open_screen(ScreenId::Combat);
                        state.interaction_wheel = None;
                    }
                    Some(Err(message)) => {
                        state.message = Some(message);
                        state.dirty = true;
                    }
                    None => {
                        state.message =
                            Some("Move closer to an active encounter first.".to_string());
                        state.dirty = true;
                    }
                }
            }
            SpatialAction::Exit => exit_spatial(&mut state, &mut navigation),
            SpatialAction::SelectInteraction(index) => {
                close_interaction_wheel(&mut state, Some(index));
            }
            SpatialAction::CloseWheel => close_interaction_wheel(&mut state, None),
        }
    }

    if state.interaction_wheel.is_some() {
        state.player_animation.stop();
        if keyboard.just_pressed(KeyCode::ArrowUp) || keyboard.just_pressed(KeyCode::KeyW) {
            move_interaction_wheel_selection(&mut state, Vec2::Y);
        }
        if keyboard.just_pressed(KeyCode::ArrowDown) || keyboard.just_pressed(KeyCode::KeyS) {
            move_interaction_wheel_selection(&mut state, Vec2::NEG_Y);
        }
        if keyboard.just_pressed(KeyCode::ArrowLeft) || keyboard.just_pressed(KeyCode::KeyA) {
            move_interaction_wheel_selection(&mut state, Vec2::NEG_X);
        }
        if keyboard.just_pressed(KeyCode::ArrowRight) || keyboard.just_pressed(KeyCode::KeyD) {
            move_interaction_wheel_selection(&mut state, Vec2::X);
        }
        if keyboard.just_pressed(KeyCode::KeyE) {
            confirm_interaction_wheel(&mut state);
        }
    } else {
        let mut direction = Vec2::ZERO;
        if keyboard.pressed(KeyCode::ArrowUp) || keyboard.pressed(KeyCode::KeyW) {
            direction.y += 1.0;
        }
        if keyboard.pressed(KeyCode::ArrowDown) || keyboard.pressed(KeyCode::KeyS) {
            direction.y -= 1.0;
        }
        if keyboard.pressed(KeyCode::ArrowLeft) || keyboard.pressed(KeyCode::KeyA) {
            direction.x -= 1.0;
        }
        if keyboard.pressed(KeyCode::ArrowRight) || keyboard.pressed(KeyCode::KeyD) {
            direction.x += 1.0;
        }
        direction += joystick.direction;

        if direction.length_squared() > 0.0 {
            physics_input.direction = direction.normalize_or_zero();
            physics_input.strength = direction.length().min(1.0);
        } else {
            state.player_animation.stop();
        }

        if !state.sandbox_mode && keyboard.just_pressed(KeyCode::KeyE) {
            open_interaction_wheel(&mut state, &lifecycle);
        }
    }

    let events = std::mem::take(&mut queue.0);
    for event in events {
        match event {
            InputEvent::Confirm if state.interaction_wheel.is_some() => {
                confirm_interaction_wheel(&mut state);
            }
            InputEvent::Cancel | InputEvent::Backspace if state.interaction_wheel.is_some() => {
                close_interaction_wheel(&mut state, None);
            }
            InputEvent::Confirm if !state.sandbox_mode => {
                open_interaction_wheel(&mut state, &lifecycle);
            }
            InputEvent::Cancel | InputEvent::Backspace if !state.sandbox_mode => {
                crate::bevy_gameplay::open_pause(
                    &mut gameplay,
                    &mut runtime_state,
                    &mut navigation,
                );
                state.dirty = true;
            }
            InputEvent::Cancel | InputEvent::Backspace => exit_spatial(&mut state, &mut navigation),
            InputEvent::OpenSecondaryNavigation if !state.sandbox_mode => {
                if state.interaction_wheel.is_some() {
                    close_interaction_wheel(&mut state, None);
                } else {
                    crate::bevy_gameplay::open_pause(
                        &mut gameplay,
                        &mut runtime_state,
                        &mut navigation,
                    );
                    state.dirty = true;
                }
            }
            InputEvent::OpenDeveloperConsole if !state.sandbox_mode => {
                open_spatial_developer_console(&mut state, &mut navigation);
            }
            _ => {}
        }
    }

    if !state.sandbox_mode {
        sync_spatial_to_game(&mut state, &mut lifecycle);
    }
}

fn local_surface_offset_mm(coordinate: f32) -> Option<i64> {
    if !coordinate.is_finite() {
        return None;
    }

    let millimetres = (f64::from(coordinate) * LOCAL_SURFACE_TILE_SIZE_MM as f64).round();
    if !millimetres.is_finite() || millimetres < i64::MIN as f64 || millimetres > i64::MAX as f64 {
        return None;
    }

    Some(millimetres as i64)
}

fn global_surface_horizontal_position_at_local_position(
    surface: &LocalSurfaceMap,
    position: Vec2,
) -> Option<(i64, i64)> {
    let offset_x_mm = local_surface_offset_mm(position.x)?;
    let offset_z_mm = local_surface_offset_mm(position.y)?;
    surface.unbounded_global_horizontal_position_at_map_offset_mm(offset_x_mm, offset_z_mm)
}

fn global_surface_sample_at_local_position(
    surface: &LocalSurfaceMap,
    sampler: &mut GlobalSurfaceSampler,
    position: Vec2,
) -> Option<LocalSurfaceSample> {
    let (x_mm, z_mm) = global_surface_horizontal_position_at_local_position(surface, position)?;
    sampler.sample_at_global_position(x_mm, z_mm)
}

fn global_surface_position_at_local_position_unbounded(
    surface: &LocalSurfaceMap,
    sampler: &mut GlobalSurfaceSampler,
    position: Vec2,
) -> Option<GlobalSpatialPosition> {
    let (x_mm, z_mm) = global_surface_horizontal_position_at_local_position(surface, position)?;
    let sample = sampler.sample_at_global_position(x_mm, z_mm)?;

    Some(GlobalSpatialPosition::from_millimetres(
        x_mm,
        sample.height_above_sea_level_mm()?,
        z_mm,
    ))
}

fn global_surface_position_at_local_position(
    surface: &LocalSurfaceMap,
    position: Vec2,
) -> Option<GlobalSpatialPosition> {
    surface.global_position_at_map_offset_mm(
        local_surface_offset_mm(position.x)?,
        local_surface_offset_mm(position.y)?,
    )
}

fn surface_chunk_streaming_config(camera_view: Option<(Vec2, f32)>) -> SurfaceChunkStreamingConfig {
    let active_radius = camera_view
        .filter(|(viewport, scale)| {
            viewport.x.is_finite()
                && viewport.y.is_finite()
                && viewport.x > 0.0
                && viewport.y > 0.0
                && scale.is_finite()
                && *scale > 0.0
        })
        .map(|(viewport, scale)| {
            let required_projected_span = (viewport.x * scale / TILE_HALF_WIDTH)
                .max(viewport.y * scale / TILE_HALF_HEIGHT)
                * 1.05
                + 8.0; // Reserve one projected chunk-width for player/chunk-origin misalignment.
            let tile_units_per_chunk = (SPATIAL_CHUNK_EDGE_MM / LOCAL_SURFACE_TILE_SIZE_MM) as f32;
            let required_chunk_diameter = required_projected_span / (tile_units_per_chunk * 2.0);
            (((required_chunk_diameter - 1.0) / 2.0)
                .ceil()
                .max(SURFACE_CHUNK_ACTIVE_RADIUS as f32)
                .min(SurfaceChunkStreamingConfig::MAX_RADIUS as f32)) as u8
        })
        .unwrap_or(SURFACE_CHUNK_ACTIVE_RADIUS);
    let prefetch_radius = (if active_radius == SURFACE_CHUNK_ACTIVE_RADIUS {
        SURFACE_CHUNK_PREFETCH_RADIUS
    } else {
        active_radius.saturating_add(1)
    })
    .min(SurfaceChunkStreamingConfig::MAX_RADIUS);
    let resident_edge = usize::from(prefetch_radius) * 2 + 1;
    let max_resident_chunks = if active_radius == SURFACE_CHUNK_ACTIVE_RADIUS
        && prefetch_radius == SURFACE_CHUNK_PREFETCH_RADIUS
    {
        SURFACE_CHUNK_MAX_RESIDENT
    } else {
        resident_edge.saturating_mul(resident_edge)
    };
    SurfaceChunkStreamingConfig {
        active_radius,
        prefetch_radius,
        max_resident_chunks,
    }
}

fn refresh_surface_chunk_residency(
    state: &mut SpatialExplorationState,
    game: Option<&GameState>,
    camera_view: Option<(Vec2, f32)>,
    modifications: &[SurfaceVertexModification],
    modification_revision: u64,
) -> bool {
    let Some(surface) = state.surface.as_ref() else {
        let changed = state.surface_chunk_residency.resident_count() > 0;
        state.surface_chunk_residency.clear();
        return changed;
    };
    let authoritative_global = if state.benchmark_mode {
        None
    } else {
        state.physics_global_position
    };
    let Some(global_position) = authoritative_global.or_else(|| {
        state.surface_sampler.as_mut().and_then(|sampler| {
            global_surface_position_at_local_position_unbounded(surface, sampler, state.position)
        })
    }) else {
        let changed = state.surface_chunk_residency.resident_count() > 0;
        state.surface_chunk_residency.clear();
        return changed;
    };
    if let Some(game) = game.filter(|_| !state.benchmark_mode && !state.sandbox_mode) {
        let active_location_id = state
            .session
            .as_ref()
            .map(|session| session.area_id.as_str());
        refresh_spatial_area_residency(
            SpatialAreaResidencyState {
                maps: &mut state.maps,
                area_surfaces: &mut state.area_surfaces,
                area_streaming_plan: &mut state.area_streaming_plan,
                area_streaming_center: &mut state.area_streaming_center,
                dirty: &mut state.dirty,
            },
            active_location_id,
            game,
            global_position,
        );
    }
    let chunk = SurfaceChunkCoordinate::from_global_position(global_position);
    let Some((chunk_x_mm, chunk_z_mm)) = chunk.origin_xz_mm() else {
        return false;
    };
    let Some(origin_x_mm) = chunk_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2) else {
        return false;
    };
    let Some(origin_z_mm) = chunk_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2) else {
        return false;
    };
    let next_origin = SpatialOrigin::new(GlobalSpatialPosition::from_millimetres(
        origin_x_mm,
        0,
        origin_z_mm,
    ));
    if state.presentation_origin != Some(next_origin) {
        let previous_screen = state
            .presentation_origin
            .and_then(|old_origin| project_global_surface_position(global_position, old_origin))
            .map(|position| position + state.connector_presentation_offset);
        if let Some(next_screen) = project_global_surface_position(global_position, next_origin) {
            state.connector_presentation_offset =
                previous_screen.map_or(Vec2::ZERO, |previous| previous - next_screen);
        }
        state.presentation_origin = Some(next_origin);
        state.dirty = true;
    }
    let config = surface_chunk_streaming_config(camera_view);
    let Ok(plan) = SurfaceChunkStreamingPlan::around(global_position, config) else {
        warn!("Could not construct bounded outdoor surface chunk plan");
        let changed = state.surface_chunk_residency.resident_count() > 0;
        state.surface_chunk_residency.clear();
        return changed;
    };
    let delta = if let Some(sampler) = state.surface_sampler.as_mut() {
        state.surface_chunk_residency.reconcile_global(
            sampler,
            &plan,
            modifications,
            modification_revision,
        )
    } else {
        state.surface_chunk_residency.reconcile(
            surface,
            &plan,
            modifications,
            modification_revision,
        )
    };
    if delta.plan_changed || delta.modifications_changed {
        info!(
            "Outdoor chunk residency: origin=({}, {}) active={} prefetch={} resident={} geometry={} missing_source_coverage={} omitted_prefetch={} geometry_bytes={} loaded={} evicted={} promoted={} demoted={} rebuilt_after_world_modification={}",
            plan.origin.x, plan.origin.z,
            state.surface_chunk_residency.active_count(),
            state.surface_chunk_residency.prefetch_count(),
            state.surface_chunk_residency.resident_count(),
            state.surface_chunk_residency.geometry_count(),
            state.surface_chunk_residency.missing_geometry_count(),
            state.surface_chunk_residency.omitted_prefetch_chunks(),
            state.surface_chunk_residency.estimated_geometry_bytes(),
            delta.loaded, delta.evicted, delta.promoted, delta.demoted, delta.geometry_rebuilt,
        );
    }
    delta.plan_changed || delta.active_geometry_rebuilt > 0
}

/// Reconcile the bounded authored-area working set around the authoritative global
/// player position. Only maps already persisted in the world are eligible; this
/// path never generates or mutates neighbouring location content.
fn spatial_location_entity_id(location_key: &str) -> Option<EntityId> {
    location_key.strip_prefix("location.")?.parse().ok()
}

struct SpatialAreaResidencyState<'a> {
    maps: &'a mut HashMap<String, LocalMap>,
    area_surfaces: &'a mut HashMap<String, LocalSurfaceMap>,
    area_streaming_plan: &'a mut Option<SpatialAreaStreamingPlan>,
    area_streaming_center: &'a mut Option<SpatialChunkCoordinate>,
    dirty: &'a mut bool,
}

fn refresh_spatial_area_residency(
    residency: SpatialAreaResidencyState<'_>,
    active_area_id: Option<&str>,
    game: &GameState,
    player: GlobalSpatialPosition,
) {
    // Include vertical chunk coordinates so movement between physical floors
    // refreshes the plan even when X/Z remain unchanged.
    let center = SpatialChunkCoordinate::from_world_position(player);
    if *residency.area_streaming_center == Some(center) {
        return;
    }
    *residency.area_streaming_center = Some(center);

    let (world_seed, ruleset_version) = world_surface_context(game);
    let geography_by_location = game
        .world
        .location_geography
        .iter()
        .map(|record| (record.location_id, record.anchor))
        .collect::<HashMap<_, _>>();
    let mut descriptors = Vec::new();

    for area in &game.world.spatial_areas {
        if area_requires_surface_projection(area) {
            let location_id = area
                .owner_location_id
                .or_else(|| spatial_location_entity_id(&area.geometry.location_id));
            // Generic outdoor terrain needs its persisted macro anchor to
            // reconstruct the same deterministic surface projection.
            if !location_id.is_some_and(|id| geography_by_location.contains_key(&id)) {
                continue;
            }
        }
        if let Some(descriptor) = SpatialAreaDescriptor::from_spatial_area(area) {
            descriptors.push(descriptor);
        }
    }

    let materialized_ids = game
        .world
        .spatial_areas
        .iter()
        .map(|area| area.id.as_str())
        .collect::<HashSet<_>>();
    for blueprint in &game.world.spatial_area_blueprints {
        if materialized_ids.contains(blueprint.id.as_str()) {
            continue;
        }
        if blueprint_requires_surface_projection(blueprint) {
            let Some(anchor) = geography_by_location
                .get(&blueprint.owner_location_id)
                .copied()
            else {
                continue;
            };
            let Some(surface_anchor) = anchor.surface_reference_position() else {
                continue;
            };
            let Some(center_x_mm) = surface_anchor
                .x_mm
                .checked_add(blueprint.horizontal_offset_x_mm)
            else {
                continue;
            };
            let Some(center_z_mm) = surface_anchor
                .z_mm
                .checked_add(blueprint.horizontal_offset_z_mm)
            else {
                continue;
            };
            let Some(width_mm) = i64::from(blueprint.width).checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)
            else {
                continue;
            };
            let Some(depth_mm) =
                i64::from(blueprint.height).checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)
            else {
                continue;
            };
            let center = GlobalSpatialPosition {
                x_mm: center_x_mm,
                y_mm: surface_anchor.y_mm,
                z_mm: center_z_mm,
            };
            if let Some(descriptor) = SpatialAreaDescriptor::around_anchor(
                blueprint.id.clone(),
                center,
                width_mm,
                depth_mm,
            ) {
                descriptors.push(descriptor);
            }
            continue;
        }

        let entry = blueprint.entry_position.unwrap_or(GridPosition {
            x: 1,
            y: blueprint.height / 2,
        });
        let Some(origin) = location_entry_spatial_origin(
            game,
            blueprint.owner_location_id,
            &blueprint.id,
            blueprint.width,
            blueprint.height,
            entry,
        ) else {
            continue;
        };
        if let Some(descriptor) =
            SpatialAreaDescriptor::from_blueprint(blueprint, origin.global_position)
        {
            descriptors.push(descriptor);
        }
    }

    descriptors.sort_by(|left, right| left.id.cmp(&right.id));
    descriptors.dedup_by(|left, right| left.id == right.id);
    let config = SpatialAreaStreamingConfig {
        active_radius_mm: SPATIAL_AREA_ACTIVE_RADIUS_MM,
        prefetch_radius_mm: SPATIAL_AREA_PREFETCH_RADIUS_MM,
        max_resident_areas: SPATIAL_AREA_MAX_RESIDENT,
    };
    let Some(mut plan) = SpatialAreaStreamingPlan::around(player, &descriptors, config) else {
        return;
    };
    if plan.requests.len() >= SPATIAL_AREA_MAX_RESIDENT
        && active_area_id.is_some_and(|active_id| {
            !plan
                .resident_ids()
                .any(|resident_id| resident_id == active_id)
        })
    {
        let pinned_config = SpatialAreaStreamingConfig {
            max_resident_areas: SPATIAL_AREA_MAX_RESIDENT.saturating_sub(1),
            ..config
        };
        if let Some(pinned_plan) =
            SpatialAreaStreamingPlan::around(player, &descriptors, pinned_config)
        {
            plan = pinned_plan;
        }
    }

    let plan_is_resident = plan.requests.iter().all(|request| {
        let surface_required = if let Some(area) = game.world.spatial_area_by_id(&request.id) {
            area_requires_surface_projection(area)
        } else if let Some(blueprint) = game.world.spatial_area_blueprint_by_id(&request.id) {
            blueprint_requires_surface_projection(blueprint)
        } else {
            return false;
        };
        residency.maps.contains_key(&request.id)
            && (request.tier == SpatialAreaLoadTier::Prefetch
                || !surface_required
                || residency.area_surfaces.contains_key(&request.id))
    });
    if residency.area_streaming_plan.as_ref() == Some(&plan) && plan_is_resident {
        return;
    }

    let mut resident_ids = plan
        .resident_ids()
        .map(str::to_owned)
        .collect::<HashSet<_>>();
    if let Some(active_id) = active_area_id {
        resident_ids.insert(active_id.to_owned());
    }
    let mut active_ids = plan.active_ids().map(str::to_owned).collect::<HashSet<_>>();
    if let Some(active_id) = active_area_id {
        active_ids.insert(active_id.to_owned());
    }
    residency.maps.retain(|id, _| resident_ids.contains(id));
    residency
        .area_surfaces
        .retain(|id, _| active_ids.contains(id));

    for request in &plan.requests {
        let id = request.id.as_str();
        if let Some(area) = game.world.spatial_area_by_id(id) {
            let surface_required = area_requires_surface_projection(area);
            if residency.maps.contains_key(id)
                && (request.tier == SpatialAreaLoadTier::Prefetch
                    || !surface_required
                    || residency.area_surfaces.contains_key(id))
            {
                continue;
            }

            let map = area.geometry.clone();
            residency
                .maps
                .entry(id.to_owned())
                .or_insert_with(|| map.clone());

            if request.tier == SpatialAreaLoadTier::Active && surface_required {
                let Some(location_id) = area
                    .owner_location_id
                    .or_else(|| spatial_location_entity_id(&area.geometry.location_id))
                else {
                    continue;
                };
                let Some(anchor) = geography_by_location.get(&location_id).copied() else {
                    continue;
                };
                let Some(surface) = LocalSurfaceMap::sample_location_with_offset(
                    world_seed,
                    ruleset_version,
                    anchor,
                    map.width,
                    map.height,
                    area.transform.horizontal_offset_x_mm,
                    area.transform.horizontal_offset_z_mm,
                ) else {
                    continue;
                };
                residency.area_surfaces.insert(id.to_owned(), surface);
            }
            continue;
        }

        let Some(blueprint) = game.world.spatial_area_blueprint_by_id(id) else {
            continue;
        };
        let surface_required = blueprint_requires_surface_projection(blueprint);
        if residency.maps.contains_key(id)
            && (request.tier == SpatialAreaLoadTier::Prefetch
                || !surface_required
                || residency.area_surfaces.contains_key(id))
        {
            continue;
        }
        let Some((map, surface)) = generate_prefetched_blueprint_map(game, blueprint) else {
            continue;
        };
        residency.maps.insert(id.to_owned(), map);
        if request.tier == SpatialAreaLoadTier::Active && surface_required {
            let Some(surface) = surface else {
                continue;
            };
            residency.area_surfaces.insert(id.to_owned(), surface);
        }
    }
    *residency.area_streaming_plan = Some(plan);
    *residency.dirty = true;
}

fn area_requires_surface_projection(area: &crate::spatial::SpatialArea) -> bool {
    area.environment == SpatialEnvironment::Surface && area.transform.tile_size_mm == 4_000
}

fn blueprint_requires_surface_projection(blueprint: &SpatialAreaBlueprint) -> bool {
    blueprint.environment == SpatialEnvironment::Surface && blueprint.tile_size_mm == 4_000
}
fn local_position_is_inside_map(position: Vec2, map: &LocalMap) -> bool {
    position.is_finite()
        && position.x >= 0.0
        && position.y >= 0.0
        && position.x < f32::from(map.width)
        && position.y < f32::from(map.height)
}

/// Return whether an authored same-location connection joins two coincident
/// physical threshold positions. Unaligned connections retain their explicit
/// interaction path instead of silently teleporting during ordinary movement.
fn connector_spatial_origin(global: GlobalSpatialPosition) -> Option<SpatialOrigin> {
    let chunk = SurfaceChunkCoordinate::from_global_position(global);
    let (chunk_x_mm, chunk_z_mm) = chunk.origin_xz_mm()?;
    let origin_x_mm = chunk_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?;
    let origin_z_mm = chunk_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?;
    let origin_y_mm = global
        .y_mm
        .div_euclid(SPATIAL_CHUNK_EDGE_MM)
        .checked_mul(SPATIAL_CHUNK_EDGE_MM)?
        .checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?;
    Some(SpatialOrigin::new(GlobalSpatialPosition::from_millimetres(
        origin_x_mm,
        origin_y_mm,
        origin_z_mm,
    )))
}

fn rebase_spatial_presentation(state: &mut SpatialExplorationState) -> bool {
    let Some(global) = state.physics_global_position else {
        return false;
    };
    let Some(next_origin) = connector_spatial_origin(global) else {
        return false;
    };
    if state.presentation_origin == Some(next_origin) {
        return false;
    }
    let previous_screen = state
        .presentation_origin
        .and_then(|origin| project_global_surface_position(global, origin))
        .map(|position| position + state.connector_presentation_offset);
    let Some(next_screen) = project_global_surface_position(global, next_origin) else {
        return false;
    };
    state.connector_presentation_offset =
        previous_screen.map_or(Vec2::ZERO, |previous| previous - next_screen);
    state.presentation_origin = Some(next_origin);
    state.dirty = true;
    true
}

fn connector_distance_mm(a: GlobalSpatialPosition, b: GlobalSpatialPosition) -> f64 {
    let delta = |left: i64, right: i64| (i128::from(right) - i128::from(left)) as f64;
    let x = delta(a.x_mm, b.x_mm);
    let y = delta(a.y_mm, b.y_mm);
    let z = delta(a.z_mm, b.z_mm);
    (x * x + y * y + z * z).sqrt()
}

fn connector_segment_is_walkable(a: GlobalSpatialPosition, b: GlobalSpatialPosition) -> bool {
    let delta = |left: i64, right: i64| (i128::from(right) - i128::from(left)) as f64;
    let horizontal = delta(a.x_mm, b.x_mm).hypot(delta(a.z_mm, b.z_mm));
    let rise = delta(a.y_mm, b.y_mm).abs();
    if horizontal < 1.0 {
        rise <= 100.0
    } else {
        rise / horizontal <= crate::spatial_connectors::MAX_CORRIDOR_SLOPE_RISE_TO_RUN
    }
}

fn ensure_spatial_area_runtime_map(
    state: &mut SpatialExplorationState,
    game: &GameState,
    area_id: &str,
) -> bool {
    if !state.maps.contains_key(area_id) {
        if let Some(area) = game.world.spatial_area_by_id(area_id) {
            let map = area.geometry.clone();
            let surface = if area_requires_surface_projection(area) {
                area.owner_location_id.and_then(|owner| {
                    location_surface(
                        game,
                        owner,
                        area_id,
                        LocalMapConfig {
                            width: map.width,
                            height: map.height,
                        },
                    )
                })
            } else {
                None
            };
            if area_requires_surface_projection(area) && surface.is_none() {
                return false;
            }
            state.maps.insert(area_id.to_owned(), map);
            if let Some(surface) = surface {
                state.area_surfaces.insert(area_id.to_owned(), surface);
            }
        } else if let Some(blueprint) = game.world.spatial_area_blueprint_by_id(area_id) {
            let Some((map, surface)) = generate_prefetched_blueprint_map(game, blueprint) else {
                return false;
            };
            state.maps.insert(area_id.to_owned(), map);
            if let Some(surface) = surface {
                state.area_surfaces.insert(area_id.to_owned(), surface);
            }
        } else {
            return false;
        }
    }

    let requires_surface = game
        .world
        .spatial_area_by_id(area_id)
        .is_some_and(area_requires_surface_projection)
        || game
            .world
            .spatial_area_blueprint_by_id(area_id)
            .is_some_and(blueprint_requires_surface_projection);
    if requires_surface && !state.area_surfaces.contains_key(area_id) {
        let Some(map) = state.maps.get(area_id) else {
            return false;
        };
        let Some(owner) = game
            .world
            .spatial_area_by_id(area_id)
            .and_then(|area| area.owner_location_id)
            .or_else(|| {
                game.world
                    .spatial_area_blueprint_by_id(area_id)
                    .map(|blueprint| blueprint.owner_location_id)
            })
        else {
            return false;
        };
        let Some(surface) = location_surface(
            game,
            owner,
            area_id,
            LocalMapConfig {
                width: map.width,
                height: map.height,
            },
        ) else {
            return false;
        };
        state.area_surfaces.insert(area_id.to_owned(), surface);
    }
    true
}

fn begin_spatial_connector_traversal(
    state: &mut SpatialExplorationState,
    game: &GameState,
    connection: crate::spatial::SpatialAreaConnection,
    reverse: bool,
    current_global: GlobalSpatialPosition,
    resuming: bool,
) -> Result<(), &'static str> {
    let active_area_id = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone())
        .ok_or("The active spatial area is unavailable.")?;
    let (source_area_id, source_position, destination_area_id, destination_position) = if reverse {
        (
            connection.destination_area_id.clone(),
            connection.destination_position,
            connection.source_area_id.clone(),
            connection.source_position,
        )
    } else {
        (
            connection.source_area_id.clone(),
            connection.source_position,
            connection.destination_area_id.clone(),
            connection.destination_position,
        )
    };
    if active_area_id != source_area_id {
        return Err("That passage does not begin in the active area.");
    }
    if !game
        .world
        .spatial_area_id_is_owned_by(&destination_area_id, connection.owner_location_id)
    {
        return Err("That passage leads to an unavailable area.");
    }
    if !ensure_spatial_area_runtime_map(state, game, &destination_area_id) {
        return Err("The connected area's geometry could not be prepared.");
    }
    let source_map = state
        .maps
        .get(&source_area_id)
        .cloned()
        .ok_or("The source area's geometry is unavailable.")?;
    let destination_map = state
        .maps
        .get(&destination_area_id)
        .cloned()
        .ok_or("The destination area's geometry is unavailable.")?;
    let source_global = global_position_at_area_tile(
        game,
        connection.owner_location_id,
        &source_area_id,
        &source_map,
        source_position,
    )
    .ok_or("The source threshold has no calibrated global position.")?;
    let destination_global = global_position_at_area_tile(
        game,
        connection.owner_location_id,
        &destination_area_id,
        &destination_map,
        destination_position,
    )
    .ok_or("The destination threshold has no calibrated global position.")?;

    let mut path = crate::spatial_connectors::resolve_path(
        &connection,
        source_global,
        destination_global,
        reverse,
    )
    .ok_or("This passage is too steep or malformed for ordinary walking.")?;
    if !resuming {
        let route_target = if current_global == source_global {
            path.get(1).copied().unwrap_or(destination_global)
        } else {
            source_global
        };
        let dx = (i128::from(route_target.x_mm) - i128::from(current_global.x_mm)) as f64;
        let dz = (i128::from(route_target.z_mm) - i128::from(current_global.z_mm)) as f64;
        let horizontal = dx.hypot(dz);
        if horizontal > 1.0 {
            let extension = i64::from(
                game.world
                    .spatial_area_by_id(&source_area_id)
                    .map(|area| area.transform.tile_size_mm)
                    .or_else(|| {
                        game.world
                            .spatial_area_blueprint_by_id(&source_area_id)
                            .map(|blueprint| blueprint.tile_size_mm)
                    })
                    .unwrap_or(1_000)
                    .max(1),
            )
            .saturating_mul(2);
            let start = GlobalSpatialPosition::from_millimetres(
                current_global
                    .x_mm
                    .checked_sub((dx / horizontal * extension as f64).round() as i64)
                    .ok_or("The connector start is outside the supported world range.")?,
                current_global.y_mm,
                current_global
                    .z_mm
                    .checked_sub((dz / horizontal * extension as f64).round() as i64)
                    .ok_or("The connector start is outside the supported world range.")?,
            );
            if !connector_segment_is_walkable(start, current_global)
                || !connector_segment_is_walkable(current_global, source_global)
            {
                return Err("The passage needs a gentler approach at its source threshold.");
            }
            path.insert(0, current_global);
            path.insert(0, start);
            path.dedup();
        }
    }
    if path
        .windows(2)
        .any(|pair| !connector_segment_is_walkable(pair[0], pair[1]))
    {
        return Err("This passage needs intermediate waypoints to provide a walkable slope.");
    }
    let projection = crate::spatial_connectors::project_onto_path(current_global, &path)
        .ok_or("The passage has no usable route geometry.")?;
    if projection.distance_mm > 2_500.0 {
        return Err("Move closer to the passage before entering it.");
    }
    let origin = connector_spatial_origin(current_global)
        .ok_or("The connector's spatial origin could not be calculated.")?;
    let connector_screen = project_global_surface_position(current_global, origin)
        .ok_or("The connector's presentation position could not be calculated.")?;
    let source_offset = state.connector_presentation_offset;
    let source_screen = if resuming {
        connector_screen
    } else {
        state
            .presentation_origin
            .and_then(|old_origin| project_global_surface_position(current_global, old_origin))
            .map(|position| position + source_offset)
            .unwrap_or_else(|| map_to_world(state.position, Some(&source_map)))
    };

    state.connector_traversal = Some(SpatialConnectorTraversal {
        connection_id: connection.id,
        source_area_id,
        destination_area_id,
        source_position,
        destination_position,
        reverse,
        path,
        source_presentation_origin: state.presentation_origin,
        source_presentation_offset: source_offset,
    });
    state.connector_presentation_offset = source_screen - connector_screen;
    state.presentation_origin = Some(origin);
    state.physics_global_position = Some(current_global);
    state.position_valid_for_area = false;
    state.interaction_wheel = None;
    state.message = Some("You enter the connecting passage.".to_string());
    state.dirty = true;
    Ok(())
}

fn resume_spatial_connector_traversal(state: &mut SpatialExplorationState, game: &GameState) {
    let Some(saved) = game.character.spatial_connector_travel.as_ref() else {
        return;
    };
    let Some(area_id) = state
        .session
        .as_ref()
        .map(|session| session.area_id.as_str())
    else {
        return;
    };
    let Some(current_global) = game.character.global_spatial_position else {
        return;
    };
    let connection = game
        .world
        .spatial_area_connections_from(area_id)
        .find(|(connection, reverse)| {
            connection.id == saved.connection_id && *reverse == saved.reverse
        })
        .map(|(connection, reverse)| (connection.clone(), reverse));
    let Some((connection, reverse)) = connection else {
        return;
    };
    if let Err(message) =
        begin_spatial_connector_traversal(state, game, connection, reverse, current_global, true)
    {
        state.message = Some(message.to_string());
    }
}

pub(super) fn commit_spatial_connector_position(
    state: &mut SpatialExplorationState,
    lifecycle: &mut LifecycleState,
    global: GlobalSpatialPosition,
    input_direction: Vec2,
    input_strength: f32,
) {
    let Some(traversal) = state.connector_traversal.clone() else {
        return;
    };
    state.physics_global_position = Some(global);
    state.position_valid_for_area = false;
    state.player_animation.set_motion(
        input_direction.x,
        input_direction.y,
        input_strength > 0.05,
        input_strength,
    );

    let Some(projection) = crate::spatial_connectors::project_onto_path(global, &traversal.path)
    else {
        return;
    };
    let Some(start) = traversal.path.first().copied() else {
        return;
    };
    let Some(destination) = traversal.path.last().copied() else {
        return;
    };
    let moving_world = screen_direction_to_world(input_direction);
    let route_tangent = Vec2::new(projection.tangent_x as f32, projection.tangent_z as f32);
    let moving_back = input_strength > 0.05
        && moving_world.length_squared() > 0.0001
        && moving_world.normalize().dot(route_tangent) < -0.5;
    if moving_back
        && input_strength > 0.05
        && projection.progress_mm <= 450.0
        && connector_distance_mm(global, start) <= 450.0
    {
        let Some(source_area_id) = state
            .session
            .as_ref()
            .map(|session| session.area_id.clone())
        else {
            return;
        };
        let Some(source_map) = state.maps.get(&source_area_id).cloned() else {
            return;
        };
        let source_position = if let (Some(surface), Some(sampler)) =
            (state.surface.as_ref(), state.surface_sampler.as_mut())
        {
            local_exploration_position_at_global_surface_position(
                &source_map,
                surface,
                sampler,
                global,
            )
        } else if let Some(origin) = state.local_spatial_origin {
            let tile_size = f64::from(origin.tile_size_mm.max(1));
            Some(Vec2::new(
                origin.local_position.x
                    + ((i128::from(global.x_mm) - i128::from(origin.global_position.x_mm)) as f64
                        / tile_size) as f32,
                origin.local_position.y
                    + ((i128::from(global.z_mm) - i128::from(origin.global_position.z_mm)) as f64
                        / tile_size) as f32,
            ))
        } else {
            None
        };
        let Some(source_position) = source_position.filter(|position| {
            local_position_is_inside_map(*position, &source_map)
                && is_position_walkable(&source_map, *position)
        }) else {
            return;
        };
        state.position = source_position;
        if let Some(session) = state.session.as_mut() {
            session.position = GridPosition {
                x: source_position.x.floor() as u16,
                y: source_position.y.floor() as u16,
            };
        }
        if state.surface.is_none() {
            let tile_size_mm = state
                .local_spatial_origin
                .map(|origin| origin.tile_size_mm)
                .unwrap_or(1_000);
            state.local_spatial_origin = Some(LocalSpatialAreaOrigin {
                global_position: global,
                local_position: source_position,
                tile_size_mm,
            });
        }
        state.physics_global_position = Some(global);
        state.connector_traversal = None;
        state.connector_presentation_offset = traversal.source_presentation_offset;
        state.presentation_origin = traversal.source_presentation_origin;
        state.position_valid_for_area = true;
        state.message = Some("You step back into the previous area.".to_string());
        state.dirty = true;
        sync_spatial_to_game(state, lifecycle);
        return;
    }

    if connector_distance_mm(global, destination) <= 400.0 {
        complete_spatial_connector_traversal(state, lifecycle, traversal, global);
        return;
    }
    sync_spatial_to_game(state, lifecycle);
}

fn complete_spatial_connector_traversal(
    state: &mut SpatialExplorationState,
    lifecycle: &mut LifecycleState,
    traversal: SpatialConnectorTraversal,
    mut global: GlobalSpatialPosition,
) {
    let Some(game) = lifecycle
        .session
        .as_ref()
        .map(|session| session.state.clone())
    else {
        return;
    };
    if !ensure_spatial_area_runtime_map(state, &game, &traversal.destination_area_id) {
        return;
    }
    let Some(map) = state.maps.get(&traversal.destination_area_id).cloned() else {
        return;
    };
    let Some(destination_origin) = location_entry_spatial_origin(
        &game,
        game.character.location_id,
        &traversal.destination_area_id,
        map.width,
        map.height,
        traversal.destination_position,
    ) else {
        return;
    };
    let Some(destination_global) = global_position_at_area_tile(
        &game,
        game.character.location_id,
        &traversal.destination_area_id,
        &map,
        traversal.destination_position,
    ) else {
        return;
    };
    if global.y_mm.abs_diff(destination_global.y_mm) > 400 {
        return;
    }
    global.y_mm = destination_global.y_mm;
    let tile_size_mm = f64::from(destination_origin.tile_size_mm.max(1));
    let local_x = destination_origin.local_position.x
        + ((i128::from(global.x_mm) - i128::from(destination_origin.global_position.x_mm)) as f64
            / tile_size_mm) as f32;
    let local_y = destination_origin.local_position.y
        + ((i128::from(global.z_mm) - i128::from(destination_origin.global_position.z_mm)) as f64
            / tile_size_mm) as f32;
    let position = Vec2::new(local_x, local_y);
    if !position.is_finite()
        || !local_position_is_inside_map(position, &map)
        || !map.is_walkable(GridPosition {
            x: position.x.floor() as u16,
            y: position.y.floor() as u16,
        })
        || !is_position_walkable(&map, position)
    {
        return;
    }

    if let Some(source_map) = state.maps.get_mut(&traversal.source_area_id) {
        crate::game::encounters::record_player_area_transition(
            source_map,
            &traversal.source_area_id,
            &traversal.destination_area_id,
            traversal.source_position,
            traversal.destination_position,
        );
    }
    let surface = state
        .area_surfaces
        .get(&traversal.destination_area_id)
        .cloned();
    let destination_transform = game
        .world
        .spatial_area_by_id(&traversal.destination_area_id)
        .filter(|area| area.environment != SpatialEnvironment::Uncalibrated)
        .map(|area| area.transform.clone())
        .or_else(|| {
            let blueprint = game
                .world
                .spatial_area_blueprint_by_id(&traversal.destination_area_id);
            let reference_global_position = GlobalSpatialPosition {
                x_mm: destination_origin
                    .global_position
                    .x_mm
                    .checked_sub(blueprint.map_or(0, |value| value.horizontal_offset_x_mm))?,
                y_mm: destination_origin
                    .global_position
                    .y_mm
                    .checked_sub(blueprint.map_or(0, |value| value.floor_level_offset_mm))?,
                z_mm: destination_origin
                    .global_position
                    .z_mm
                    .checked_sub(blueprint.map_or(0, |value| value.horizontal_offset_z_mm))?,
            };
            Some(SpatialAreaTransform {
                version: crate::spatial::SPATIAL_AREA_TRANSFORM_VERSION,
                reference_tile: Some(traversal.destination_position),
                reference_global_position: Some(reference_global_position),
                tile_size_mm: destination_origin.tile_size_mm,
                horizontal_offset_x_mm: blueprint.map_or(0, |value| value.horizontal_offset_x_mm),
                horizontal_offset_z_mm: blueprint.map_or(0, |value| value.horizontal_offset_z_mm),
                floor_level_offset_mm: blueprint.map_or(0, |value| value.floor_level_offset_mm),
            })
        });
    let mut destination_map = map;
    sync_map_interactable_placements(
        &mut destination_map,
        &game,
        game.character.location_id,
        &traversal.destination_area_id,
        surface.as_ref(),
        destination_transform.as_ref(),
    );
    state
        .maps
        .insert(traversal.destination_area_id.clone(), destination_map);

    state.surface = surface;
    state.surface_sampler = state.surface.as_ref().map(|_| world_surface_sampler(&game));
    state.biome = if state.surface.is_some() {
        location_biome(&game, game.character.location_id)
    } else {
        None
    };
    let underground = game
        .world
        .spatial_area_by_id(&traversal.destination_area_id)
        .map(|area| area.environment == SpatialEnvironment::Underground)
        .or_else(|| {
            game.world
                .spatial_area_blueprint_by_id(&traversal.destination_area_id)
                .map(|area| area.environment == SpatialEnvironment::Underground)
        })
        .unwrap_or(false);
    state.geology = if underground {
        None
    } else {
        location_geology(&game, game.character.location_id)
    };
    state.position = position;
    state.position_valid_for_area = true;
    state.local_spatial_origin = if state.surface.is_none() {
        Some(LocalSpatialAreaOrigin {
            global_position: global,
            local_position: position,
            tile_size_mm: destination_origin.tile_size_mm,
        })
    } else {
        None
    };
    state.physics_global_position = Some(global);
    state.connector_traversal = None;
    state.presentation_origin = connector_spatial_origin(global);
    state.area_streaming_plan = None;
    state.area_streaming_center = None;
    state.surface_chunk_residency.clear();
    state.session = Some(ExplorationSession {
        location_id: format!("location.{}", game.character.location_id),
        area_id: traversal.destination_area_id,
        position: GridPosition {
            x: position.x.floor() as u16,
            y: position.y.floor() as u16,
        },
    });
    map_mark_discovered(state, position);
    state.message = Some("You emerge into the connected area.".to_string());
    if let Some(location) = game.world.location_by_id(game.character.location_id) {
        announce_location(state, &location.name);
    }
    state.dirty = true;
    lifecycle.mark_dirty();
    sync_spatial_to_game(state, lifecycle);
}

fn transition_to_resident_area(
    state: &mut SpatialExplorationState,
    game: &GameState,
    global: GlobalSpatialPosition,
) -> bool {
    let Some(current_area_id) = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone())
    else {
        return false;
    };
    let current_contains = state.position_valid_for_area
        && state
            .maps
            .get(&current_area_id)
            .is_some_and(|map| local_position_is_inside_map(state.position, map));
    state.position_valid_for_area = current_contains;
    if current_contains {
        return false;
    }

    let candidates = state
        .area_streaming_plan
        .as_ref()
        .into_iter()
        .flat_map(|plan| plan.active_ids())
        .filter(|id| *id != current_area_id.as_str())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    for area_id in candidates {
        let (Some(mut map), Some(surface)) = (
            state.maps.get(&area_id).cloned(),
            state.area_surfaces.get(&area_id).cloned(),
        ) else {
            continue;
        };
        let Some(location_id) = spatial_location_entity_id(&map.location_id) else {
            continue;
        };
        sync_map_interactable_placements(
            &mut map,
            game,
            location_id,
            &area_id,
            Some(&surface),
            None,
        );
        let Some(position) = state.surface_sampler.as_mut().and_then(|sampler| {
            local_exploration_position_at_global_surface_position(&map, &surface, sampler, global)
        }) else {
            continue;
        };
        if !local_position_is_inside_map(position, &map) {
            continue;
        }
        let tile = GridPosition {
            x: position.x.floor() as u16,
            y: position.y.floor() as u16,
        };
        if !map.is_walkable(tile) || !is_position_walkable(&map, position) {
            continue;
        }

        state.maps.insert(area_id.clone(), map.clone());
        state.surface = Some(surface);
        state.position = position;
        state.position_valid_for_area = true;
        state.geology = None;
        state.biome = game
            .world
            .location_by_id(location_id)
            .and_then(|location| location_biome(game, location.id));
        if let Some(session) = state.session.as_mut() {
            session.location_id = map.location_id.clone();
            session.area_id = area_id;
            session.position = tile;
        }
        let location_name = game
            .world
            .location_by_id(location_id)
            .map(|location| location.name.as_str())
            .unwrap_or("the surrounding area");
        announce_location(state, location_name);
        map_mark_discovered(state, position);
        state.dirty = true;
        return true;
    }
    false
}
fn surface_tile_is_active(
    state: &SpatialExplorationState,
    position: GridPosition,
    streaming_enabled: bool,
) -> bool {
    if !streaming_enabled {
        return true;
    }
    let Some(surface) = state.surface.as_ref() else {
        return true;
    };
    if state.surface_chunk_residency.active_count() == 0 {
        return true;
    }
    let Some((x_mm, z_mm)) =
        surface.global_horizontal_position_at_tile_center(position.x, position.y)
    else {
        return true;
    };
    state
        .surface_chunk_residency
        .is_active(SurfaceChunkCoordinate::from_horizontal_position(x_mm, z_mm))
}

fn surface_actor_is_active(
    state: &SpatialExplorationState,
    local_position: GridPosition,
    global_position: Option<GlobalSpatialPosition>,
    streaming_enabled: bool,
) -> bool {
    if !streaming_enabled {
        return true;
    }
    let Some(surface) = state.surface.as_ref() else {
        return true;
    };
    if state.surface_chunk_residency.active_count() == 0 {
        return true;
    }
    let coordinate = global_position
        .map(SurfaceChunkCoordinate::from_global_position)
        .or_else(|| {
            surface
                .global_horizontal_position_at_tile_center(local_position.x, local_position.y)
                .map(|(x_mm, z_mm)| SurfaceChunkCoordinate::from_horizontal_position(x_mm, z_mm))
        });
    coordinate.is_none_or(|coordinate| state.surface_chunk_residency.is_active(coordinate))
}

fn local_exploration_position_at_global_surface_position(
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    sampler: &mut GlobalSurfaceSampler,
    position: GlobalSpatialPosition,
) -> Option<Vec2> {
    let (x, z) = surface.unbounded_map_offset_mm_at_global_position(position)?;
    let local = Vec2::new(
        x as f32 / LOCAL_SURFACE_TILE_SIZE_MM as f32,
        z as f32 / LOCAL_SURFACE_TILE_SIZE_MM as f32,
    );
    if !local.is_finite() {
        return None;
    }
    let sample = sampler.sample_at_global_position(position.x_mm, position.z_mm)?;
    let inside_map = local.x >= 0.0
        && local.y >= 0.0
        && local.x < f32::from(map.width)
        && local.y < f32::from(map.height);
    if !inside_map {
        return (sample.water() == SurfaceWaterFeature::Land).then_some(local);
    }
    let tile = GridPosition {
        x: local.x.floor() as u16,
        y: local.y.floor() as u16,
    };
    (sample.water() == SurfaceWaterFeature::Land
        || matches!(map.terrain_at(tile), Some(Terrain::Ford | Terrain::Bridge)))
    .then_some(local)
}

fn sync_spatial_to_game(state: &mut SpatialExplorationState, lifecycle: &mut LifecycleState) {
    if state.sandbox_mode {
        return;
    }
    let (Some(session), Some(game_session)) = (state.session.as_ref(), lifecycle.session.as_mut())
    else {
        return;
    };
    let Some(map) = state.maps.get(&session.area_id) else {
        return;
    };
    game_session
        .state
        .world
        .upsert_spatial_area_with_id(session.area_id.clone(), map.clone());
    if let Some(location_id) = map
        .location_id
        .strip_prefix("location.")
        .and_then(|value| value.parse::<u64>().ok())
    {
        let previous_location_id = game_session.state.character.location_id;
        if previous_location_id != location_id {
            let connecting_routes = game_session
                .state
                .world
                .routes
                .iter()
                .filter(|route| {
                    (route.location_a_id == previous_location_id
                        && route.location_b_id == location_id)
                        || (route.location_b_id == previous_location_id
                            && route.location_a_id == location_id)
                })
                .map(|route| route.id.clone())
                .collect::<Vec<_>>();
            for route_id in connecting_routes {
                game_session.state.world.mark_route_discovered(route_id);
            }
            game_session.state.character.location_id = location_id;
        }
        if let Some(region_id) = game_session
            .state
            .world
            .location_by_id(location_id)
            .map(|location| location.region_id)
        {
            game_session.state.world.mark_region_surveyed(region_id);
        }
    }
    let discovered_routes = map
        .exits
        .iter()
        .filter(|exit| map.is_tile_discovered(exit.position))
        .filter_map(|exit| exit.route_id.clone())
        .collect::<Vec<_>>();
    for route_id in discovered_routes {
        game_session.state.world.mark_route_discovered(route_id);
    }
    if game_session.state.character.exploration_session.as_ref() != Some(session) {
        game_session.state.character.exploration_session = Some(session.clone());
    }
    let position = ExplorationPosition {
        x: state.position.x,
        y: state.position.y,
    };
    if game_session.state.character.exploration_position != Some(position) {
        game_session.state.character.exploration_position = Some(position);
    }

    if state.connector_traversal.is_none() {
        if let Some(origin) = state.local_spatial_origin {
            state.physics_global_position = global_position_from_local_area(origin, state.position);
        }
    }
    let global_position = state.physics_global_position.or_else(|| {
        if let (Some(surface), Some(sampler)) =
            (state.surface.as_ref(), state.surface_sampler.as_mut())
        {
            if is_outdoor_position_walkable(
                map,
                surface,
                sampler,
                state.position,
                state.physics_global_position,
            ) {
                global_surface_position_at_local_position_unbounded(
                    surface,
                    sampler,
                    state.position,
                )
            } else {
                None
            }
        } else {
            None
        }
    });
    game_session
        .state
        .character
        .set_global_spatial_position(global_position);
    game_session.state.character.spatial_connector_travel =
        state.connector_traversal.as_ref().map(|traversal| {
            crate::spatial::SpatialConnectorTravel {
                connection_id: traversal.connection_id.clone(),
                reverse: traversal.reverse,
            }
        });

    // Project area-owned actor placements back into their world records. Their
    // narrative location IDs are not spatial ownership keys.
    let actor_positions = if let Some(surface) = state.surface.as_ref() {
        project_spatial_entity_global_positions(map, surface)
    } else {
        game_session
            .state
            .world
            .spatial_areas
            .iter()
            .find(|area| {
                area.id == session.area_id && area.environment != SpatialEnvironment::Uncalibrated
            })
            .map(project_spatial_area_entity_global_positions)
            .unwrap_or_default()
    };
    for (entity_id, kind, global_position) in actor_positions {
        match kind {
            SpatialEntityKind::Npc => {
                if let Some(npc) = game_session
                    .state
                    .npcs
                    .iter_mut()
                    .find(|npc| npc.id == entity_id)
                {
                    npc.set_global_spatial_position(Some(global_position));
                }
            }
            SpatialEntityKind::Corpse => {
                if let Some(corpse) = game_session
                    .state
                    .corpses
                    .iter_mut()
                    .find(|corpse| corpse.id == entity_id)
                {
                    corpse.set_global_spatial_position(Some(global_position));
                }
            }
        }
    }
}

fn session_position(state: &SpatialExplorationState) -> Vec2 {
    state.position
}

fn map_mark_discovered(state: &mut SpatialExplorationState, position: Vec2) -> Vec<String> {
    let Some(session) = state.session.as_ref() else {
        return Vec::new();
    };
    let Some(map) = state.maps.get_mut(&session.area_id) else {
        return Vec::new();
    };

    if !position.is_finite()
        || position.x < 0.0
        || position.y < 0.0
        || position.x >= f32::from(map.width)
        || position.y >= f32::from(map.height)
    {
        return Vec::new();
    }

    let center = GridPosition {
        x: position.x.floor() as u16,
        y: position.y.floor() as u16,
    };
    for y in center.y.saturating_sub(2)..=center.y.saturating_add(2).min(map.height - 1) {
        for x in center.x.saturating_sub(2)..=center.x.saturating_add(2).min(map.width - 1) {
            map.mark_tile_discovered(GridPosition { x, y });
        }
    }

    let width = usize::from(map.width);
    let discovered_tiles = &map.discovered_tiles;
    let mut revealed = Vec::new();
    for poi in &mut map.points_of_interest {
        let index = usize::from(poi.position.y) * width + usize::from(poi.position.x);
        if !poi.discovered && discovered_tiles.get(index).copied().unwrap_or(false) {
            poi.discovered = true;
            revealed.push(poi.title.clone());
        }
    }
    revealed
}

fn interact_with_poi(
    state: &mut SpatialExplorationState,
    lifecycle: &mut LifecycleState,
    poi_id: &str,
) {
    let Some(session) = state.session.as_ref() else {
        return;
    };
    let area_id = session.area_id.clone();
    let position = session_position(state);
    let Some(poi) = state
        .maps
        .get(&area_id)
        .and_then(|map| map.points_of_interest.iter().find(|poi| poi.id == poi_id))
        .cloned()
    else {
        state.message = Some("There is nothing here that answers your attention.".to_string());
        state.dirty = true;
        return;
    };
    let Some(map) = state.maps.get(&area_id) else {
        return;
    };
    if !poi_interaction_available_for(map, position, &poi) {
        state.message = Some("Move closer and find a clear approach.".to_string());
        state.dirty = true;
        return;
    }

    let Some(game_session) = lifecycle.session.as_mut() else {
        return;
    };
    if game_session.state.character.knows_evidence(poi_id) {
        state.message = Some(format!(
            "You have already examined {}. You find nothing new.",
            poi.title
        ));
        state.dirty = true;
        return;
    }
    if !poi.is_available_to(
        &game_session.state.character.known_evidence_ids,
        &game_session.state.character.known_conclusion_ids,
    ) {
        state.message = Some(format!(
            "You cannot yet make sense of {}. Another piece of evidence may help.",
            poi.title
        ));
        state.dirty = true;
        return;
    }

    if let Some(map) = state.maps.get_mut(&area_id) {
        if let Some(current_poi) = map.point_of_interest_mut(poi_id) {
            // This flag records that the physical site has been examined by
            // someone. It does not grant knowledge to later characters.
            current_poi.discovered = true;
            current_poi.interacted = true;
        }
    }

    let character_name = game_session.state.character.display_name();
    let turn = game_session.state.character.turn;
    game_session
        .state
        .character
        .record_evidence(poi_id.to_string());
    crate::game::quests::sync_active_quests(&mut game_session.state);
    game_session.state.world.record_history(
        turn,
        format!(
            "{} examined {}: {} The discovery has been recorded.",
            character_name, poi.title, poi.description
        ),
    );

    state.message = Some(format!(
        "{}. {} You have the distinct impression that something noticed.",
        poi.title, poi.description
    ));
    state.dirty = true;
    sync_spatial_to_game(state, lifecycle);
}

fn open_interaction_wheel(state: &mut SpatialExplorationState, lifecycle: &LifecycleState) {
    if state.interaction_wheel.is_some() {
        return;
    }
    let entries = state
        .session
        .as_ref()
        .and_then(|session| state.maps.get(&session.area_id))
        .and_then(|map| {
            lifecycle.session.as_ref().map(|game_session| {
                available_interactions(map, &game_session.state, state.position)
            })
        })
        .unwrap_or_default();

    if entries.is_empty() {
        state.message = Some("There is nothing within reach that can be approached.".to_string());
        state.dirty = true;
        return;
    }

    state.message = None;
    state.interaction_wheel = Some(SpatialInteractionWheel {
        entries,
        selected: 0,
        phase: InteractionWheelPhase::Opening,
        elapsed: 0.0,
        selection_elapsed: INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS,
        pending: None,
    });
}

fn close_interaction_wheel(state: &mut SpatialExplorationState, selected: Option<usize>) {
    let Some(wheel) = state.interaction_wheel.as_mut() else {
        return;
    };
    if wheel.phase == InteractionWheelPhase::Closing {
        return;
    }
    if let Some(index) = selected {
        let Some(interaction) = wheel.entries.get(index).cloned() else {
            return;
        };
        if wheel.selected != index {
            wheel.selected = index;
            wheel.selection_elapsed = 0.0;
        }
        wheel.pending = Some(interaction);
    } else {
        wheel.pending = None;
    }
    wheel.phase = InteractionWheelPhase::Closing;
    wheel.elapsed = 0.0;
}

fn confirm_interaction_wheel(state: &mut SpatialExplorationState) {
    let selected = state
        .interaction_wheel
        .as_ref()
        .filter(|wheel| wheel.phase != InteractionWheelPhase::Closing)
        .map(|wheel| wheel.selected);
    if let Some(selected) = selected {
        close_interaction_wheel(state, Some(selected));
    }
}

fn move_interaction_wheel_selection(state: &mut SpatialExplorationState, direction: Vec2) {
    let Some(wheel) = state.interaction_wheel.as_mut() else {
        return;
    };
    if wheel.phase == InteractionWheelPhase::Closing {
        return;
    }
    if let Some(selected) = interaction_wheel_index_for_direction(wheel.entries.len(), direction) {
        if wheel.selected != selected {
            wheel.selected = selected;
            wheel.selection_elapsed = 0.0;
        }
    }
}

fn set_spatial_door_state(
    state: &mut SpatialExplorationState,
    id: &str,
    next: crate::spatial::DoorState,
) {
    let changed = state
        .session
        .as_ref()
        .and_then(|session| state.maps.get_mut(&session.area_id))
        .is_some_and(|map| map.set_door_state(id, next));
    state.message = Some(if changed {
        match next {
            crate::spatial::DoorState::Open => "You open the door.".to_string(),
            crate::spatial::DoorState::Closed => "You close the door.".to_string(),
            crate::spatial::DoorState::Locked => "The door is locked.".to_string(),
        }
    } else {
        "The door cannot be moved.".to_string()
    });
    state.dirty = true;
}

fn execute_available_interaction(
    state: &mut SpatialExplorationState,
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    combat_state: &mut crate::bevy_combat::CombatState,
    requests: &mut MessageWriter<SpatialInteractionRequest>,
    interaction: AvailableInteraction,
) {
    let still_available = state
        .session
        .as_ref()
        .and_then(|session| state.maps.get(&session.area_id))
        .zip(lifecycle.session.as_ref())
        .is_some_and(|(map, game_session)| {
            available_interactions(map, &game_session.state, state.position)
                .iter()
                .any(|candidate| candidate.stable_key() == interaction.stable_key())
        });
    if !still_available {
        state.message = Some("That action is no longer available.".to_string());
        state.dirty = true;
        return;
    }

    match (interaction.action, interaction.target) {
        (InteractionActionKind::Talk, InteractionTarget::Npc(id)) => {
            requests.write(SpatialInteractionRequest::Talk(id));
        }
        (InteractionActionKind::SearchRemains, InteractionTarget::Corpse(id)) => {
            requests.write(SpatialInteractionRequest::SearchRemains(id));
        }
        (InteractionActionKind::EngageEncounter, InteractionTarget::Encounter(id)) => {
            sync_spatial_to_game(state, lifecycle);
            let result = lifecycle.session.as_mut().map(|session| {
                crate::bevy_combat::begin_spatial(&mut session.state, combat_state, &id)
            });
            match result {
                Some(Ok(())) => {
                    navigation.open_screen(ScreenId::Combat);
                    state.interaction_wheel = None;
                    state.dirty = true;
                }
                Some(Err(message)) => {
                    state.message = Some(message);
                    state.dirty = true;
                }
                None => {}
            }
        }
        (InteractionActionKind::Examine, InteractionTarget::PointOfInterest(id)) => {
            interact_with_poi(state, lifecycle, &id);
        }
        (InteractionActionKind::Enter, InteractionTarget::Passage { id, destination_id }) => {
            use_map_exit(state, lifecycle, navigation, &id, destination_id);
        }
        (InteractionActionKind::OpenDoor, InteractionTarget::Door { id }) => {
            set_spatial_door_state(state, &id, crate::spatial::DoorState::Open);
        }
        (InteractionActionKind::CloseDoor, InteractionTarget::Door { id }) => {
            set_spatial_door_state(state, &id, crate::spatial::DoorState::Closed);
        }
        (InteractionActionKind::TryLockedDoor, InteractionTarget::Door { id }) => {
            state.message = Some(format!("The door is locked: {id}."));
            state.dirty = true;
        }
        _ => {
            state.message = Some("That action is not available for this target.".to_string());
            state.dirty = true;
        }
    }
}

#[derive(SystemParam)]
struct SpatialWheelAnimationParams<'w, 's> {
    time: Res<'w, Time>,
    state: ResMut<'w, SpatialExplorationState>,
    lifecycle: ResMut<'w, LifecycleState>,
    navigation: ResMut<'w, NavigationState>,
    combat_state: ResMut<'w, crate::bevy_combat::CombatState>,
    requests: MessageWriter<'w, SpatialInteractionRequest>,
    wheel_roots: Query<'w, 's, &'static mut UiTransform, With<SpatialInteractionWheelRoot>>,
    wheel_entries: Query<
        'w,
        's,
        (&'static SpatialWheelEntry, &'static mut UiTransform),
        Without<SpatialInteractionWheelRoot>,
    >,
}

fn update_spatial_wheel_animation(mut params: SpatialWheelAnimationParams<'_, '_>) {
    let mut finished_close = false;
    let mut pending = None;
    if let Some(wheel) = params.state.interaction_wheel.as_mut() {
        wheel.elapsed += params.time.delta_secs();
        wheel.selection_elapsed = (wheel.selection_elapsed + params.time.delta_secs())
            .min(INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS);
        if wheel.phase == InteractionWheelPhase::Opening
            && wheel.elapsed >= INTERACTION_WHEEL_ANIMATION_SECONDS
        {
            wheel.phase = InteractionWheelPhase::Open;
            wheel.elapsed = 0.0;
        } else if wheel.phase == InteractionWheelPhase::Closing
            && wheel.elapsed >= INTERACTION_WHEEL_ANIMATION_SECONDS
        {
            pending = wheel.pending.take();
            finished_close = true;
        }
        let scale = interaction_wheel_scale(wheel);
        for mut transform in &mut params.wheel_roots {
            transform.scale = Vec2::splat(scale);
        }
        for (entry, mut transform) in &mut params.wheel_entries {
            transform.scale = Vec2::splat(interaction_wheel_entry_scale(
                entry.0 == wheel.selected,
                wheel.selection_elapsed,
            ));
        }
    }

    if finished_close {
        params.state.interaction_wheel = None;
        if let Some(interaction) = pending {
            execute_available_interaction(
                &mut params.state,
                &mut params.lifecycle,
                &mut params.navigation,
                &mut params.combat_state,
                &mut params.requests,
                interaction,
            );
        }
    }
}

fn begin_shaft_transit(
    state: &mut SpatialExplorationState,
    target_location_id: EntityId,
    route_id: String,
    destination_position: GlobalSpatialPosition,
    ascending: bool,
) {
    state.shaft_transit = Some(ShaftTransit {
        target_location_id,
        route_id,
        destination_position,
        ascending,
        elapsed_seconds: 0.0,
        transitioned: false,
    });
    state.interaction_wheel = None;
    state
        .player_animation
        .set_motion(0.0, if ascending { 1.0 } else { -1.0 }, true, 1.0);
    state.dirty = true;
}

fn use_map_exit(
    state: &mut SpatialExplorationState,
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    exit_id: &str,
    target_location_id: EntityId,
) {
    let Some(source_location_id) = lifecycle
        .session
        .as_ref()
        .map(|session| session.state.character.location_id)
    else {
        state.message = Some("The current world session is unavailable.".to_string());
        state.dirty = true;
        return;
    };
    let expected_map_id = format!("location.{source_location_id}");
    let active_map_matches = state
        .session
        .as_ref()
        .is_some_and(|session| session.location_id == expected_map_id);
    let selected_passage = state
        .session
        .as_ref()
        .and_then(|session| state.maps.get(&session.area_id))
        .and_then(|map| {
            map.exits
                .iter()
                .find(|exit| exit.id == exit_id && exit.target_location_id == target_location_id)
                .map(|exit| {
                    (
                        exit.route_id.clone(),
                        exit.frontier.clone(),
                        exit.cave_target.clone(),
                        exit_interaction_available(map, state.position, exit),
                    )
                })
        });

    let Some((route_id, frontier_target, cave_target, passage_available)) = selected_passage else {
        state.message = Some("Move closer to the passage and find a clear approach.".to_string());
        state.dirty = true;
        return;
    };
    if !active_map_matches || !passage_available {
        state.message = Some("Move closer to the passage and find a clear approach.".to_string());
        state.dirty = true;
        return;
    }

    let active_area_id = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone())
        .unwrap_or_default();
    if exit_id.starts_with("spatial-area-connection.") {
        let area_connection = lifecycle.session.as_ref().and_then(|session| {
            session
                .state
                .world
                .spatial_area_connections_from(&active_area_id)
                .find(|(connection, reverse)| {
                    let endpoint_exit_id = if *reverse {
                        connection.destination_exit_id.as_str()
                    } else {
                        connection.source_exit_id.as_str()
                    };
                    crate::spatial::spatial_area_connection_exit_id(
                        &connection.id,
                        *reverse,
                        endpoint_exit_id,
                    ) == exit_id
                })
                .map(|(connection, reverse)| (connection.clone(), reverse))
        });
        let Some((connection, reverse)) = area_connection else {
            state.message = Some("That local passage is no longer connected.".to_string());
            state.dirty = true;
            return;
        };
        if connection.owner_location_id != source_location_id
            || target_location_id != source_location_id
        {
            state.message = Some("That local passage has an invalid destination.".to_string());
            state.dirty = true;
            return;
        }
        let current_global = state.physics_global_position.or_else(|| {
            state
                .local_spatial_origin
                .and_then(|origin| global_position_from_local_area(origin, state.position))
        });
        let Some(current_global) = current_global else {
            state.message =
                Some("This passage has no calibrated physical starting position.".to_string());
            state.dirty = true;
            return;
        };
        if lifecycle.session.is_none() {
            state.message = Some("The current world session is unavailable.".to_string());
            state.dirty = true;
            return;
        }
        sync_spatial_to_game(state, lifecycle);
        let Some(game_state) = lifecycle.session.as_ref().map(|session| &session.state) else {
            return;
        };
        if let Err(message) = begin_spatial_connector_traversal(
            state,
            game_state,
            connection,
            reverse,
            current_global,
            false,
        ) {
            state.message = Some(message.to_string());
            state.dirty = true;
        } else if let Some(traversal) = state
            .connector_traversal
            .clone()
            .filter(|traversal| traversal.path.len() == 1)
        {
            complete_spatial_connector_traversal(state, lifecycle, traversal, current_global);
        } else {
            sync_spatial_to_game(state, lifecycle);
        }
        return;
    }

    if target_location_id == 0 {
        if let Some(cave_target) = cave_target {
            sync_spatial_to_game(state, lifecycle);
            let materialized = lifecycle.session.as_mut().map(|session| {
                crate::geography::caves::materialize_connection(
                    &mut session.state.world,
                    source_location_id,
                    &cave_target,
                )
            });
            let Some(Ok(materialized)) = materialized else {
                state.message = Some("That cave connection is no longer valid.".to_string());
                state.dirty = true;
                return;
            };
            let Some(area_id) = state
                .session
                .as_ref()
                .map(|session| session.area_id.clone())
            else {
                return;
            };
            let Some(map) = state.maps.get_mut(&area_id) else {
                state.message = Some("The current local map is unavailable.".to_string());
                state.dirty = true;
                return;
            };
            let Some(exit) = map.exits.iter_mut().find(|exit| exit.id == exit_id) else {
                state.message = Some("The cave entrance could not be located.".to_string());
                state.dirty = true;
                return;
            };
            exit.route_id = Some(materialized.route_id.clone());
            exit.target_location_id = materialized.location_id;
            sync_spatial_to_game(state, lifecycle);
            if cave_target.id.starts_with("vertical.") {
                begin_shaft_transit(
                    state,
                    materialized.location_id,
                    materialized.route_id,
                    cave_target.destination_position,
                    cave_target.destination_position.y_mm > cave_target.source_position.y_mm,
                );
            } else if let Err(message) = travel_to_location(
                state,
                lifecycle,
                navigation,
                materialized.location_id,
                Some(&materialized.route_id),
                Some(cave_target.destination_position),
                "The cave connection could not be entered.",
            ) {
                state.message = Some(message.to_string());
                state.dirty = true;
            }
            return;
        }
        let Some(frontier_target) = frontier_target else {
            state.message = Some("That passage has no valid frontier destination.".to_string());
            state.dirty = true;
            return;
        };
        sync_spatial_to_game(state, lifecycle);
        let materialized = lifecycle.session.as_mut().map(|session| {
            crate::geography::frontier::materialize_frontier(
                &mut session.state.world,
                source_location_id,
                &frontier_target,
            )
        });
        let Some(Ok(materialized)) = materialized else {
            state.message = Some(
                "No traversable land connection could be found beyond this frontier.".to_string(),
            );
            state.dirty = true;
            return;
        };

        let route = lifecycle
            .session
            .as_ref()
            .and_then(|session| session.state.world.route_by_id(&materialized.route_id))
            .cloned();
        let Some(route) = route else {
            state.message = Some("The frontier route could not be established.".to_string());
            state.dirty = true;
            return;
        };
        let geography = route.geography.as_ref();
        let profile = geography
            .map(|geography| geography.profile)
            .filter(|profile| *profile != RouteProfile::Unavailable);
        let preferred_side = geography
            .and_then(|geography| geography.heading_from(route.location_a_id == source_location_id))
            .map(|heading| match heading {
                RouteHeading::North => crate::spatial::MapExitSide::North,
                RouteHeading::East => crate::spatial::MapExitSide::East,
                RouteHeading::South => crate::spatial::MapExitSide::South,
                RouteHeading::West => crate::spatial::MapExitSide::West,
            });
        if let Some(area_id) = state
            .session
            .as_ref()
            .map(|session| session.area_id.clone())
        {
            if let Some(map) = state.maps.get_mut(&area_id) {
                configure_map_routes(
                    map,
                    &[MapRouteDestination {
                        route_id: route.id.clone(),
                        target_location_id: materialized.location_id,
                        profile,
                        preferred_side,
                        preferred_edge_offset_q16: None,
                        frontier_id: Some(frontier_target.id.clone()),
                    }],
                );
            }
        }
        sync_spatial_to_game(state, lifecycle);
        if let Err(message) = travel_to_location(
            state,
            lifecycle,
            navigation,
            materialized.location_id,
            Some(&materialized.route_id),
            None,
            "The new frontier route could not be entered.",
        ) {
            state.message = Some(message.to_string());
            state.dirty = true;
        }
        return;
    }

    let valid_connection = lifecycle.session.as_ref().is_some_and(|session| {
        crate::game::actions::has_location_route_connection(
            &session.state,
            target_location_id,
            route_id.as_deref(),
        )
    });
    if !valid_connection {
        state.message = Some("That passage no longer leads to a connected location.".to_string());
        state.dirty = true;
        return;
    }

    let blocked_reason = route_id.as_deref().and_then(|id| {
        lifecycle
            .session
            .as_ref()
            .and_then(|session| session.state.world.route_travel_block_reason(id))
    });
    if let Some(reason) = blocked_reason {
        state.message = Some(reason.to_string());
        state.dirty = true;
        return;
    }

    let valid_route = lifecycle.session.as_ref().is_some_and(|session| {
        crate::game::actions::has_location_travel_route(
            &session.state,
            target_location_id,
            route_id.as_deref(),
        )
    });
    if !valid_route {
        state.message = Some("That passage no longer leads to a connected location.".to_string());
        state.dirty = true;
        return;
    }

    let route_crossings = route_id
        .as_deref()
        .and_then(|route_id| {
            lifecycle.session.as_ref().and_then(|session| {
                session.state.world.route_by_id(route_id).and_then(|route| {
                    route.geography.as_ref().map(|geography| {
                        geography
                            .resolved_travel_crossings(route.location_a_id == source_location_id)
                            .into_iter()
                            .filter_map(|crossing| {
                                let (entry, exit, kind) = match crossing.kind {
                                    RouteCrossingKind::Lake => {
                                        let banks = crossing.lake_banks?;
                                        (banks.entry, banks.exit, RouteTransitKind::Ferry)
                                    }
                                    RouteCrossingKind::River => {
                                        let banks = crossing.river_banks?;
                                        let kind = match crossing.infrastructure {
                                            RouteInfrastructure::Ford => RouteTransitKind::Ford,
                                            RouteInfrastructure::Bridge => RouteTransitKind::Bridge,
                                            _ => return None,
                                        };
                                        (banks.entry, banks.exit, kind)
                                    }
                                    _ => return None,
                                };
                                Some(RouteTransitCrossing {
                                    horizontal: exit.x_q16.abs_diff(entry.x_q16)
                                        >= exit.y_q16.abs_diff(entry.y_q16),
                                    kind,
                                })
                            })
                            .collect::<Vec<_>>()
                    })
                })
            })
        })
        .unwrap_or_default();
    let route_journey = route_id.as_deref().and_then(|route_id| {
        lifecycle.session.as_ref().and_then(|session| {
            let world = &session.state.world;
            let route = world.route_by_id(route_id)?;
            let geography = route.geography.as_ref()?;
            let world_seed = world.geography_seed?;
            let samples = geography.landscape_samples(
                world_seed,
                world.geography_ruleset_version,
                route.location_a_id == source_location_id,
            );
            (!samples.is_empty()).then_some(RouteJourney {
                samples,
                elapsed_seconds: 0.0,
            })
        })
    });
    if !route_crossings.is_empty() || route_journey.is_some() {
        let Some(route_id) = route_id else {
            return;
        };
        let destination_name = lifecycle
            .session
            .as_ref()
            .and_then(|session| session.state.world.location_by_id(target_location_id))
            .map(|location| location.name.clone())
            .unwrap_or_else(|| "the far shore".to_string());
        state.route_transit = Some(RouteTransit {
            target_location_id,
            route_id: route_id.clone(),
            destination_name,
            journey: route_journey,
            crossings: route_crossings,
            crossing_index: 0,
            elapsed_seconds: 0.0,
            stage: RouteTransitStage::Boarding,
        });
        state.interaction_wheel = None;
        state.player_animation.stop();
        state.dirty = true;
        return;
    }

    if let Some(target) = cave_target
        .as_ref()
        .filter(|target| target.id.starts_with("vertical."))
    {
        let Some(route_id) = route_id.clone() else {
            state.message = Some("That shaft has no established route.".to_string());
            state.dirty = true;
            return;
        };
        begin_shaft_transit(
            state,
            target_location_id,
            route_id,
            target.destination_position,
            target.destination_position.y_mm > target.source_position.y_mm,
        );
        return;
    }

    if let Err(message) = travel_to_location(
        state,
        lifecycle,
        navigation,
        target_location_id,
        route_id.as_deref(),
        cave_target
            .as_ref()
            .map(|target| target.destination_position),
        "That passage no longer leads to a connected location.",
    ) {
        state.message = Some(message.to_string());
        state.dirty = true;
    }
}

fn travel_to_location(
    state: &mut SpatialExplorationState,
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    target_location_id: EntityId,
    route_id: Option<&str>,
    arrival_global_position: Option<crate::spatial_chunks::GlobalSpatialPosition>,
    invalid_route_message: &'static str,
) -> Result<(), &'static str> {
    sync_spatial_to_game(state, lifecycle);
    let destination_area_id = lifecycle
        .session
        .as_ref()
        .map(|session| {
            session
                .state
                .world
                .primary_spatial_area_id(target_location_id)
        })
        .ok_or("The current world session is unavailable.")?;
    let Some((old_turn, source_location_id, destination_map_existed)) =
        lifecycle.session.as_ref().map(|session| {
            (
                session.state.character.turn,
                session.state.character.location_id,
                session
                    .state
                    .world
                    .spatial_area_by_id(&destination_area_id)
                    .is_some(),
            )
        })
    else {
        return Err("The current world session is unavailable.");
    };
    let selected_route_id = route_id.map(str::to_string).or_else(|| {
        lifecycle.session.as_ref().and_then(|session| {
            session
                .state
                .world
                .routes_from(source_location_id)
                .filter(|(route, destination)| {
                    *destination == target_location_id
                        && session
                            .state
                            .world
                            .route_travel_block_reason(&route.id)
                            .is_none()
                })
                .map(|(route, _)| route.id.clone())
                .min()
        })
    });
    let Some(selected_route_id) = selected_route_id else {
        return Err(invalid_route_message);
    };
    let valid_route = lifecycle.session.as_ref().is_some_and(|session| {
        crate::game::actions::has_location_travel_route(
            &session.state,
            target_location_id,
            Some(&selected_route_id),
        )
    });
    if !valid_route {
        return Err(invalid_route_message);
    }

    let travel_result = lifecycle.session.as_mut().map(|session| {
        crate::game::actions::travel_via_route(
            &mut session.state,
            target_location_id,
            &selected_route_id,
        )
    });
    match travel_result {
        Some(Ok(())) => {}
        Some(Err(_)) | None => return Err(invalid_route_message),
    }

    let Some(game_state) = lifecycle.session.as_ref().map(|session| &session.state) else {
        return Err("The current world session is unavailable.");
    };
    if game_state.character.location_id != target_location_id {
        return Err(invalid_route_message);
    }

    let arrival_outcome = game_state
        .world
        .history
        .iter()
        .rev()
        .find(|entry| entry.turn > old_turn && entry.outcome.is_some())
        .and_then(|entry| entry.outcome.clone());
    let alive = game_state.character.alive;

    if !alive {
        lifecycle.phase = LifecyclePhase::Death;
        lifecycle.selected = 0;
        lifecycle.mark_dirty();
        exit_spatial(state, navigation);
        return Ok(());
    }

    enter(state, game_state, navigation);
    let active_destination_area_id = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone())
        .unwrap_or(destination_area_id);
    {
        let route_id = selected_route_id.as_str();
        let preferred_edge = lifecycle
            .session
            .as_ref()
            .and_then(|session| session.state.world.route_by_id(route_id))
            .and_then(|route| {
                let geography = route.geography.as_ref()?;
                let from_a = route.location_a_id == target_location_id;
                state.surface.as_ref()?.route_edge(&geography.path, from_a)
            });
        let preferred_side = preferred_edge.map(|edge| match edge.side {
            crate::geography::local_surface::LocalSurfaceEdgeSide::North => {
                crate::spatial::MapExitSide::North
            }
            crate::geography::local_surface::LocalSurfaceEdgeSide::East => {
                crate::spatial::MapExitSide::East
            }
            crate::geography::local_surface::LocalSurfaceEdgeSide::South => {
                crate::spatial::MapExitSide::South
            }
            crate::geography::local_surface::LocalSurfaceEdgeSide::West => {
                crate::spatial::MapExitSide::West
            }
        });
        let preferred_offset = preferred_edge.map(|edge| edge.offset_q16);
        let arrival = state
            .maps
            .get_mut(&active_destination_area_id)
            .and_then(|map| {
                if destination_map_existed {
                    map.route_arrival_position(
                        route_id,
                        source_location_id,
                        preferred_side,
                        preferred_offset,
                    )
                } else {
                    map.prepare_route_arrival_position(
                        route_id,
                        source_location_id,
                        preferred_side,
                        preferred_offset,
                    )
                }
            });
        if let Some(position) = arrival {
            state.position = Vec2::new(f32::from(position.x) + 0.5, f32::from(position.y) + 0.5);
            state.dirty = true;
        }
    }
    if let Some(global_position) = arrival_global_position {
        state.physics_global_position = Some(global_position);
        state.local_spatial_origin = if state.surface.is_none() {
            state.maps.get(&active_destination_area_id).and_then(|map| {
                map.exits
                    .iter()
                    .find(|exit| {
                        exit.route_id.as_deref() == Some(selected_route_id.as_str())
                            && exit.target_location_id == source_location_id
                    })
                    .map(|exit| LocalSpatialAreaOrigin {
                        global_position,
                        local_position: Vec2::new(
                            f32::from(exit.position.x) + 0.5,
                            f32::from(exit.position.y) + 0.5,
                        ),
                        tile_size_mm: 1_000,
                    })
            })
        } else {
            None
        };
        state.position_valid_for_area = false;
        state.dirty = true;
    }
    if let Some(outcome) = arrival_outcome {
        state.message = Some(outcome);
        state.dirty = true;
    }
    lifecycle.mark_dirty();
    sync_spatial_to_game(state, lifecycle);
    Ok(())
}

fn open_spatial_developer_console(
    state: &mut SpatialExplorationState,
    navigation: &mut NavigationState,
) {
    state.interaction_wheel = None;
    state.player_animation.stop();
    navigation.open_screen(ScreenId::Console);
}

fn exit_spatial(state: &mut SpatialExplorationState, navigation: &mut NavigationState) {
    state.message = None;
    state.location_notice = None;
    state.location_notice_remaining_seconds = 0.0;
    state.interaction_wheel = None;
    state.dirty = true;
    if state.sandbox_mode {
        if let Some(session) = state.session.take() {
            if let Some(map) = state.maps.remove(&session.area_id) {
                state.sandbox_map = Some(map);
            }
        }
        state.sandbox_mode = false;
        state.position = Vec2::ZERO;
        navigation.current_screen = Some(ScreenId::WorldLab);
        navigation.return_screen = None;
        navigation.selected = 0;
    }
    // The campaign has no manual exit; this function only returns a World Lab
    // playtest to its editor.
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy systems require independent resources and queries.
fn update_spatial_world(
    mut commands: Commands,
    time: Res<Time>,
    mut state: ResMut<SpatialExplorationState>,
    navigation: Res<NavigationState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    assets: Res<SpatialRenderAssets>,
    mut camera: Query<
        (&mut Transform, &Camera),
        (With<SpatialWorldCamera>, Without<SpatialPlayer>),
    >,
    mut player: Query<(&mut Transform, &mut Sprite), With<SpatialPlayer>>,
    mut tiles: Query<
        (&SpatialTile, &mut Sprite),
        (Without<SpatialWallSide>, Without<SpatialPlayer>),
    >,
    mut wall_sides: Query<
        (&SpatialWallSide, &mut Sprite),
        (Without<SpatialTile>, Without<SpatialPlayer>),
    >,
    world_entities: Query<Entity, With<SpatialWorldEntity>>,
) {
    let benchmark_active =
        state.benchmark_mode && navigation.current_screen == Some(ScreenId::BenchmarkLab);
    if navigation.current_screen != Some(ScreenId::SpatialExploration) && !benchmark_active {
        for entity in &world_entities {
            commands.entity(entity).despawn();
        }
        return;
    }
    if benchmark_active {
        return;
    }
    if runtime_state.is_paused() || state.route_transit.is_some() {
        return;
    }
    let Some(area_id) = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone())
    else {
        return;
    };
    let player_frame = state.player_animation.advance(time.delta_secs());
    if state.connector_traversal.is_none() {
        if let Some(origin) = state.local_spatial_origin {
            state.physics_global_position = global_position_from_local_area(origin, state.position);
        }
    }
    rebase_spatial_presentation(&mut state);
    let target = {
        let SpatialExplorationState {
            maps,
            position,
            surface,
            surface_sampler,
            physics_global_position,
            presentation_origin,
            connector_presentation_offset,
            ..
        } = &mut *state;
        let Some(map) = maps.get(&area_id) else {
            return;
        };
        let global_player = (*physics_global_position).or_else(|| {
            match (surface.as_ref(), surface_sampler.as_mut()) {
                (Some(surface), Some(sampler)) => {
                    global_surface_position_at_local_position_unbounded(surface, sampler, *position)
                }
                _ => None,
            }
        });
        global_player
            .zip(*presentation_origin)
            .and_then(|(global, origin)| {
                project_global_surface_position(global, origin)
                    .map(|position| position + *connector_presentation_offset)
            })
            .unwrap_or_else(|| {
                map_to_world_on_global_surface(
                    *position,
                    map,
                    surface.as_ref(),
                    surface_sampler.as_mut(),
                )
            })
    };
    let Some(map) = state.maps.get(&area_id) else {
        return;
    };
    let position = session_position(&state);
    for (tile, mut sprite) in &mut tiles {
        let terrain = map.terrain_at(tile.0).unwrap_or(Terrain::Wall);
        let discovered = map.is_tile_discovered(tile.0);
        let geology_atlas_index = state
            .geology
            .and_then(|(material, _)| underground_geology_tile_index(terrain, material));
        let using_geology_art = if let (Some(index), Some(image), Some(layout)) = (
            geology_atlas_index,
            assets.geology_tile_image.as_ref(),
            assets.geology_tile_layout.as_ref(),
        ) {
            if sprite.image != *image {
                sprite.image = image.clone();
            }
            let atlas_matches = sprite
                .texture_atlas
                .as_ref()
                .is_some_and(|atlas| atlas.layout == *layout && atlas.index == index);
            if !atlas_matches {
                sprite.texture_atlas = Some(TextureAtlas {
                    layout: layout.clone(),
                    index,
                });
            }
            true
        } else {
            let image_index = if state.geology.is_some() {
                underground_terrain_image_index(terrain)
            } else {
                terrain_image_index(terrain)
            };
            let Some(desired) = assets.tile_images[image_index].clone() else {
                continue;
            };
            if sprite.image != desired {
                sprite.image = desired;
            }
            sprite.texture_atlas = None;
            false
        };
        let surface_sample = surface_sample_at(state.surface.as_ref(), tile.0);
        let biome = surface_sample
            .filter(|sample| sample.water() == SurfaceWaterFeature::Land)
            .map(|sample| sample.biome())
            .or(state.biome);
        sprite.color = match state.geology {
            Some((_material, _)) if using_geology_art => {
                geological_texture_discovery_tint(discovered)
            }
            Some((material, _)) => geological_terrain_tint(terrain, material, discovered),
            None => surface_terrain_tint(terrain, discovered, surface_sample)
                .unwrap_or_else(|| terrain_tint(terrain, discovered, biome)),
        };
    }
    for (side, mut sprite) in &mut wall_sides {
        let discovered = map.is_tile_discovered(side.tile);
        sprite.color = state
            .geology
            .map(|(material, _)| geological_wall_face_tint(material, discovered))
            .unwrap_or_else(|| terrain_tint(Terrain::Wall, discovered, state.biome));
    }
    let camera_rebase_pending = state.camera_rebase_pending;
    for (mut transform, mut sprite) in &mut player {
        let player_sprite_size = if sprite.texture_atlas.is_some() {
            Vec2::new(
                assets.player_animation_config.frame_width() as f32,
                assets.player_animation_config.frame_height() as f32,
            )
        } else {
            Vec2::new(PLAYER_SPRITE_WIDTH, PLAYER_SPRITE_HEIGHT)
        };
        transform.translation.x = target.x;
        transform.translation.y = target.y + player_sprite_size.y * 0.5;
        transform.translation.z = depth_for_position(position) + PLAYER_DEPTH_OFFSET;
        if let Some(atlas) = sprite.texture_atlas.as_mut() {
            atlas.index = player_frame;
        }
    }
    for (mut transform, camera_component) in &mut camera {
        let viewport = camera_component
            .logical_viewport_size()
            .unwrap_or(Vec2::ZERO);
        let current = transform.translation.truncate();
        let camera_position = if camera_rebase_pending {
            target
        } else {
            camera_follow_position(
                target,
                position,
                current,
                viewport,
                map,
                state.surface.is_some() || state.presentation_origin.is_some(),
                time.delta_secs(),
            )
        };
        transform.translation.x = camera_position.x;
        transform.translation.y = camera_position.y;
    }
    if camera_rebase_pending {
        state.camera_rebase_pending = false;
    }
}

type SpatialInteractiveButtonData = (&'static ComputedNode, &'static UiGlobalTransform);
type SpatialInteractiveButtonFilter = Or<(
    With<SpatialControlButton>,
    With<bevy_presentation::UiMenuButton>,
    With<bevy_presentation::ChoiceButton>,
    With<bevy_presentation::UiManualActivation>,
)>;

#[derive(SystemParam)]
struct SpatialRenderScreenParams<'w, 's> {
    lifecycle: Res<'w, LifecycleState>,
    navigation: Res<'w, NavigationState>,
    touches: Res<'w, Touches>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    control_touch: Res<'w, SpatialControlTouchState>,
    interactive_buttons:
        Query<'w, 's, SpatialInteractiveButtonData, SpatialInteractiveButtonFilter>,
    assets: Res<'w, SpatialRenderAssets>,
    celestial_art: Res<'w, CelestialArtAssets>,
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    composition_cache: ResMut<'w, SpatialCharacterCompositionCache>,
    terrain_mesh_cache: ResMut<'w, SurfaceTerrainMeshCache>,
    ground_art_cache: ResMut<'w, ProceduralGroundArtCache>,
    state: ResMut<'w, SpatialExplorationState>,
    roots: Query<'w, 's, (Entity, Option<&'static SpatialSceneRoot>), With<BevyScreenRoot>>,
    joystick_roots: Query<'w, 's, Entity, With<SpatialJoystickRoot>>,
    world_entities: Query<'w, 's, Entity, With<SpatialWorldEntity>>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<SpatialWorldCamera>>,
}

fn render_spatial_screen(mut commands: Commands, params: SpatialRenderScreenParams<'_, '_>) {
    let SpatialRenderScreenParams {
        lifecycle,
        navigation,
        touches,
        window,
        control_touch,
        interactive_buttons,
        assets,
        celestial_art,
        mut images,
        mut meshes,
        mut composition_cache,
        mut terrain_mesh_cache,
        mut ground_art_cache,
        mut state,
        roots,
        joystick_roots,
        world_entities,
        cameras,
    } = params;
    #[cfg(not(target_os = "android"))]
    let _ = &joystick_roots;
    let benchmark_active =
        state.benchmark_mode && navigation.current_screen == Some(ScreenId::BenchmarkLab);
    if (!state.sandbox_mode && !benchmark_active && lifecycle.phase != LifecyclePhase::Complete)
        || (!benchmark_active && navigation.current_screen != Some(ScreenId::SpatialExploration))
    {
        state.surface_chunk_residency.clear();
        if state.surface.is_none() {
            clear_surface_terrain_mesh_cache(&mut terrain_mesh_cache);
        }
        return;
    }
    let camera_view = cameras.iter().find_map(|(camera, transform)| {
        let viewport = camera.logical_viewport_size()?;
        let scale = transform.scale.x.abs().max(transform.scale.y.abs());
        Some((viewport, scale))
    });
    let (surface_modifications, surface_modification_revision) =
        if benchmark_active || state.sandbox_mode {
            (&[][..], 0)
        } else {
            lifecycle
                .session
                .as_ref()
                .map(|session| {
                    (
                        session.state.world.surface_vertex_modifications(),
                        session.state.world.surface_vertex_modification_revision(),
                    )
                })
                .unwrap_or((&[][..], 0))
        };
    if (benchmark_active || !state.sandbox_mode)
        && refresh_surface_chunk_residency(
            &mut state,
            lifecycle.session.as_ref().map(|session| &session.state),
            camera_view,
            surface_modifications,
            surface_modification_revision,
        )
    {
        state.dirty = true;
    }

    let world_time = if state.sandbox_mode || benchmark_active {
        None
    } else {
        lifecycle.session.as_ref().map(|session| {
            (
                session.state.world.day,
                session.state.world.time_points,
                session.state.world.minutes_into_time_point,
            )
        })
    };
    if !state.dirty {
        return;
    }
    // Keep live touch targets mounted until a tap/long-press/drag has finished.
    // Time-driven actor and residency changes can mark the scene dirty while the
    // player is pressing a control; rebuilding here would destroy that target
    // before the completed gesture is routed.
    let scale_factor = window.scale_factor();
    let touch_is_over_control = touches
        .iter()
        .chain(touches.iter_just_released())
        .any(|touch| {
            let position =
                bevy_presentation::physical_touch_position(touch.position(), scale_factor);
            interactive_buttons
                .iter()
                .any(|(computed, transform)| computed.contains_point(*transform, position))
        });
    if navigation.current_screen == Some(ScreenId::SpatialExploration)
        && (control_touch.active.is_some() || touch_is_over_control)
    {
        return;
    }
    composition_cache.profile = SpatialCharacterCompositionProfile::default();
    // Full scene builds use the current time; subsequent clock changes update
    // only the marked sky and atmosphere presentation entities.
    state.last_world_time = world_time;

    for (root, spatial_root) in &roots {
        if benchmark_active && spatial_root.is_none() {
            continue;
        }
        commands.entity(root).despawn();
    }
    for entity in &world_entities {
        commands.entity(entity).despawn();
    }

    rebase_spatial_presentation(&mut state);
    let (map, player_ground_position, player_position) = {
        let SpatialExplorationState {
            benchmark_map,
            session,
            maps,
            position,
            surface,
            surface_sampler,
            physics_global_position,
            presentation_origin,
            connector_presentation_offset,
            ..
        } = &mut *state;
        let map = if benchmark_active {
            benchmark_map.as_ref()
        } else {
            session
                .as_ref()
                .and_then(|session| maps.get(&session.area_id))
        };
        let Some(map) = map else {
            clear_surface_terrain_mesh_cache(&mut terrain_mesh_cache);
            return;
        };
        // Scene construction reads the map throughout the rebuild while also
        // consulting other exploration-state fields. Keep that long-lived
        // read independent from the mutable resource borrow.
        let map = (*map).clone();
        let player_ground_position = *position;
        let global_player = if benchmark_active {
            None
        } else {
            *physics_global_position
        }
        .or_else(|| match (surface.as_ref(), surface_sampler.as_mut()) {
            (Some(surface), Some(sampler)) => global_surface_position_at_local_position_unbounded(
                surface,
                sampler,
                player_ground_position,
            ),
            _ => None,
        });
        let player_position = global_player
            .zip(*presentation_origin)
            .and_then(|(global, origin)| {
                project_global_surface_position(global, origin)
                    .map(|position| position + *connector_presentation_offset)
            })
            .unwrap_or_else(|| {
                map_to_world_on_global_surface(
                    player_ground_position,
                    &map,
                    surface.as_ref(),
                    surface_sampler.as_mut(),
                )
            });
        (map, player_ground_position, player_position)
    };
    let map = &map;
    let time_points = world_time.map(|(_, points, _)| points);
    let minutes_into_time_point = world_time.map(|(_, _, minutes)| minutes).unwrap_or(0);

    let surface_streaming_enabled = state.surface.is_some();
    if let Some(surface) = state.surface.as_ref() {
        update_surface_terrain_mesh_cache(
            surface,
            &state.surface_chunk_residency,
            &mut terrain_mesh_cache,
            &mut meshes,
        );
        if let Some(origin) = state.presentation_origin {
            for coordinate in state.surface_chunk_residency.active_coordinates() {
                let offset = surface_chunk_presentation_offset(coordinate, origin)
                    .unwrap_or(Vec2::ZERO)
                    + state.connector_presentation_offset;
                if let Some(mesh) = terrain_mesh_cache.backdrop_meshes.get(&coordinate).cloned() {
                    commands.spawn((
                        SpatialWorldEntity,
                        Mesh2d(mesh),
                        MeshMaterial2d(assets.terrain_backdrop_material.clone()),
                        Transform::from_xyz(offset.x, offset.y, GROUND_TERRAIN_DEPTH - 0.02),
                    ));
                }
                if let Some(mesh) = terrain_mesh_cache.water_meshes.get(&coordinate).cloned() {
                    commands.spawn((
                        SpatialWorldEntity,
                        Mesh2d(mesh),
                        MeshMaterial2d(assets.water_material.clone()),
                        Transform::from_xyz(offset.x, offset.y, GROUND_TERRAIN_DEPTH - 0.01),
                    ));
                }
                if let Some(mesh) = terrain_mesh_cache.meshes.get(&coordinate).cloned() {
                    commands.spawn((
                        SpatialWorldEntity,
                        Mesh2d(mesh),
                        MeshMaterial2d(assets.terrain_material.clone()),
                        Transform::from_xyz(offset.x, offset.y, GROUND_TERRAIN_DEPTH - 0.005),
                    ));
                }
            }
        }
    } else {
        clear_surface_terrain_mesh_cache(&mut terrain_mesh_cache);
    }
    let underground_material = state.geology.map(|(material, _)| material);
    let mut surface_details_spawned = 0;
    let mut geological_details_spawned = 0;
    for y in 0..map.height {
        for x in 0..map.width {
            let position = GridPosition { x, y };
            if !surface_tile_is_active(&state, position, surface_streaming_enabled) {
                continue;
            }
            let terrain = map.terrain_at(position).unwrap_or(Terrain::Wall);
            let discovered = map.is_tile_discovered(position);
            let tile_center = Vec2::new(f32::from(x) + 0.5, f32::from(y) + 0.5);
            let surface_sample = surface_sample_at(state.surface.as_ref(), position);
            let world_position = map_to_world_in_area_frame(
                tile_center,
                map,
                state.surface.as_ref(),
                state.presentation_origin,
                state.local_spatial_origin,
                state.connector_presentation_offset,
            );

            if terrain == Terrain::Wall {
                for (face_index, right_face) in [(0, false), (1, true)] {
                    let Some(image) = assets.wall_face_images[face_index].clone() else {
                        continue;
                    };
                    let mut wall_sprite = Sprite::from_image(image);
                    wall_sprite.custom_size =
                        Some(Vec2::new(TILE_HALF_WIDTH, WALL_HEIGHT + TILE_HALF_HEIGHT));
                    if let Some(material) = underground_material {
                        wall_sprite.color = geological_wall_face_tint(material, discovered);
                    }
                    commands.spawn((
                        SpatialWorldEntity,
                        SpatialWallSide { tile: position },
                        wall_sprite,
                        Transform::from_xyz(
                            world_position.x
                                + if right_face {
                                    TILE_HALF_WIDTH * 0.5
                                } else {
                                    -TILE_HALF_WIDTH * 0.5
                                },
                            world_position.y + TILE_HALF_HEIGHT * 0.5,
                            wall_face_depth(tile_center),
                        ),
                    ));
                }
            }

            let top_offset = if terrain == Terrain::Wall {
                WALL_HEIGHT
            } else {
                0.0
            };
            let top_depth = terrain_depth(terrain, tile_center);
            let image_index = if underground_material.is_some() {
                underground_terrain_image_index(terrain)
            } else {
                terrain_image_index(terrain)
            };
            let generated_ground_image = if underground_material.is_none() {
                surface_sample.and_then(|sample| {
                    let surface = state.surface.as_ref()?;
                    let (x_mm, z_mm) = surface
                        .global_horizontal_position_at_tile_center(position.x, position.y)?;
                    let variant = ground_art_variant(surface.world_seed(), x_mm, z_mm);
                    let kind = match terrain {
                        Terrain::Floor if sample.water() == SurfaceWaterFeature::Land => 0,
                        Terrain::Sand if sample.water() == SurfaceWaterFeature::Land => 1,
                        Terrain::Water => match sample.water() {
                            SurfaceWaterFeature::Ocean => 2,
                            SurfaceWaterFeature::Land | SurfaceWaterFeature::Lake => 3,
                        },
                        _ => return None,
                    };
                    Some(procedural_ground_art_image(
                        &mut images,
                        &mut ground_art_cache,
                        sample.biome(),
                        kind,
                        variant,
                    ))
                })
            } else {
                None
            };
            let image = generated_ground_image
                .clone()
                .or_else(|| assets.tile_images[image_index].clone());
            if let Some(image) = image {
                let mut tile_sprite = Sprite::from_image(image);
                tile_sprite.custom_size =
                    Some(Vec2::new(TILE_HALF_WIDTH * 2.0, TILE_HALF_HEIGHT * 2.0));
                let biome = surface_sample
                    .filter(|sample| sample.water() == SurfaceWaterFeature::Land)
                    .map(|sample| sample.biome())
                    .or(state.biome);
                tile_sprite.color = if generated_ground_image.is_some() {
                    procedural_ground_art_tint(discovered, surface_sample)
                } else {
                    underground_material
                        .map(|material| geological_terrain_tint(terrain, material, discovered))
                        .unwrap_or_else(|| {
                            surface_terrain_tint(terrain, discovered, surface_sample)
                                .unwrap_or_else(|| terrain_tint(terrain, discovered, biome))
                        })
                };
                commands.spawn((
                    SpatialWorldEntity,
                    SpatialTile(position),
                    tile_sprite,
                    Transform::from_xyz(world_position.x, world_position.y + top_offset, top_depth),
                ));
                spawn_surface_details(
                    &mut commands,
                    SurfaceDetailContext {
                        map,
                        position,
                        world_position,
                        terrain,
                        discovered,
                        sample: surface_sample,
                    },
                    &mut surface_details_spawned,
                );
                if let Some((material, anchor)) = state.geology {
                    spawn_geological_details(
                        &mut commands,
                        GeologicalDetailContext {
                            map,
                            position,
                            world_position,
                            terrain,
                            discovered,
                            material,
                            anchor,
                        },
                        &mut geological_details_spawned,
                    );
                }
            }
        }
    }

    if let (Some(traversal), Some(global), Some(origin)) = (
        state.connector_traversal.as_ref(),
        state.physics_global_position,
        state.presentation_origin,
    ) {
        let nearby_segments = crate::spatial_connectors::nearby_path_segments(
            &traversal.path,
            global,
            crate::spatial_connectors::DEFAULT_CONNECTOR_RESIDENCY_RADIUS_MM,
            1_500,
        );
        for (start, end) in nearby_segments {
            let (Some(start), Some(end)) = (
                project_global_surface_position(start, origin),
                project_global_surface_position(end, origin),
            ) else {
                continue;
            };
            let start = start + state.connector_presentation_offset;
            let end = end + state.connector_presentation_offset;
            let delta = end - start;
            let length = delta.length();
            if !length.is_finite() || length < 1.0 {
                continue;
            }
            let midpoint = (start + end) * 0.5;
            let rotation = Quat::from_rotation_z(delta.y.atan2(delta.x));
            let floor =
                Sprite::from_color(Color::srgb(0.22, 0.20, 0.17), Vec2::new(length + 2.0, 28.0));
            commands.spawn((
                SpatialWorldEntity,
                floor,
                Transform::from_xyz(midpoint.x, midpoint.y, GROUND_TERRAIN_DEPTH + 0.18)
                    .with_rotation(rotation),
            ));
            let normal = Vec2::new(-delta.y, delta.x).normalize_or_zero();
            for side in [-1.0_f32, 1.0_f32] {
                let edge_position = midpoint + normal * side * 13.0;
                let edge =
                    Sprite::from_color(Color::srgb(0.38, 0.35, 0.30), Vec2::new(length + 1.0, 3.0));
                commands.spawn((
                    SpatialWorldEntity,
                    edge,
                    Transform::from_xyz(
                        edge_position.x,
                        edge_position.y,
                        GROUND_TERRAIN_DEPTH + 0.22,
                    )
                    .with_rotation(rotation),
                ));
            }
        }
    }

    for prop in &map.props {
        if !surface_tile_is_active(&state, prop.position, surface_streaming_enabled) {
            continue;
        }
        let (image_index, ground_position, sprite_size) = match prop.kind {
            SpatialPropKind::Pillar => (
                0,
                Vec2::new(
                    f32::from(prop.position.x) + 0.5,
                    f32::from(prop.position.y) + 0.5,
                ),
                Vec2::new(32.0, 40.0),
            ),
            SpatialPropKind::Table => (
                1,
                Vec2::new(
                    f32::from(prop.position.x) + 1.0,
                    f32::from(prop.position.y) + 0.5,
                ),
                Vec2::new(72.0, 48.0),
            ),
        };
        let Some(image) = assets.prop_images[image_index].clone() else {
            continue;
        };
        let projected = map_to_world_in_area_frame(
            ground_position,
            map,
            state.surface.as_ref(),
            state.presentation_origin,
            state.local_spatial_origin,
            state.connector_presentation_offset,
        );
        let mut sprite = Sprite::from_image(image);
        sprite.custom_size = Some(sprite_size);
        sprite.color = spatial_prop_tint(prop.kind, map.is_tile_discovered(prop.position));
        commands.spawn((
            SpatialWorldEntity,
            sprite,
            Transform::from_xyz(
                projected.x,
                projected.y + sprite_size.y * 0.5,
                prop_depth(ground_position),
            ),
        ));
    }

    for exit in &map.exits {
        if !surface_tile_is_active(&state, exit.position, surface_streaming_enabled) {
            continue;
        }
        let ferry_landing = exit
            .route_id
            .as_deref()
            .and_then(|route_id| {
                lifecycle
                    .session
                    .as_ref()
                    .and_then(|session| session.state.world.route_by_id(route_id))
            })
            .and_then(|route| route.geography.as_ref())
            .is_some_and(|geography| geography.has_resolved_lake_crossing());
        let exit_grid = Vec2::new(
            f32::from(exit.position.x) + 0.5,
            f32::from(exit.position.y) + 0.5,
        );
        let exit_position = map_to_world_in_area_frame(
            exit_grid,
            map,
            state.surface.as_ref(),
            state.presentation_origin,
            state.local_spatial_origin,
            state.connector_presentation_offset,
        );
        let visual_kind = exit.visual_kind();
        let cave_sprite = match (
            assets.cave_entrance_image.clone(),
            assets.cave_entrance_layout.clone(),
            cave_exit_atlas_index(visual_kind),
        ) {
            (Some(image), Some(layout), Some(index)) => {
                let sprite_size = spatial_player_sprite_size(&assets, false);
                let mut sprite = Sprite::from_atlas_image(image, TextureAtlas { layout, index });
                sprite.custom_size = Some(sprite_size);
                Some((sprite, sprite_size))
            }
            _ => None,
        };
        if let Some((sprite, sprite_size)) = cave_sprite {
            commands.spawn((
                SpatialWorldEntity,
                sprite,
                Transform::from_xyz(
                    exit_position.x,
                    exit_position.y + sprite_size.y * 0.5,
                    depth_for(exit_grid) + PLAYER_DEPTH_OFFSET,
                ),
            ));
        } else if let Some(image) = assets.passage_image.clone() {
            let color = if ferry_landing {
                Color::srgb(0.30, 0.58, 0.68)
            } else {
                match visual_kind {
                    MapExitVisualKind::Frontier => Color::srgb(0.76, 0.70, 0.55),
                    MapExitVisualKind::Trail => Color::srgb(0.70, 0.64, 0.49),
                    MapExitVisualKind::MountainPass => Color::srgb(0.62, 0.59, 0.54),
                    MapExitVisualKind::RiverCrossing => Color::srgb(0.48, 0.66, 0.72),
                    MapExitVisualKind::WaterCrossing => Color::srgb(0.42, 0.58, 0.68),
                    MapExitVisualKind::MixedRoute => Color::srgb(0.67, 0.61, 0.48),
                    MapExitVisualKind::UncertainRoute => Color::srgb(0.60, 0.60, 0.58),
                    MapExitVisualKind::UnclassifiedRoute => Color::WHITE,
                    MapExitVisualKind::AreaPassage => Color::srgb(0.72, 0.68, 0.58),
                    MapExitVisualKind::CaveEntrance => Color::srgb(0.62, 0.48, 0.34),
                    MapExitVisualKind::VerticalShaft => Color::srgb(0.55, 0.58, 0.62),
                    MapExitVisualKind::CavePassage => Color::srgb(0.68, 0.62, 0.50),
                }
            };
            commands.spawn((
                SpatialWorldEntity,
                Sprite {
                    image,
                    color,
                    custom_size: Some(Vec2::new(24.0, 32.0)),
                    ..default()
                },
                Transform::from_xyz(
                    exit_position.x,
                    exit_position.y + 16.0,
                    depth_for(exit_grid) + PLAYER_DEPTH_OFFSET,
                ),
            ));
        }
    }

    for poi in map.points_of_interest.iter().filter(|poi| {
        poi.discovered && surface_tile_is_active(&state, poi.position, surface_streaming_enabled)
    }) {
        let poi_grid = Vec2::new(
            f32::from(poi.position.x) + 0.5,
            f32::from(poi.position.y) + 0.5,
        );
        let poi_position = map_to_world_in_area_frame(
            poi_grid,
            map,
            state.surface.as_ref(),
            state.presentation_origin,
            state.local_spatial_origin,
            state.connector_presentation_offset,
        );
        if let Some(image) = assets.poi_image.clone() {
            let mut sprite = Sprite::from_image(image);
            sprite.custom_size = Some(Vec2::new(24.0, 24.0));
            if poi.interacted {
                sprite.color = Color::srgb(0.62, 0.57, 0.62);
            }
            commands.spawn((
                SpatialWorldEntity,
                sprite,
                Transform::from_xyz(
                    poi_position.x,
                    poi_position.y + PLAYER_SPRITE_HEIGHT * 0.5,
                    depth_for(poi_grid) + PLAYER_DEPTH_OFFSET,
                ),
            ));
        }
    }

    let game = lifecycle.session.as_ref().map(|session| &session.state);
    let content = game.and_then(|game| game.campaign_content.as_ref());
    let character_parts = content
        .map(|content| content.character_parts.as_slice())
        .unwrap_or(&[]);
    let world_seed = game
        .map(|game| {
            game.world
                .generation
                .map(|generation| generation.seed)
                .unwrap_or(game.world.id)
        })
        .unwrap_or_default();

    for placement in &map.interactables {
        let exists = if state.benchmark_mode {
            true
        } else if state.sandbox_mode {
            state
                .sandbox_actor_entities
                .contains(&(placement.entity_id, placement.kind))
        } else {
            game.is_some_and(|game| match placement.kind {
                SpatialEntityKind::Npc => game.npcs.iter().any(|npc| {
                    npc.id == placement.entity_id && npc.location_id == game.character.location_id
                }),
                SpatialEntityKind::Corpse => game.corpses.iter().any(|corpse| {
                    corpse.id == placement.entity_id
                        && corpse.location_id == game.character.location_id
                }),
            })
        };
        if !exists {
            continue;
        }
        let global_position = game.and_then(|game| match placement.kind {
            SpatialEntityKind::Npc => game
                .npcs
                .iter()
                .find(|npc| npc.id == placement.entity_id)
                .and_then(|npc| npc.global_spatial_position),
            SpatialEntityKind::Corpse => game
                .corpses
                .iter()
                .find(|corpse| corpse.id == placement.entity_id)
                .and_then(|corpse| corpse.global_spatial_position),
        });
        if !surface_actor_is_active(
            &state,
            placement.position,
            global_position,
            surface_streaming_enabled,
        ) {
            continue;
        }
        let visual_kind = match placement.kind {
            SpatialEntityKind::Npc => SpatialActorVisualKind::Npc,
            SpatialEntityKind::Corpse => SpatialActorVisualKind::Corpse,
        };
        let animated_image = match placement.kind {
            SpatialEntityKind::Npc => game
                .and_then(|game| game.npcs.iter().find(|npc| npc.id == placement.entity_id))
                .and_then(|npc| {
                    let tags = content
                        .map(|content| content.appearance_tags_for(&npc.name))
                        .unwrap_or(&[]);
                    let layers = generate_character_spatial_layers(
                        character_parts,
                        actor_appearance_seed(world_seed, npc.id),
                        tags,
                        &[],
                    );
                    composed_spatial_character_image(
                        &layers,
                        assets.player_animation_config,
                        &mut images,
                        &mut composition_cache,
                    )
                }),
            SpatialEntityKind::Corpse => game
                .and_then(|game| {
                    game.corpses
                        .iter()
                        .find(|corpse| corpse.id == placement.entity_id)
                })
                .and_then(|corpse| {
                    let layers = resolve_character_spatial_snapshot_layers(
                        character_parts,
                        &corpse.appearance,
                    );
                    composed_spatial_character_image(
                        &layers,
                        assets.player_animation_config,
                        &mut images,
                        &mut composition_cache,
                    )
                }),
        };
        spawn_spatial_actor(
            &mut commands,
            placement.position,
            visual_kind,
            animated_image,
            &assets,
            SpatialActorProjection {
                map,
                surface: state.surface.as_ref(),
                origin: state.presentation_origin,
                local_origin: state.local_spatial_origin,
                presentation_offset: state.connector_presentation_offset,
            },
        );
    }

    for encounter in &map.encounters {
        if !surface_tile_is_active(&state, encounter.position, surface_streaming_enabled) {
            continue;
        }
        let visual_kind = match encounter.status {
            SpatialEncounterStatus::Active => SpatialActorVisualKind::HostileEncounter,
            SpatialEncounterStatus::Defeated => SpatialActorVisualKind::DefeatedEncounter,
        };
        let animated_image = if encounter.status == SpatialEncounterStatus::Active {
            let layers = generate_character_spatial_layers(
                character_parts,
                actor_appearance_seed(world_seed, stable_appearance_actor_id(&encounter.id)),
                &[],
                &[],
            );
            composed_spatial_character_image(
                &layers,
                assets.player_animation_config,
                &mut images,
                &mut composition_cache,
            )
        } else {
            None
        };
        spawn_spatial_actor(
            &mut commands,
            encounter.position,
            visual_kind,
            animated_image,
            &assets,
            SpatialActorProjection {
                map,
                surface: state.surface.as_ref(),
                origin: state.presentation_origin,
                local_origin: state.local_spatial_origin,
                presentation_offset: state.connector_presentation_offset,
            },
        );
    }

    let composed_player_image = game.and_then(|game| {
        let content = game.campaign_content.as_ref()?;
        let condition_names = game
            .character
            .conditions
            .iter()
            .map(|condition| condition.name.clone())
            .collect::<Vec<_>>();
        let part_ids = character_spatial_part_ids(
            &game.character.appearance_parts,
            &game.character.equipped_items,
        );
        let layers =
            resolve_character_spatial_layers(&content.character_parts, &part_ids, &condition_names);
        composed_spatial_character_image(
            &layers,
            assets.player_animation_config,
            &mut images,
            &mut composition_cache,
        )
    });
    let profile = std::mem::take(&mut composition_cache.profile);
    info!(
        "Spatial character composition profile: cache_entries={}/{} cached_rgba_bytes={} (~{:.2} MiB CPU), requests={} requested_layers_total={} requested_layers_max={} hits={} misses={} compositions={} evictions={} failures={} compose_total_us={} compose_max_us={}",
        composition_cache.composed.len(),
        composition_cache.composed.capacity(),
        composition_cache.cached_rgba_bytes,
        composition_cache.cached_rgba_bytes as f64 / 1_048_576.0,
        profile.composition_requests,
        profile.requested_layers_total,
        profile.requested_layers_max,
        profile.cache_hits,
        profile.cache_misses,
        profile.compositions,
        profile.evictions,
        profile.failures,
        profile.composition_time_micros_total,
        profile.composition_time_micros_max,
    );
    let player_animation_image = composed_player_image
        .clone()
        .or_else(|| assets.player_animation_image.clone());
    let player_sprite_size = spatial_player_sprite_size(&assets, composed_player_image.is_some());
    let player_sprite = match (
        player_animation_image,
        assets.player_animation_layout.clone(),
    ) {
        (Some(image), Some(layout)) => {
            let mut sprite = Sprite::from_atlas_image(
                image,
                TextureAtlas {
                    layout,
                    index: state.player_animation.frame_index(),
                },
            );
            sprite.custom_size = Some(player_sprite_size);
            Some(sprite)
        }
        _ => assets.player_image.clone().map(|image| {
            let mut sprite = Sprite::from_image(image);
            sprite.custom_size = Some(Vec2::new(PLAYER_SPRITE_WIDTH, PLAYER_SPRITE_HEIGHT));
            sprite
        }),
    };
    if let Some(sprite) = player_sprite {
        commands.spawn((
            SpatialWorldEntity,
            SpatialPlayer,
            sprite,
            Transform::from_xyz(
                player_position.x,
                player_position.y + player_sprite_size.y * 0.5,
                if state.connector_traversal.is_some() {
                    GROUND_TERRAIN_DEPTH + 0.9
                } else {
                    depth_for_position(player_ground_position) + PLAYER_DEPTH_OFFSET
                },
            ),
        ));
    }

    let root = commands
        .spawn((
            BevyScreenRoot,
            SpatialSceneRoot,
            Node {
                width: percent(100),
                height: percent(100),
                min_width: px(0),
                min_height: px(0),
                padding: UiRect::all(px(SPATIAL_ROOT_PADDING_PX)),
                flex_direction: FlexDirection::Column,
                row_gap: px(SPATIAL_ROOT_GAP_PX),
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .id();
    if benchmark_active {
        commands.entity(root).insert(GlobalZIndex(-1));
    }

    let atmosphere = commands
        .spawn((
            SpatialAtmosphere,
            Node {
                width: percent(100),
                height: percent(100),
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                ..default()
            },
            BackgroundColor(
                time_points
                    .and_then(spatial_environment_tint)
                    .unwrap_or(Color::NONE),
            ),
        ))
        .id();
    // This is deliberately the first UI child: it tints the world sprites
    // while leaving the header, status, and control surfaces above it.
    commands.entity(root).add_child(atmosphere);

    let header_backdrop = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: px(SPATIAL_ROOT_PADDING_PX
                    + SPATIAL_HEADER_HEIGHT_PX
                    + SPATIAL_ROOT_GAP_PX),
                ..default()
            },
            BackgroundColor(bevy_presentation::THEME_BACKGROUND),
        ))
        .id();
    commands.entity(root).add_child(header_backdrop);

    let header = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(SPATIAL_HEADER_HEIGHT_PX),
                min_height: px(SPATIAL_HEADER_HEIGHT_PX),
                max_height: px(SPATIAL_HEADER_HEIGHT_PX),
                padding: UiRect::axes(px(6), px(0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                flex_shrink: 0.0,
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
        ))
        .id();
    commands.entity(root).add_child(header);

    // The first row carries persistent world and character information.
    let header_row = commands
        .spawn(Node {
            width: percent(100),
            height: px(SPATIAL_HEADER_ROW_HEIGHT_PX),
            min_height: px(SPATIAL_HEADER_ROW_HEIGHT_PX),
            max_height: px(SPATIAL_HEADER_ROW_HEIGHT_PX),
            flex_direction: FlexDirection::Row,
            column_gap: px(6),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    commands.entity(header).add_child(header_row);

    let header_context = commands
        .spawn(Node {
            max_width: percent(40),
            min_width: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(2),
            flex_shrink: 1.0,
            overflow: Overflow::clip(),
            ..default()
        })
        .id();
    commands.entity(header_row).add_child(header_context);
    if benchmark_active {
        spawn_label(&mut commands, header_context, "BENCHMARK SCENE");
    } else if let Some(heading) = spatial_header_label(state.sandbox_mode, map.seed) {
        spawn_label(&mut commands, header_context, heading);
    }
    if let Some(time_points) = time_points {
        spawn_spatial_time_indicator(
            &mut commands,
            header_context,
            time_points,
            minutes_into_time_point,
            &celestial_art,
        );
    }

    let vitals = commands
        .spawn((
            Node {
                min_width: px(0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: px(2),
                padding: UiRect::axes(px(6), px(4)),
                border: UiRect::all(px(1)),
                overflow: Overflow::clip(),
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE),
        ))
        .id();
    commands.entity(header_row).add_child(vitals);
    if state.sandbox_mode {
        spawn_compact_label(
            &mut commands,
            vitals,
            format!(
                "SANDBOX | {} x {} | SEED {}",
                map.width, map.height, map.seed
            ),
        );
    } else if let Some(character) = lifecycle
        .session
        .as_ref()
        .map(|session| &session.state.character)
    {
        let identity = commands
            .spawn(Node {
                width: percent(100),
                min_width: px(0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                overflow: Overflow::clip(),
                ..default()
            })
            .id();
        commands.entity(vitals).add_child(identity);
        spawn_header_identity_label(
            &mut commands,
            identity,
            format!("{} / LVL {}", character.name, character.level),
        );
        spawn_compact_label(
            &mut commands,
            identity,
            format_condition_summary(&character.conditions),
        );

        let health = commands
            .spawn(Node {
                width: percent(100),
                min_width: px(0),
                height: px(SPATIAL_HEALTH_GAUGE_HEIGHT_PX),
                min_height: px(SPATIAL_HEALTH_GAUGE_HEIGHT_PX),
                max_height: px(SPATIAL_HEALTH_GAUGE_HEIGHT_PX),
                flex_shrink: 0.0,
                ..default()
            })
            .id();
        commands.entity(vitals).add_child(health);
        bevy_presentation::spawn_health_gauge_with_height(
            &mut commands,
            health,
            character.hp,
            character.max_hp,
            SPATIAL_HEALTH_GAUGE_HEIGHT_PX,
        );
    }

    if !benchmark_active {
        if !state.sandbox_mode {
            // The corner control replaces the old Leave action. Its shared
            // activation handler preserves tap-to-pause and long-press-to-console.
            bevy_presentation::spawn_menu_button(&mut commands, header_row, "menu");
        } else {
            spawn_control(
                &mut commands,
                header_row,
                "Return to Editor",
                SpatialAction::Exit,
                Display::Flex,
            );
        }
    }

    // A short status strip sits under the persistent character/world row.
    let status = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(20),
                min_height: px(20),
                max_height: px(20),
                padding: UiRect::axes(px(8), px(0)),
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(bevy_presentation::THEME_PANEL),
        ))
        .id();
    commands.entity(header).add_child(status);
    let status_text = commands
        .spawn((
            Text::new(
                state
                    .location_notice
                    .as_deref()
                    .or(state.message.as_deref())
                    .unwrap_or("Move carefully. The walls are not all stone."),
            ),
            Node {
                width: percent(100),
                min_width: px(0),
                max_height: px(18),
                overflow: Overflow::clip(),
                ..default()
            },
            TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
            TextFont::from_font_size(FontSize::Rem(0.72)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(status).add_child(status_text);

    // Contextual actions retain their existing lower-right map-footer placement.
    let footer = commands
        .spawn(Node {
            width: percent(100),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::End,
            align_items: AlignItems::End,
            ..default()
        })
        .id();
    commands.entity(root).add_child(footer);

    let interaction_available = !state.sandbox_mode
        && !benchmark_active
        && lifecycle.session.as_ref().is_some_and(|game_session| {
            !available_interactions(map, &game_session.state, session_position(&state)).is_empty()
        });
    let interaction_display = if interaction_available {
        Display::Flex
    } else {
        Display::None
    };
    let investigation_available = !state.sandbox_mode
        && !benchmark_active
        && state
            .session
            .as_ref()
            .and_then(|session| state.maps.get(&session.area_id))
            .zip(lifecycle.session.as_ref())
            .is_some_and(|(map, game_session)| {
                spatial_investigation_available(&game_session.state, Some(map), state.position)
            });
    spawn_control(
        &mut commands,
        footer,
        "Confront",
        SpatialAction::Investigate,
        if investigation_available {
            Display::Flex
        } else {
            Display::None
        },
    );
    spawn_control(
        &mut commands,
        footer,
        "Interact",
        SpatialAction::Interact,
        interaction_display,
    );

    #[cfg(target_os = "android")]
    if !benchmark_active && joystick_roots.is_empty() {
        let joystick_root = commands
            .spawn((
                SpatialJoystickRoot,
                bevy::picking::Pickable::IGNORE,
                GlobalZIndex(5),
                Visibility::Inherited,
                Node {
                    width: percent(100),
                    height: percent(100),
                    min_width: px(0.0),
                    min_height: px(0.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ))
            .id();
        spawn_virtual_joystick(&mut commands, joystick_root);
    }

    if let Some(transit) = state.route_transit.as_ref() {
        if let Some(journey) = transit.journey.as_ref() {
            spawn_route_journey_overlay(&mut commands, root, transit, journey);
        } else {
            spawn_route_transit_overlay(&mut commands, root, transit);
        }
    }
    if let Some(transit) = state.shaft_transit.as_ref() {
        spawn_shaft_transit_overlay(&mut commands, root, transit);
    }
    state.dirty = false;
}

fn spawn_shaft_transit_overlay(commands: &mut Commands, parent: Entity, transit: &ShaftTransit) {
    let elapsed = transit.elapsed_seconds;
    let alpha = if elapsed < SHAFT_FADE_IN_SECONDS {
        (elapsed / SHAFT_FADE_IN_SECONDS).clamp(0.0, 1.0)
    } else if elapsed < SHAFT_FADE_OUT_START_SECONDS {
        1.0
    } else {
        1.0 - ((elapsed - SHAFT_FADE_OUT_START_SECONDS)
            / (SHAFT_TRAVERSAL_DURATION_SECONDS - SHAFT_FADE_OUT_START_SECONDS))
            .clamp(0.0, 1.0)
    };
    let overlay = commands
        .spawn((
            SpatialShaftTransitOverlay,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, alpha)),
            ZIndex(30),
        ))
        .id();
    commands.entity(parent).add_child(overlay);
    let caption = if transit.transitioned {
        "Emerging on the other side..."
    } else if transit.ascending {
        "Climbing out..."
    } else {
        "Climbing down..."
    };
    let label = commands
        .spawn((
            SpatialShaftTransitCaption,
            Text::new(caption),
            TextFont::from_font_size(FontSize::Rem(0.95)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(overlay).add_child(label);
}

fn route_landscape_label(kind: RouteLandscapeKind) -> &'static str {
    match kind {
        RouteLandscapeKind::Water => "Water",
        RouteLandscapeKind::Mountain => "Mountains",
        RouteLandscapeKind::Forest => "Forest",
        RouteLandscapeKind::Valley => "Valley",
        RouteLandscapeKind::Desert => "Desert",
        RouteLandscapeKind::Coast => "Coast",
        RouteLandscapeKind::Tundra => "Tundra",
        RouteLandscapeKind::Grassland => "Open country",
    }
}

fn route_landscape_summary(samples: &[RouteLandscapeSample]) -> String {
    let mut labels = Vec::new();
    for sample in samples {
        let label = route_landscape_label(sample.kind);
        if labels.last().copied() != Some(label) {
            labels.push(label);
        }
        if labels.len() == 5 {
            break;
        }
    }
    if labels.is_empty() {
        "Open country".to_string()
    } else {
        labels.join(" / ")
    }
}

fn route_landscape_color(kind: RouteLandscapeKind) -> Color {
    match kind {
        RouteLandscapeKind::Water => Color::srgb(0.045, 0.19, 0.25),
        RouteLandscapeKind::Mountain => Color::srgb(0.31, 0.33, 0.35),
        RouteLandscapeKind::Forest => Color::srgb(0.08, 0.22, 0.14),
        RouteLandscapeKind::Valley => Color::srgb(0.22, 0.34, 0.20),
        RouteLandscapeKind::Desert => Color::srgb(0.50, 0.37, 0.20),
        RouteLandscapeKind::Coast => Color::srgb(0.42, 0.35, 0.23),
        RouteLandscapeKind::Tundra => Color::srgb(0.43, 0.47, 0.48),
        RouteLandscapeKind::Grassland => Color::srgb(0.29, 0.37, 0.20),
    }
}

fn spawn_route_journey_shape(
    commands: &mut Commands,
    parent: Entity,
    left_percent: f32,
    bottom_px: f32,
    width_percent: f32,
    height_px: f32,
    color: Color,
) {
    let node = Node {
        position_type: PositionType::Absolute,
        left: percent(left_percent),
        bottom: px(bottom_px),
        width: percent(width_percent),
        height: px(height_px),
        ..default()
    };
    let shape = commands.spawn((node, BackgroundColor(color))).id();
    commands.entity(parent).add_child(shape);
}

fn spawn_route_journey_overlay(
    commands: &mut Commands,
    parent: Entity,
    transit: &RouteTransit,
    journey: &RouteJourney,
) {
    let overlay = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(14),
                ..default()
            },
            BackgroundColor(Color::srgba(0.018, 0.025, 0.027, 0.98)),
            ZIndex(20),
        ))
        .id();
    commands.entity(parent).add_child(overlay);

    for (value, font_size, color) in [
        (
            "THE ROAD AHEAD".to_string(),
            1.2,
            bevy_presentation::THEME_TEXT,
        ),
        (
            format!("Toward {}", transit.destination_name),
            0.9,
            bevy_presentation::THEME_MUTED,
        ),
    ] {
        let label = commands
            .spawn((
                Text::new(value),
                TextFont::from_font_size(FontSize::Rem(font_size)),
                TextColor(color),
            ))
            .id();
        commands.entity(overlay).add_child(label);
    }

    let scene = commands
        .spawn((
            Node {
                position_type: PositionType::Relative,
                width: percent(88),
                height: px(184),
                ..default()
            },
            BackgroundColor(Color::srgb(0.055, 0.075, 0.075)),
            BorderColor::all(Color::srgb(0.24, 0.29, 0.27)),
        ))
        .id();
    commands.entity(overlay).add_child(scene);

    spawn_route_journey_shape(
        commands,
        scene,
        0.0,
        142.0,
        100.0,
        1.0,
        Color::srgb(0.17, 0.22, 0.21),
    );
    spawn_route_journey_shape(
        commands,
        scene,
        0.0,
        0.0,
        100.0,
        19.0,
        Color::srgb(0.07, 0.095, 0.085),
    );

    let sample_count = journey.samples.len().max(1);
    let slot_width = 100.0 / sample_count as f32;
    for (index, sample) in journey.samples.iter().enumerate() {
        let left = index as f32 * slot_width;
        let elevation = (sample.elevation_q16.clamp(0, 65_536) as f32 / 65_536.0) * 22.0;
        let base_height = match sample.kind {
            RouteLandscapeKind::Water => 40.0,
            RouteLandscapeKind::Mountain => 96.0,
            RouteLandscapeKind::Forest => 54.0,
            RouteLandscapeKind::Valley => 31.0,
            RouteLandscapeKind::Desert => 39.0,
            RouteLandscapeKind::Coast => 34.0,
            RouteLandscapeKind::Tundra => 48.0,
            RouteLandscapeKind::Grassland => 38.0,
        };
        let height = base_height + elevation;
        spawn_route_journey_shape(
            commands,
            scene,
            left,
            19.0,
            slot_width + 0.25,
            height,
            route_landscape_color(sample.kind),
        );

        match sample.kind {
            RouteLandscapeKind::Mountain => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.12,
                    19.0,
                    slot_width * 0.28,
                    height + 31.0,
                    Color::srgb(0.40, 0.42, 0.43),
                );
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.59,
                    19.0,
                    slot_width * 0.25,
                    height + 13.0,
                    Color::srgb(0.23, 0.25, 0.27),
                );
            }
            RouteLandscapeKind::Forest => {
                let trunk_width = (slot_width * 0.10).max(0.7);
                for tree in 0..2 {
                    let tree_left = left + slot_width * (0.25 + tree as f32 * 0.43);
                    spawn_route_journey_shape(
                        commands,
                        scene,
                        tree_left + slot_width * 0.08,
                        19.0,
                        trunk_width,
                        24.0,
                        Color::srgb(0.23, 0.16, 0.10),
                    );
                    spawn_route_journey_shape(
                        commands,
                        scene,
                        tree_left,
                        40.0,
                        slot_width * 0.28,
                        28.0,
                        Color::srgb(0.10, 0.30, 0.17),
                    );
                }
            }
            RouteLandscapeKind::Valley => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left,
                    19.0,
                    slot_width * 0.30,
                    22.0,
                    Color::srgb(0.34, 0.42, 0.24),
                );
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.70,
                    19.0,
                    slot_width * 0.30,
                    22.0,
                    Color::srgb(0.31, 0.40, 0.23),
                );
            }
            RouteLandscapeKind::Water => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left,
                    39.0,
                    slot_width,
                    3.0,
                    Color::srgb(0.17, 0.39, 0.45),
                );
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.20,
                    53.0,
                    slot_width * 0.55,
                    2.0,
                    Color::srgb(0.25, 0.48, 0.51),
                );
            }
            RouteLandscapeKind::Desert => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.05,
                    26.0,
                    slot_width * 0.88,
                    18.0,
                    Color::srgb(0.63, 0.48, 0.27),
                );
            }
            RouteLandscapeKind::Coast => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.48,
                    19.0,
                    slot_width * 0.52,
                    18.0,
                    Color::srgb(0.06, 0.20, 0.26),
                );
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.48,
                    37.0,
                    slot_width * 0.52,
                    2.0,
                    Color::srgb(0.18, 0.40, 0.44),
                );
            }
            RouteLandscapeKind::Tundra => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.14,
                    19.0,
                    slot_width * 0.30,
                    30.0,
                    Color::srgb(0.60, 0.64, 0.63),
                );
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.56,
                    19.0,
                    slot_width * 0.31,
                    23.0,
                    Color::srgb(0.51, 0.57, 0.58),
                );
            }
            RouteLandscapeKind::Grassland => {
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.25,
                    19.0,
                    1.2,
                    12.0,
                    Color::srgb(0.43, 0.48, 0.27),
                );
                spawn_route_journey_shape(
                    commands,
                    scene,
                    left + slot_width * 0.67,
                    19.0,
                    1.0,
                    9.0,
                    Color::srgb(0.43, 0.48, 0.27),
                );
            }
        }
    }

    spawn_route_journey_shape(
        commands,
        scene,
        4.0,
        8.0,
        92.0,
        3.0,
        Color::srgb(0.42, 0.34, 0.22),
    );
    let progress =
        15.0 + (journey.elapsed_seconds / ROUTE_JOURNEY_DURATION_SECONDS).clamp(0.0, 1.0) * 70.0;
    let traveler = commands
        .spawn((
            SpatialTransitMarker(true),
            Node {
                position_type: PositionType::Absolute,
                left: percent(progress),
                bottom: px(2),
                width: px(15),
                height: px(15),
                border_radius: BorderRadius::MAX,
                border: UiRect::all(px(1)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.83, 0.68, 0.42)),
            BorderColor::all(Color::srgb(0.95, 0.84, 0.62)),
        ))
        .id();
    commands.entity(scene).add_child(traveler);

    let summary = commands
        .spawn((
            Text::new(route_landscape_summary(&journey.samples)),
            TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
            TextFont::from_font_size(FontSize::Rem(0.9)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(overlay).add_child(summary);
}

fn spawn_route_transit_overlay(commands: &mut Commands, parent: Entity, transit: &RouteTransit) {
    let Some(crossing) = transit.crossings.get(transit.crossing_index) else {
        return;
    };
    let overlay = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(18),
                ..default()
            },
            BackgroundColor(Color::srgba(0.015, 0.025, 0.045, 0.98)),
            ZIndex(20),
        ))
        .id();
    commands.entity(parent).add_child(overlay);

    let crossing_title = match crossing.kind {
        RouteTransitKind::Ferry => "FERRY CROSSING",
        RouteTransitKind::Ford => "RIVER FORD",
        RouteTransitKind::Bridge => "RIVER BRIDGE",
    };
    let title = commands
        .spawn((
            Text::new(format!(
                "{crossing_title}  {} / {}",
                transit.crossing_index + 1,
                transit.crossings.len()
            )),
            TextFont::from_font_size(FontSize::Rem(1.15)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(overlay).add_child(title);

    let water = commands
        .spawn((
            Node {
                position_type: PositionType::Relative,
                width: percent(86),
                height: px(156),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(match crossing.kind {
                RouteTransitKind::Ferry => Color::srgb(0.055, 0.16, 0.23),
                RouteTransitKind::Ford | RouteTransitKind::Bridge => Color::srgb(0.045, 0.12, 0.15),
            }),
            BorderColor::all(Color::srgb(0.16, 0.30, 0.34)),
        ))
        .id();
    commands.entity(overlay).add_child(water);

    let (shore_a, shore_b) = if crossing.horizontal {
        (
            Node {
                position_type: PositionType::Absolute,
                left: percent(0),
                top: percent(34),
                width: percent(13),
                height: percent(42),
                ..default()
            },
            Node {
                position_type: PositionType::Absolute,
                right: percent(0),
                top: percent(34),
                width: percent(13),
                height: percent(42),
                ..default()
            },
        )
    } else {
        (
            Node {
                position_type: PositionType::Absolute,
                top: percent(0),
                left: percent(34),
                width: percent(32),
                height: percent(18),
                ..default()
            },
            Node {
                position_type: PositionType::Absolute,
                bottom: percent(0),
                left: percent(34),
                width: percent(32),
                height: percent(18),
                ..default()
            },
        )
    };
    for shore in [shore_a, shore_b] {
        let entity = commands
            .spawn((shore, BackgroundColor(Color::srgb(0.42, 0.34, 0.21))))
            .id();
        commands.entity(water).add_child(entity);
    }

    for stripe in 0..3 {
        let stripe = commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(18),
                    top: percent(25.0 + stripe as f32 * 22.0),
                    width: percent(64),
                    height: px(3),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.20, 0.42, 0.49)),
            ))
            .id();
        commands.entity(water).add_child(stripe);
    }

    match crossing.kind {
        RouteTransitKind::Bridge => {
            let bridge = commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: if crossing.horizontal {
                            percent(24)
                        } else {
                            percent(43)
                        },
                        top: if crossing.horizontal {
                            percent(42)
                        } else {
                            percent(18)
                        },
                        width: if crossing.horizontal {
                            percent(52)
                        } else {
                            percent(14)
                        },
                        height: if crossing.horizontal {
                            px(22)
                        } else {
                            percent(64)
                        },
                        border: UiRect::all(px(2)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.34, 0.22, 0.13)),
                    BorderColor::all(Color::srgb(0.68, 0.48, 0.29)),
                ))
                .id();
            commands.entity(water).add_child(bridge);
        }
        RouteTransitKind::Ford => {
            for step in 0..4 {
                let stone = commands
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: if crossing.horizontal {
                                percent(27.0 + step as f32 * 15.0)
                            } else {
                                percent(43)
                            },
                            top: if crossing.horizontal {
                                percent(43)
                            } else {
                                percent(22.0 + step as f32 * 15.0)
                            },
                            width: if crossing.horizontal {
                                percent(9)
                            } else {
                                percent(14)
                            },
                            height: if crossing.horizontal {
                                px(14)
                            } else {
                                percent(9)
                            },
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.43, 0.42, 0.36)),
                    ))
                    .id();
                commands.entity(water).add_child(stone);
            }
        }
        RouteTransitKind::Ferry => {}
    }

    let marker_progress =
        15.0 + (transit.elapsed_seconds / ROUTE_CROSSING_DURATION_SECONDS).clamp(0.0, 1.0) * 70.0;
    let is_ferry = crossing.kind == RouteTransitKind::Ferry;
    let marker = commands
        .spawn((
            SpatialTransitMarker(crossing.horizontal),
            Node {
                position_type: PositionType::Absolute,
                left: if crossing.horizontal {
                    percent(marker_progress)
                } else {
                    percent(42)
                },
                top: if crossing.horizontal {
                    percent(42)
                } else {
                    percent(marker_progress)
                },
                width: px(if is_ferry { 52 } else { 16 }),
                height: px(if is_ferry { 18 } else { 16 }),
                border_radius: BorderRadius::MAX,
                border: UiRect::all(px(1)),
                ..default()
            },
            BackgroundColor(if is_ferry {
                Color::srgb(0.35, 0.22, 0.12)
            } else {
                Color::srgb(0.78, 0.68, 0.43)
            }),
            BorderColor::all(Color::srgb(0.72, 0.57, 0.34)),
        ))
        .id();
    commands.entity(water).add_child(marker);

    let caption = match (crossing.kind, transit.stage) {
        (RouteTransitKind::Ferry, RouteTransitStage::Boarding) => "Boarding at the landing...",
        (RouteTransitKind::Ferry, RouteTransitStage::Crossing) => "Crossing the lake...",
        (RouteTransitKind::Ferry, RouteTransitStage::Landing) => "Approaching the far landing...",
        (RouteTransitKind::Ford, RouteTransitStage::Boarding) => "Approaching the ford...",
        (RouteTransitKind::Ford, RouteTransitStage::Crossing) => "Wading across the river...",
        (RouteTransitKind::Ford, RouteTransitStage::Landing) => "Reaching the far bank...",
        (RouteTransitKind::Bridge, RouteTransitStage::Boarding) => "Approaching the bridge...",
        (RouteTransitKind::Bridge, RouteTransitStage::Crossing) => "Crossing the bridge...",
        (RouteTransitKind::Bridge, RouteTransitStage::Landing) => "Leaving the bridge...",
    };
    let detail = commands
        .spawn((
            Text::new(format!("{caption}\n{}", transit.destination_name)),
            TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
            TextFont::from_font_size(FontSize::Rem(0.95)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(overlay).add_child(detail);
}

#[cfg(target_os = "android")]
fn spawn_virtual_joystick(commands: &mut Commands, parent: Entity) {
    let base = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(JOYSTICK_MARGIN_PX),
                bottom: px(JOYSTICK_MARGIN_PX),
                width: px(JOYSTICK_RADIUS_PX * 2.0),
                height: px(JOYSTICK_RADIUS_PX * 2.0),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::MAX,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.07, 0.07, 0.07, 0.70)),
            BorderColor::all(bevy_presentation::THEME_BORDER),
        ))
        .id();
    commands.entity(parent).add_child(base);

    let thumb = commands
        .spawn((
            SpatialJoystickThumb,
            Node {
                position_type: PositionType::Absolute,
                left: px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX),
                top: px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX),
                width: px(JOYSTICK_THUMB_RADIUS_PX * 2.0),
                height: px(JOYSTICK_THUMB_RADIUS_PX * 2.0),
                border_radius: BorderRadius::MAX,
                border: UiRect::all(px(2)),
                ..default()
            },
            BackgroundColor(bevy_presentation::THEME_ACCENT),
            BorderColor::all(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(base).add_child(thumb);
}

#[cfg(target_os = "android")]
#[allow(clippy::too_many_arguments)] // Bevy requires separate touch, navigation, joystick, and UI queries.
fn update_virtual_joystick(
    touches: Res<Touches>,
    window: Single<&Window, With<PrimaryWindow>>,
    navigation: Res<NavigationState>,
    spatial: Res<SpatialExplorationState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    mut joystick: ResMut<SpatialJoystickState>,
    mut roots: Query<&mut Visibility, With<SpatialJoystickRoot>>,
    mut thumbs: Query<&mut Node, With<SpatialJoystickThumb>>,
) {
    let center = Vec2::new(
        JOYSTICK_MARGIN_PX + JOYSTICK_RADIUS_PX,
        window.height() - JOYSTICK_MARGIN_PX - JOYSTICK_RADIUS_PX,
    );
    let controls_visible = navigation.current_screen == Some(ScreenId::SpatialExploration)
        && spatial.interaction_wheel.is_none()
        && !runtime_state.is_paused();
    for mut visibility in &mut roots {
        *visibility = if controls_visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    if !controls_visible {
        joystick.active_touch = None;
        joystick.direction = Vec2::ZERO;
        for mut node in &mut thumbs {
            node.left = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX);
            node.top = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX);
        }
        return;
    }

    if joystick.active_touch.is_none() {
        joystick.active_touch = touches
            .iter_just_pressed()
            .find(|touch| touch.position().distance(center) <= JOYSTICK_RADIUS_PX)
            .map(|touch| touch.id());
    }

    let Some(active_touch) = joystick.active_touch else {
        joystick.direction = Vec2::ZERO;
        for mut node in &mut thumbs {
            node.left = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX);
            node.top = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX);
        }
        return;
    };

    if let Some(touch) = touches.iter().find(|touch| touch.id() == active_touch) {
        let offset = touch.position() - center;
        joystick.direction = virtual_joystick_direction(offset);
        let thumb_offset = offset.clamp_length_max(JOYSTICK_THUMB_TRAVEL_PX);
        for mut node in &mut thumbs {
            node.left = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX + thumb_offset.x);
            node.top = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX + thumb_offset.y);
        }
    } else if touches
        .iter_just_released()
        .any(|touch| touch.id() == active_touch)
        || touches.just_canceled(active_touch)
    {
        // Only a confirmed release/cancel ends joystick ownership. A missing
        // sample from Touches::iter() is transient on some Android input frames
        // and must not cancel a continuous hold.
        joystick.active_touch = None;
        joystick.direction = Vec2::ZERO;
        for mut node in &mut thumbs {
            node.left = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX);
            node.top = px(JOYSTICK_RADIUS_PX - JOYSTICK_THUMB_RADIUS_PX);
        }
    }
}

#[cfg(target_os = "android")]
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy needs the active screen, touch, and UI target state together.
fn spatial_control_touch_input(
    mut commands: Commands,
    touches: Res<Touches>,
    window: Single<&Window, With<PrimaryWindow>>,
    navigation: Res<NavigationState>,
    spatial: Res<SpatialExplorationState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    gameplay: Res<crate::bevy_gameplay::GameplayMenuState>,
    mut touch_state: ResMut<SpatialControlTouchState>,
    mut world_map_viewport: ResMut<crate::bevy_world_map_viewport::WorldMapViewportState>,
    mut activations: MessageWriter<UiButtonActivation>,
    controls: Query<
        (Entity, &ComputedNode, &UiGlobalTransform, &SpatialAction),
        With<SpatialControlButton>,
    >,
    choice_buttons: Query<
        (Entity, &ComputedNode, &UiGlobalTransform),
        With<bevy_presentation::ChoiceButton>,
    >,
    world_map_buttons: Query<(
        Entity,
        &ComputedNode,
        &UiGlobalTransform,
        &crate::bevy_world_map_viewport::WorldMapViewControl,
    )>,
) {
    let pause_menu_active = runtime_state.is_paused()
        && gameplay.screen == crate::bevy_gameplay::GameplayMenuScreen::Pause;
    let world_map_active = runtime_state.is_paused()
        && gameplay.screen == crate::bevy_gameplay::GameplayMenuScreen::WorldMap;
    if navigation.current_screen != Some(ScreenId::SpatialExploration)
        || (runtime_state.is_paused() && !pause_menu_active && !world_map_active)
    {
        if let Some(active) = touch_state.active.take() {
            commands.entity(active.button).remove::<Pressed>();
        }
        return;
    }
    let interaction_wheel_open = spatial.interaction_wheel.is_some();
    let control_is_active = |action: SpatialAction| {
        matches!(
            (interaction_wheel_open, action),
            (
                false,
                SpatialAction::Interact | SpatialAction::Investigate | SpatialAction::Exit
            ) | (
                true,
                SpatialAction::SelectInteraction(_) | SpatialAction::CloseWheel
            )
        )
    };

    if touch_state.active.is_none() {
        for touch in touches.iter_just_pressed() {
            let physical_position =
                bevy_presentation::physical_touch_position(touch.position(), window.scale_factor());
            let target = if pause_menu_active {
                choice_buttons
                    .iter()
                    .find(|(_, computed, transform)| {
                        computed.contains_point((**transform).into(), physical_position)
                    })
                    .map(|(button, _, _)| (button, true, false))
            } else if world_map_active {
                world_map_buttons
                    .iter()
                    .find(|(_, computed, transform, _)| {
                        computed.contains_point((**transform).into(), physical_position)
                    })
                    .map(|(button, _, _, _)| (button, false, true))
            } else {
                controls
                    .iter()
                    .find(|(_, computed, transform, action)| {
                        control_is_active(**action)
                            && computed.contains_point((**transform).into(), physical_position)
                    })
                    .map(|(button, _, _, _)| (button, false, false))
            };
            if let Some((button, choice_button, world_map_button)) = target {
                touch_state.active = Some(ActiveSpatialControlTouch {
                    id: touch.id(),
                    button,
                    start: touch.position(),
                    dragging: false,
                    choice_button,
                    world_map_button,
                });
                commands.entity(button).insert(Pressed);
                break;
            }
        }
    }

    let Some(mut active) = touch_state.active else {
        return;
    };
    let target_exists = if active.choice_button {
        choice_buttons.get(active.button).is_ok()
    } else if active.world_map_button {
        world_map_buttons.get(active.button).is_ok()
    } else {
        controls.get(active.button).is_ok()
    };
    if let Some(touch) = touches.iter().find(|touch| touch.id() == active.id) {
        if !active.dragging && touch.position().distance(active.start) > 12.0 {
            active.dragging = true;
            commands.entity(active.button).remove::<Pressed>();
        }
        touch_state.active = Some(active);
        return;
    }

    if let Some(released) = touches
        .iter_just_released()
        .find(|touch| touch.id() == active.id)
    {
        touch_state.active = None;
        commands.entity(active.button).remove::<Pressed>();
        if !active.dragging {
            let physical_position = bevy_presentation::physical_touch_position(
                released.position(),
                window.scale_factor(),
            );
            if active.world_map_button {
                if let Ok((_, computed, transform, control)) = world_map_buttons.get(active.button)
                {
                    if computed.contains_point((**transform).into(), physical_position) {
                        world_map_viewport.activate_control(control);
                    }
                }
            } else {
                let still_over_button = if active.choice_button {
                    choice_buttons
                        .get(active.button)
                        .is_ok_and(|(_, computed, transform)| {
                            computed.contains_point((**transform).into(), physical_position)
                        })
                } else {
                    controls
                        .get(active.button)
                        .is_ok_and(|(_, computed, transform, action)| {
                            control_is_active(*action)
                                && computed.contains_point((**transform).into(), physical_position)
                        })
                };
                if still_over_button {
                    activations.write(UiButtonActivation(active.button));
                }
            }
        }
    } else if touches.just_canceled(active.id) || !target_exists {
        touch_state.active = None;
        commands.entity(active.button).remove::<Pressed>();
    }
}

#[cfg(any(target_os = "android", test))]
fn virtual_joystick_direction(screen_offset: Vec2) -> Vec2 {
    let normalized_distance = (screen_offset.length() / JOYSTICK_RADIUS_PX).clamp(0.0, 1.0);
    if normalized_distance <= JOYSTICK_DEAD_ZONE {
        return Vec2::ZERO;
    }

    // Touch coordinates increase downward, but spatial movement treats positive Y as up.
    Vec2::new(screen_offset.x, -screen_offset.y).normalize()
        * ((normalized_distance - JOYSTICK_DEAD_ZONE) / (1.0 - JOYSTICK_DEAD_ZONE))
}

fn spatial_player_screen_position(
    position: Vec2,
    map: &LocalMap,
    surface: Option<&LocalSurfaceMap>,
    global_position: Option<GlobalSpatialPosition>,
    origin: Option<SpatialOrigin>,
    cameras: &Query<(&Camera, &GlobalTransform), With<SpatialWorldCamera>>,
) -> Option<(Vec2, Vec2, Vec2, f32)> {
    let global_position = global_position.or_else(|| {
        surface.and_then(|surface| global_surface_position_at_local_position(surface, position))
    });
    let projected = global_position
        .zip(origin)
        .and_then(|(global, origin)| project_global_surface_position(global, origin))
        .unwrap_or_else(|| map_to_world_on_surface(position, map, surface));
    let player_world = Vec3::new(projected.x, projected.y + PLAYER_SPRITE_HEIGHT * 0.5, 0.0);
    cameras.iter().find_map(|(camera, camera_transform)| {
        let screen_position = camera
            .world_to_viewport(camera_transform, player_world)
            .ok()?;
        let map_viewport = camera.logical_viewport_size()?;
        let target_size = camera.logical_target_size()?;
        let viewport_top = camera.logical_viewport_rect()?.min.y;
        Some((screen_position, map_viewport, target_size, viewport_top))
    })
}

fn interaction_wheel_size(viewport: Vec2) -> f32 {
    (viewport.min_element() - 16.0).clamp(96.0, INTERACTION_WHEEL_SIZE_PX)
}

fn interaction_wheel_root_position(anchor: Vec2, viewport: Vec2, size: f32) -> Vec2 {
    let maximum = Vec2::new(
        (viewport.x - size - 8.0).max(8.0),
        (viewport.y - size - 8.0).max(8.0),
    );
    Vec2::new(
        (anchor.x - size * 0.5).clamp(8.0, maximum.x),
        (anchor.y - size * 0.5).clamp(8.0, maximum.y),
    )
}

fn interaction_wheel_root_position_with_viewport_top(
    anchor: Vec2,
    target_size: Vec2,
    viewport_top: f32,
    size: f32,
) -> Vec2 {
    let map_viewport = Vec2::new(target_size.x, target_size.y - viewport_top);
    let map_anchor = anchor - Vec2::new(0.0, viewport_top);
    interaction_wheel_root_position(map_anchor, map_viewport, size) + Vec2::new(0.0, viewport_top)
}

fn sync_spatial_interaction_wheel(
    mut commands: Commands,
    state: Res<SpatialExplorationState>,
    navigation: Res<NavigationState>,
    spatial_roots: Query<Entity, With<SpatialSceneRoot>>,
    wheel_roots: Query<Entity, With<SpatialInteractionWheelRoot>>,
    cameras: Query<(&Camera, &GlobalTransform), With<SpatialWorldCamera>>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration) {
        for root in &wheel_roots {
            commands.entity(root).despawn();
        }
        return;
    }
    let Some(wheel) = state.interaction_wheel.as_ref() else {
        for root in &wheel_roots {
            commands.entity(root).despawn();
        }
        return;
    };
    if !wheel_roots.is_empty() {
        return;
    }
    let Some(session) = state.session.as_ref() else {
        return;
    };
    let Some(map) = state.maps.get(&session.area_id) else {
        return;
    };
    let Some((anchor, map_viewport, target_size, viewport_top)) = spatial_player_screen_position(
        state.position,
        map,
        state.surface.as_ref(),
        state.physics_global_position,
        state.presentation_origin,
        &cameras,
    ) else {
        return;
    };
    let Some(parent) = spatial_roots.iter().next() else {
        return;
    };
    let size = interaction_wheel_size(map_viewport);
    spawn_interaction_wheel(
        &mut commands,
        parent,
        wheel,
        interaction_wheel_root_position_with_viewport_top(anchor, target_size, viewport_top, size),
        size,
    );
}

fn update_spatial_wheel_anchor(
    state: Res<SpatialExplorationState>,
    cameras: Query<(&Camera, &GlobalTransform), With<SpatialWorldCamera>>,
    mut wheel_roots: Query<&mut Node, With<SpatialInteractionWheelRoot>>,
) {
    if state.interaction_wheel.is_none() {
        return;
    }
    let Some(session) = state.session.as_ref() else {
        return;
    };
    let Some(map) = state.maps.get(&session.area_id) else {
        return;
    };
    let Some((anchor, map_viewport, target_size, viewport_top)) = spatial_player_screen_position(
        state.position,
        map,
        state.surface.as_ref(),
        state.physics_global_position,
        state.presentation_origin,
        &cameras,
    ) else {
        return;
    };
    let size = interaction_wheel_size(map_viewport);
    let root_position =
        interaction_wheel_root_position_with_viewport_top(anchor, target_size, viewport_top, size);
    for mut node in &mut wheel_roots {
        node.left = px(root_position.x);
        node.top = px(root_position.y);
        node.width = px(size);
        node.height = px(size);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct InteractionWheelEntryLayout {
    position: Vec2,
    center_offset: Vec2,
    width: f32,
}

fn interaction_wheel_entry_layout(
    index: usize,
    count: usize,
    wheel_size: f32,
) -> InteractionWheelEntryLayout {
    let scale = wheel_size / INTERACTION_WHEEL_SIZE_PX;
    let (ring_index, ring_count, radius, width, angle_offset) =
        if count <= INTERACTION_WHEEL_OUTER_RING_ENTRIES {
            let button_width = if count <= 4 {
                104.0
            } else if count <= 6 {
                92.0
            } else {
                78.0
            };
            let scaled_width = (button_width * scale).max(48.0);
            let radius = (102.0 * scale).min(wheel_size * 0.5 - scaled_width * 0.5 - 8.0);
            (index, count, radius, scaled_width, 0.0)
        } else if index < INTERACTION_WHEEL_OUTER_RING_ENTRIES {
            (
                index,
                INTERACTION_WHEEL_OUTER_RING_ENTRIES,
                INTERACTION_WHEEL_OUTER_RING_RADIUS_PX * scale,
                (58.0 * scale).max(48.0),
                0.0,
            )
        } else {
            let inner_count = count - INTERACTION_WHEEL_OUTER_RING_ENTRIES;
            (
                index - INTERACTION_WHEEL_OUTER_RING_ENTRIES,
                inner_count,
                INTERACTION_WHEEL_INNER_RING_RADIUS_PX * scale,
                (48.0 * scale).max(44.0),
                std::f32::consts::FRAC_PI_8,
            )
        };

    let angle = -std::f32::consts::FRAC_PI_2
        + angle_offset
        + std::f32::consts::TAU * ring_index as f32 / ring_count as f32;
    let offset = Vec2::new(angle.cos(), angle.sin()) * radius;
    let height = INTERACTION_WHEEL_BUTTON_HEIGHT_PX;
    let center = Vec2::splat(wheel_size * 0.5);
    let position = center + offset - Vec2::new(width * 0.5, height * 0.5);
    InteractionWheelEntryLayout {
        position,
        center_offset: Vec2::new(offset.x, -offset.y),
        width,
    }
}

fn interaction_wheel_index_for_direction(count: usize, direction: Vec2) -> Option<usize> {
    if count == 0 || direction.length_squared() <= f32::EPSILON {
        return None;
    }
    let direction = direction.normalize();
    (0..count).max_by(|left, right| {
        let left_score = interaction_wheel_entry_layout(*left, count, INTERACTION_WHEEL_SIZE_PX)
            .center_offset
            .normalize_or_zero()
            .dot(direction);
        let right_score = interaction_wheel_entry_layout(*right, count, INTERACTION_WHEEL_SIZE_PX)
            .center_offset
            .normalize_or_zero()
            .dot(direction);
        left_score.total_cmp(&right_score)
    })
}

fn interaction_wheel_entry_scale(selected: bool, elapsed: f32) -> f32 {
    if !selected {
        return 1.0;
    }
    let progress = (elapsed / INTERACTION_WHEEL_SELECTION_ANIMATION_SECONDS).clamp(0.0, 1.0);
    1.0 + 0.09 * (std::f32::consts::PI * progress).sin()
}

fn spawn_interaction_wheel(
    commands: &mut Commands,
    parent: Entity,
    wheel: &SpatialInteractionWheel,
    position: Vec2,
    size: f32,
) {
    let scale = size / INTERACTION_WHEEL_SIZE_PX;
    let root = commands
        .spawn((
            SpatialInteractionWheelRoot,
            Node {
                position_type: PositionType::Absolute,
                left: px(position.x),
                top: px(position.y),
                width: px(size),
                height: px(size),
                ..default()
            },
            UiTransform::from_scale(Vec2::splat(interaction_wheel_scale(wheel))),
            BackgroundColor(Color::NONE),
        ))
        .id();
    commands.entity(parent).add_child(root);

    let ring_size = 224.0 * scale;
    let ring = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px((size - ring_size) * 0.5),
                top: px((size - ring_size) * 0.5),
                width: px(ring_size),
                height: px(ring_size),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(Color::srgba(0.035, 0.035, 0.04, 0.88)),
        ))
        .id();
    commands.entity(root).add_child(ring);

    let count = wheel.entries.len();
    for (index, interaction) in wheel.entries.iter().enumerate() {
        let layout = interaction_wheel_entry_layout(index, count, size);
        spawn_interaction_wheel_entry(
            commands,
            root,
            index,
            &interaction.label,
            layout.position,
            layout.width,
            wheel.selected == index,
            wheel.selection_elapsed,
        );
    }
    spawn_interaction_wheel_close_button(commands, root, size);
}

#[allow(clippy::too_many_arguments)]
fn spawn_interaction_wheel_entry(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    label: &str,
    position: Vec2,
    width: f32,
    selected: bool,
    selection_elapsed: f32,
) {
    let button = commands
        .spawn((
            Button,
            Hovered::default(),
            bevy_presentation::UiTouchTargetShape::MinimumBounds {
                width: width.max(48.0) as u16,
                height: INTERACTION_WHEEL_BUTTON_HEIGHT_PX as u16,
            },
            SpatialControlButton,
            SpatialWheelEntry(index),
            SpatialAction::SelectInteraction(index),
            UiTransform::from_scale(Vec2::splat(interaction_wheel_entry_scale(
                selected,
                selection_elapsed,
            ))),
            Node {
                position_type: PositionType::Absolute,
                left: px(position.x),
                top: px(position.y),
                width: px(width),
                height: px(INTERACTION_WHEEL_BUTTON_HEIGHT_PX),
                padding: UiRect::axes(px(4), px(4)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(5)),
                ..default()
            },
            BorderColor::all(if selected {
                bevy_presentation::THEME_ACCENT
            } else {
                bevy_presentation::THEME_BORDER
            }),
            BackgroundColor(if selected {
                bevy_presentation::THEME_SELECTED
            } else {
                bevy_presentation::THEME_SURFACE_STRONG
            }),
        ))
        .id();
    #[cfg(target_os = "android")]
    commands
        .entity(button)
        .insert(bevy_presentation::UiManualActivation);
    let font_size = if width < 56.0 {
        0.56
    } else if width < 70.0 {
        0.62
    } else if width < 90.0 {
        0.68
    } else {
        0.78
    };
    let text = commands
        .spawn((
            Text::new(label.to_string()),
            Node {
                width: percent(100),
                ..default()
            },
            TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
            TextFont::from_font_size(FontSize::Rem(font_size)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(button).add_child(text);
    commands.entity(parent).add_child(button);
}

fn spawn_interaction_wheel_close_button(commands: &mut Commands, parent: Entity, size: f32) {
    let close_size = 44.0 * (size / INTERACTION_WHEEL_SIZE_PX);
    let close = commands
        .spawn((
            Button,
            Hovered::default(),
            bevy_presentation::UiTouchTargetShape::MinimumBounds {
                width: 44,
                height: 44,
            },
            SpatialControlButton,
            SpatialAction::CloseWheel,
            Node {
                position_type: PositionType::Absolute,
                left: px((size - close_size) * 0.5),
                top: px((size - close_size) * 0.5),
                width: px(close_size),
                height: px(close_size),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
        ))
        .id();
    #[cfg(target_os = "android")]
    commands
        .entity(close)
        .insert(bevy_presentation::UiManualActivation);
    let label = commands
        .spawn((
            Text::new("X"),
            TextFont::from_font_size(FontSize::Rem(0.9)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(close).add_child(label);
    commands.entity(parent).add_child(close);
}

fn interaction_wheel_scale(wheel: &SpatialInteractionWheel) -> f32 {
    let progress = (wheel.elapsed / INTERACTION_WHEEL_ANIMATION_SECONDS).clamp(0.0, 1.0);
    let eased = progress * progress * (3.0 - 2.0 * progress);
    match wheel.phase {
        InteractionWheelPhase::Opening => 0.78 + 0.22 * eased,
        InteractionWheelPhase::Open => 1.0,
        InteractionWheelPhase::Closing => 1.0 - 0.22 * eased,
    }
}

fn spawn_control(
    commands: &mut Commands,
    parent: Entity,
    label: impl Into<String>,
    action: SpatialAction,
    display: Display,
) -> Entity {
    let mut entity = commands.spawn((
        Button,
        Hovered::default(),
        bevy_presentation::UiTouchTargetShape::MinimumBounds {
            width: 52,
            height: 48,
        },
        SpatialControlButton,
        action,
        Node {
            display,
            min_width: px(52),
            min_height: px(48),
            padding: UiRect::axes(px(10), px(6)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(px(1)),
            ..default()
        },
        BorderColor::all(bevy_presentation::THEME_BORDER),
        BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
    ));
    #[cfg(target_os = "android")]
    entity.insert(bevy_presentation::UiManualActivation);
    if matches!(action, SpatialAction::Interact) {
        entity.insert(SpatialInteractionPrompt);
    }
    let entity = entity.id();
    let text = commands
        .spawn((
            Text::new(label.into()),
            TextFont::from_font_size(FontSize::Rem(0.9)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    if matches!(action, SpatialAction::Interact) {
        commands.entity(text).insert(SpatialPromptLabel);
    }
    commands.entity(entity).add_child(text);
    commands.entity(parent).add_child(entity);
    entity
}

fn spawn_label(commands: &mut Commands, parent: Entity, label: impl Into<String>) {
    let label = commands
        .spawn((
            Text::new(label.into()),
            TextFont::from_font_size(FontSize::Rem(0.9)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(parent).add_child(label);
}

fn spawn_compact_label(commands: &mut Commands, parent: Entity, label: impl Into<String>) {
    let label = commands
        .spawn((
            Text::new(label.into()),
            TextFont::from_font_size(FontSize::Rem(0.648)),
            TextColor(bevy_presentation::THEME_MUTED),
            Node {
                width: percent(100),
                min_width: px(0),
                max_width: percent(100),
                ..default()
            },
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
        ))
        .id();
    commands.entity(parent).add_child(label);
}

fn spawn_header_identity_label(commands: &mut Commands, parent: Entity, label: impl Into<String>) {
    let label = commands
        .spawn((
            Text::new(label.into()),
            Node {
                width: percent(100),
                min_width: px(0),
                max_width: percent(100),
                ..default()
            },
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            TextFont::from_font_size(FontSize::Rem(0.78)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(parent).add_child(label);
}

fn spawn_spatial_time_indicator(
    commands: &mut Commands,
    parent: Entity,
    time_points: u32,
    minutes_into_time_point: u8,
    celestial_art: &CelestialArtAssets,
) {
    let sky = sky_visual_at(time_points, minutes_into_time_point);
    let row = commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(7),
            ..default()
        })
        .id();
    commands.entity(parent).add_child(row);

    let sky_panel = commands
        .spawn((
            SpatialSkyPanel {
                celestial_visual: None,
            },
            Node {
                width: px(88),
                height: px(40),
                min_width: px(88),
                min_height: px(40),
                position_type: PositionType::Relative,
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(sky.background),
        ))
        .id();
    commands.entity(row).add_child(sky_panel);

    let horizon = commands
        .spawn((
            SpatialSkyHorizon,
            Node {
                width: percent(100),
                height: px(7),
                position_type: PositionType::Absolute,
                left: px(0),
                bottom: px(0),
                display: if sky.warm_horizon {
                    Display::Flex
                } else {
                    Display::None
                },
                ..default()
            },
            BackgroundColor(bevy_presentation::THEME_SKY_HORIZON_WARM),
        ))
        .id();
    commands.entity(sky_panel).add_child(horizon);

    let celestial_visual = spawn_celestial_visual(commands, sky_panel, celestial_art, sky);
    commands
        .entity(sky_panel)
        .insert(SpatialSkyPanel { celestial_visual });

    let readout = commands
        .spawn((
            SpatialTimeReadout,
            Text::new(crate::game::time::clock_display(
                time_points,
                minutes_into_time_point,
            )),
            TextFont::from_font_size(FontSize::Rem(0.82)),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(row).add_child(readout);
}

fn spawn_celestial_visual(
    commands: &mut Commands,
    parent: Entity,
    celestial_art: &CelestialArtAssets,
    sky: SkyVisual,
) -> Option<Entity> {
    let image = celestial_art.image.as_ref()?;
    let rect = match sky.celestial {
        CelestialBody::Sun => celestial_art.sun_rect,
        CelestialBody::Moon => celestial_art.moon_rect,
    }?;
    let size = px(18);
    let visual = commands
        .spawn((
            Node {
                width: size,
                height: size,
                min_width: size,
                min_height: size,
                position_type: PositionType::Absolute,
                left: percent(sky.celestial_x),
                top: percent(sky.celestial_y),
                flex_shrink: 0.0,
                ..default()
            },
            ImageNode::new(image.clone()).with_rect(rect),
        ))
        .id();
    commands.entity(parent).add_child(visual);
    Some(visual)
}

// 3 real seconds per in-game minute: 3 minutes/hour, 72 minutes/day,
// 8h24m/week, and 18 days 6 hours per 365-day in-game year.
const REAL_SECONDS_PER_WORLD_MINUTE: f64 = 3.0;
const MAX_SPATIAL_CLOCK_FRAME_DELTA_SECONDS: f64 = 5.0;

#[allow(clippy::too_many_arguments)]
fn should_advance_spatial_clock(
    current_screen: Option<ScreenId>,
    lifecycle_complete: bool,
    has_session: bool,
    sandbox_mode: bool,
    paused: bool,
    gameplay_menu_open: bool,
    route_transit: bool,
    shaft_transit: bool,
    interaction_wheel_open: bool,
    overlay_open: bool,
) -> bool {
    current_screen == Some(ScreenId::SpatialExploration)
        && lifecycle_complete
        && has_session
        && !sandbox_mode
        && !paused
        && !gameplay_menu_open
        && !route_transit
        && !shaft_transit
        && !interaction_wheel_open
        && !overlay_open
}

fn advance_spatial_clock(
    spatial: &mut SpatialExplorationState,
    game: &mut GameState,
    delta_seconds: f64,
) {
    let elapsed = if delta_seconds.is_finite() {
        delta_seconds.clamp(0.0, MAX_SPATIAL_CLOCK_FRAME_DELTA_SECONDS)
    } else {
        0.0
    };
    spatial.clock_elapsed_seconds += elapsed;
    let elapsed_minutes =
        (spatial.clock_elapsed_seconds / REAL_SECONDS_PER_WORLD_MINUTE).floor() as u32;
    if elapsed_minutes == 0 {
        return;
    }
    spatial.clock_elapsed_seconds -= f64::from(elapsed_minutes) * REAL_SECONDS_PER_WORLD_MINUTE;
    let previous_world_minute = crate::game::interactions::absolute_world_minute(&game.world);
    crate::game::state_effects::advance_world_minutes(game, elapsed_minutes);
    let current_world_minute = crate::game::interactions::absolute_world_minute(&game.world);

    let active_area = spatial
        .session
        .as_ref()
        .map(|session| (session.location_id.clone(), session.area_id.clone()));
    let active_area_id = spatial
        .session
        .as_ref()
        .map(|session| session.area_id.clone());
    let mut active_actor_placements_changed = false;
    for (area_id, runtime_map) in &mut spatial.maps {
        if let Some(saved_area) = game.world.spatial_area_by_id(area_id) {
            if active_area_id.as_deref() == Some(area_id.as_str())
                && runtime_map.interactables != saved_area.geometry.interactables
            {
                active_actor_placements_changed = true;
            }
            runtime_map.interactables = saved_area.geometry.interactables.clone();
        }
    }
    let mut affected_area_ids = Vec::new();
    if let Some((_, area_id)) = active_area {
        let player_position = GridPosition {
            x: spatial.position.x.floor().max(0.0) as u16,
            y: spatial.position.y.floor().max(0.0) as u16,
        };
        let changed_area_ids = if let Some(map) = spatial.maps.get_mut(&area_id) {
            if current_world_minute > previous_world_minute {
                for minute in (previous_world_minute + 1)..=current_world_minute {
                    crate::game::interactions::advance_npc_knowledge_exchange(game, map, minute);
                }
            }
            crate::game::encounters::advance_spatial_area_encounters(
                game,
                &area_id,
                map,
                player_position,
            )
        } else {
            Vec::new()
        };
        if changed_area_ids.iter().any(|changed| changed == &area_id) {
            if let Some(updated_map) = spatial.maps.get(&area_id).cloned() {
                game.world
                    .upsert_spatial_area_with_id(area_id.clone(), updated_map);
            }
        }
        affected_area_ids.extend(changed_area_ids);
    }

    // Unloaded areas continue low-fidelity encounter movement through authored
    // area passages. The rotating area budget and per-area actor cap remain.
    affected_area_ids.extend(advance_inactive_spatial_areas(
        game,
        active_area_id.as_deref(),
        current_world_minute,
    ));

    affected_area_ids.sort_unstable();
    affected_area_ids.dedup();
    if affected_area_ids
        .iter()
        .any(|area_id| Some(area_id.as_str()) == active_area_id.as_deref())
        || active_actor_placements_changed
    {
        spatial.dirty = true;
    }
    for area_id in affected_area_ids {
        let Some(saved_map) = game
            .world
            .spatial_area_by_id(&area_id)
            .map(|area| area.geometry.clone())
        else {
            continue;
        };
        if let Some(runtime_map) = spatial.maps.get_mut(&area_id) {
            if Some(area_id.as_str()) == active_area_id.as_deref() {
                // Persistent actor ownership is authoritative for arrivals from
                // background travel; encounters retain their separate merge path.
                runtime_map.interactables = saved_map.interactables.clone();
                // The active map remains the live gameplay source. Merge only
                // encounters that arrived from an inactive source area.
                for encounter in saved_map.encounters {
                    if !runtime_map
                        .encounters
                        .iter()
                        .any(|existing| existing.id == encounter.id)
                    {
                        runtime_map.encounters.push(encounter);
                    }
                }
            } else {
                *runtime_map = saved_map;
            }
        }
    }
}

fn advance_inactive_spatial_areas(
    game: &mut GameState,
    active_area_id: Option<&str>,
    world_minute: u64,
) -> Vec<String> {
    let mut area_ids = game
        .world
        .spatial_areas
        .iter()
        .filter(|area| Some(area.id.as_str()) != active_area_id)
        .map(|area| area.id.clone())
        .collect::<Vec<_>>();
    area_ids.sort_unstable();
    if area_ids.is_empty() {
        return Vec::new();
    }

    let count = area_ids
        .len()
        .min(MAX_INACTIVE_SPATIAL_AREAS_PER_WORLD_MINUTE);
    let area_count = u64::try_from(area_ids.len()).unwrap_or(u64::MAX);
    let budget_stride =
        u64::try_from(MAX_INACTIVE_SPATIAL_AREAS_PER_WORLD_MINUTE).unwrap_or(u64::MAX);
    let start =
        usize::try_from((world_minute % area_count).wrapping_mul(budget_stride) % area_count)
            .unwrap_or(0);
    let mut affected_area_ids = Vec::new();
    for offset in 0..count {
        let area_id = area_ids[(start + offset) % area_ids.len()].clone();
        let Some(mut map) = game
            .world
            .spatial_area_by_id(&area_id)
            .map(|area| area.geometry.clone())
        else {
            continue;
        };
        // An unloaded area cannot currently see the player. Retaining the last
        // known area and tile lets a pursuing actor follow only authored passages.
        let absent_player = GridPosition {
            x: u16::MAX,
            y: u16::MAX,
        };
        let changed_area_ids = crate::game::encounters::advance_spatial_area_encounters(
            game,
            &area_id,
            &mut map,
            absent_player,
        );
        if changed_area_ids.iter().any(|changed| changed == &area_id) {
            game.world.upsert_spatial_area_with_id(area_id.clone(), map);
        }
        affected_area_ids.extend(changed_area_ids);
    }
    affected_area_ids.sort_unstable();
    affected_area_ids.dedup();
    affected_area_ids
}

fn advance_spatial_world_clock(
    time: Res<Time>,
    navigation: Res<NavigationState>,
    mut lifecycle: ResMut<LifecycleState>,
    gameplay: Res<crate::bevy_gameplay::GameplayMenuState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    interaction_state: Res<crate::bevy_interactions::BevyInteractionState>,
    mut spatial: ResMut<SpatialExplorationState>,
) {
    if !should_advance_spatial_clock(
        navigation.current_screen,
        lifecycle.phase == LifecyclePhase::Complete,
        lifecycle.session.is_some()
            && spatial
                .session
                .as_ref()
                .is_some_and(|session| spatial.maps.contains_key(&session.area_id)),
        spatial.sandbox_mode,
        runtime_state.is_paused(),
        gameplay.screen != crate::bevy_gameplay::GameplayMenuScreen::Closed,
        spatial.route_transit.is_some(),
        spatial.shaft_transit.is_some(),
        spatial.interaction_wheel.is_some(),
        crate::bevy_interactions::spatial_overlay_open(&interaction_state),
    ) {
        return;
    }
    let Some(session) = lifecycle.session.as_mut() else {
        return;
    };
    advance_spatial_clock(
        &mut spatial,
        &mut session.state,
        f64::from(time.delta_secs()),
    );
}

#[derive(SystemParam)]
struct SpatialTimePresentationQueries<'w, 's> {
    atmosphere: Query<
        'w,
        's,
        &'static mut BackgroundColor,
        (With<SpatialAtmosphere>, Without<SpatialSkyPanel>),
    >,
    sky_panels: Query<
        'w,
        's,
        (
            Entity,
            &'static mut SpatialSkyPanel,
            &'static mut BackgroundColor,
        ),
        Without<SpatialAtmosphere>,
    >,
    horizons: Query<'w, 's, &'static mut Node, With<SpatialSkyHorizon>>,
    readouts: Query<'w, 's, &'static mut Text, With<SpatialTimeReadout>>,
}

fn sync_spatial_time_presentation(
    mut commands: Commands,
    lifecycle: Res<LifecycleState>,
    navigation: Res<NavigationState>,
    celestial_art: Res<CelestialArtAssets>,
    mut state: ResMut<SpatialExplorationState>,
    mut queries: SpatialTimePresentationQueries<'_, '_>,
) {
    if state.sandbox_mode
        || lifecycle.phase != LifecyclePhase::Complete
        || navigation.current_screen != Some(ScreenId::SpatialExploration)
    {
        return;
    }
    let Some(session) = lifecycle.session.as_ref() else {
        return;
    };
    let world_time = Some((
        session.state.world.day,
        session.state.world.time_points,
        session.state.world.minutes_into_time_point,
    ));
    if state.last_world_time == world_time {
        return;
    }
    state.last_world_time = world_time;
    let time_points = session.state.world.time_points;
    let minutes_into_time_point = session.state.world.minutes_into_time_point;
    let sky = sky_visual_at(time_points, minutes_into_time_point);

    let atmosphere_tint = spatial_environment_tint(time_points).unwrap_or(Color::NONE);
    for mut background in &mut queries.atmosphere {
        background.0 = atmosphere_tint;
    }
    for mut node in &mut queries.horizons {
        node.display = if sky.warm_horizon {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut readout in &mut queries.readouts {
        *readout = Text::new(crate::game::time::clock_display(
            time_points,
            minutes_into_time_point,
        ));
    }
    for (panel, mut visual, mut background) in &mut queries.sky_panels {
        background.0 = sky.background;
        if let Some(previous) = visual.celestial_visual.take() {
            commands.entity(previous).despawn();
        }
        visual.celestial_visual = spawn_celestial_visual(&mut commands, panel, &celestial_art, sky);
    }
}

fn format_condition_summary(conditions: &[Condition]) -> String {
    if conditions.is_empty() {
        "Conditions: none".to_string()
    } else {
        let names = conditions
            .iter()
            .map(|condition| condition.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        format!("Conditions: {names}")
    }
}

/// A local encounter is available independently of the legacy global threat flag.
fn spatial_investigation_available(
    game: &GameState,
    map: Option<&LocalMap>,
    position: Vec2,
) -> bool {
    map.is_some_and(|map| {
        discover_available_interactions(map, game, (position.x, position.y))
            .iter()
            .any(|interaction| interaction.action == InteractionActionKind::EngageEncounter)
    })
}

fn refresh_spatial_investigation_control(
    lifecycle: Res<LifecycleState>,
    navigation: Res<NavigationState>,
    mut state: ResMut<SpatialExplorationState>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration) || state.sandbox_mode {
        return;
    }
    let available = state
        .session
        .as_ref()
        .and_then(|session| state.maps.get(&session.area_id))
        .zip(lifecycle.session.as_ref())
        .is_some_and(|(map, session)| {
            spatial_investigation_available(&session.state, Some(map), state.position)
        });
    if state.last_threat_available != Some(available) {
        state.last_threat_available = Some(available);
        state.dirty = true;
    }
}

fn update_spatial_context_prompt(
    state: Res<SpatialExplorationState>,
    navigation: Res<NavigationState>,
    lifecycle: Res<LifecycleState>,
    mut poi_prompts: Query<&mut Node, With<SpatialInteractionPrompt>>,
    mut prompt_labels: Query<&mut Text, With<SpatialPromptLabel>>,
) {
    if state.sandbox_mode
        || lifecycle.phase != LifecyclePhase::Complete
        || navigation.current_screen != Some(ScreenId::SpatialExploration)
    {
        return;
    }
    let current_map = state
        .session
        .as_ref()
        .and_then(|session| state.maps.get(&session.area_id));
    let game = lifecycle.session.as_ref().map(|session| &session.state);
    let interactions = current_map
        .zip(game)
        .map(|(map, game)| available_interactions(map, game, session_position(&state)))
        .unwrap_or_default();
    let interaction_display = if !interactions.is_empty() && state.interaction_wheel.is_none() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut poi_prompts {
        if node.display != interaction_display {
            node.display = interaction_display;
        }
    }
    let label = current_map
        .zip(game)
        .map(|(map, game)| interaction_prompt_label(&interactions, game, map))
        .unwrap_or_else(|| "Interact".to_string());
    for mut text in &mut prompt_labels {
        *text = Text::new(label.clone());
    }
}

#[allow(clippy::type_complexity)] // for controls
fn update_spatial_control_feedback(
    state: Res<SpatialExplorationState>,
    mut controls: Query<
        (
            &Hovered,
            Has<Pressed>,
            Option<&SpatialWheelEntry>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<SpatialControlButton>,
    >,
) {
    for (hovered, pressed, wheel_entry, mut background, mut border) in &mut controls {
        let selected = wheel_entry.is_some_and(|entry| {
            state
                .interaction_wheel
                .as_ref()
                .is_some_and(|wheel| wheel.selected == entry.0)
        });
        background.0 = if selected {
            bevy_presentation::THEME_SELECTED
        } else if pressed {
            bevy_presentation::THEME_PRESSED
        } else if hovered.get() {
            bevy_presentation::THEME_HOVER
        } else {
            bevy_presentation::THEME_SURFACE_STRONG
        };
        *border = BorderColor::all(if selected {
            bevy_presentation::THEME_ACCENT
        } else {
            bevy_presentation::THEME_BORDER
        });
    }
}

fn ground_art_variant(world_seed: u64, x_mm: i64, z_mm: i64) -> u8 {
    (
        ground_art_hash(
            world_seed,
            u64::from_le_bytes(x_mm.to_le_bytes()),
            u64::from_le_bytes(z_mm.to_le_bytes()),
        ) & 7
    ) as u8
}

fn ground_art_hash(seed: u64, x: u64, y: u64) -> u64 {
    let mut value =
        seed ^ x.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ y.wrapping_mul(0xD1B5_4A32_D192_ED03);
    value ^= value >> 30;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn procedural_ground_art_image(
    images: &mut Assets<Image>,
    cache: &mut ProceduralGroundArtCache,
    biome: Biome,
    kind: u8,
    variant: u8,
) -> Handle<Image> {
    let key = GroundArtKey {
        biome,
        kind,
        variant,
    };
    if let Some(image) = cache.images.get(&key) {
        return image.clone();
    }

    const WIDTH: u32 = 48;
    const HEIGHT: u32 = 24;
    let mut pixels = vec![0_u8; WIDTH as usize * HEIGHT as usize * 4];
    let palette = ground_art_palette(biome, kind);
    let seed = ground_art_hash(
        0x5445_5553_4752_4E44,
        biome as u64,
        u64::from(kind) * 8 + u64::from(variant),
    );

    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let nx = (x as f32 + 0.5 - WIDTH as f32 * 0.5) / (WIDTH as f32 * 0.5);
            let ny = (y as f32 + 0.5 - HEIGHT as f32 * 0.5) / (HEIGHT as f32 * 0.5);
            let diamond_distance = nx.abs() + ny.abs();
            if diamond_distance > 1.0 {
                continue;
            }

            let broad = ground_art_hash(seed, u64::from(x / 6), u64::from(y / 4));
            let grain = ground_art_hash(seed ^ 0xA17C_9E31, u64::from(x), u64::from(y));
            let mut color = palette[(broad & 3) as usize];
            let textured_accent = match kind {
                2 | 3 => {
                    let wave = (y + (x / 8) + u32::from(variant) * 2) % 7 == 0;
                    wave && grain % 3 == 0
                }
                1 => {
                    let ripple_y = (broad as u32 % 5) + (x / 12);
                    y % 6 == ripple_y % 6 && grain % 2 == 0
                }
                _ => match biome {
                    Biome::Grassland | Biome::TemperateForest => grain % 17 == 0,
                    Biome::Taiga => grain % 13 == 0 && (x + y) % 3 == 0,
                    Biome::Desert | Biome::Coast => y % 5 == (broad as u32 % 5) && grain % 2 == 0,
                    Biome::Tundra | Biome::Alpine => grain % 11 == 0,
                    Biome::Ocean => grain % 19 == 0,
                },
            };
            if textured_accent {
                color = palette[3];
            }

            let edge_shade = 0.84 + (1.0 - diamond_distance) * 0.12;
            let grain_shade = 0.91 + ((grain >> 8) & 0xFF) as f32 / 255.0 * 0.16;
            let shade = edge_shade * grain_shade;
            let index = (y as usize * WIDTH as usize + x as usize) * 4;
            pixels[index] = (f32::from(color[0]) * shade).clamp(0.0, 255.0) as u8;
            pixels[index + 1] = (f32::from(color[1]) * shade).clamp(0.0, 255.0) as u8;
            pixels[index + 2] = (f32::from(color[2]) * shade).clamp(0.0, 255.0) as u8;
            pixels[index + 3] = 255;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::nearest();
    let handle = images.add(image);
    cache.images.insert(key, handle.clone());
    handle
}

fn ground_art_palette(biome: Biome, kind: u8) -> [[u8; 3]; 4] {
    match kind {
        2 => [[13, 29, 40], [20, 43, 55], [27, 55, 67], [48, 79, 91]],
        3 => [[20, 38, 45], [29, 52, 59], [39, 67, 72], [63, 91, 93]],
        1 => match biome {
            Biome::Desert => [
                [112, 83, 48],
                [139, 105, 61],
                [158, 124, 77],
                [184, 148, 96],
            ],
            _ => [
                [105, 91, 67],
                [128, 110, 79],
                [148, 130, 96],
                [174, 151, 111],
            ],
        },
        _ => match biome {
            Biome::Ocean => [[22, 42, 48], [31, 55, 60], [42, 69, 71], [60, 87, 85]],
            Biome::Coast => [
                [91, 83, 62],
                [111, 100, 72],
                [132, 119, 87],
                [153, 139, 105],
            ],
            Biome::Desert => [
                [105, 82, 50],
                [127, 100, 60],
                [149, 119, 74],
                [168, 139, 91],
            ],
            Biome::Grassland => [[43, 57, 34], [54, 70, 39], [68, 83, 47], [88, 101, 58]],
            Biome::TemperateForest => [[31, 47, 32], [40, 58, 37], [52, 69, 43], [70, 83, 52]],
            Biome::Taiga => [[31, 45, 43], [40, 56, 52], [52, 68, 62], [70, 83, 75]],
            Biome::Tundra => [[75, 84, 78], [91, 98, 88], [108, 112, 100], [128, 129, 115]],
            Biome::Alpine => [[70, 72, 75], [87, 87, 89], [105, 103, 102], [126, 121, 115]],
        },
    }
}

fn procedural_ground_art_tint(discovered: bool, sample: Option<LocalSurfaceSample>) -> Color {
    let Some(sample) = sample else {
        return Color::WHITE;
    };
    let elevation = (sample.elevation_q16() as f32 / 65_536.0).clamp(-1.0, 1.0);
    let ridge = sample.mountain_ridge_strength_q16() as f32 / 65_536.0;
    let shoreline = f32::from(sample.shoreline_strength_q16()) / f32::from(u16::MAX);
    let visibility = if discovered { 1.0 } else { 0.68 };
    let shade = ((0.91 + elevation * 0.055 - ridge * 0.07 + shoreline * 0.025) * visibility)
        .clamp(0.38, 1.0);
    Color::srgb(shade, shade, shade)
}

fn terrain_image_index(terrain: Terrain) -> usize {
    match terrain {
        Terrain::Floor | Terrain::Sand | Terrain::Water | Terrain::Bridge => 0,
        Terrain::Ash => 1,
        Terrain::Rubble | Terrain::Ford => 2,
        Terrain::Wall => 3,
    }
}

fn spatial_environment_tint(time_points: u32) -> Option<Color> {
    match time_points % 12 {
        0 | 9..=11 => Some(Color::srgba(0.025, 0.035, 0.11, 0.24)),
        1 | 2 => Some(Color::srgba(0.42, 0.20, 0.10, 0.10)),
        7 | 8 => Some(Color::srgba(0.42, 0.15, 0.09, 0.13)),
        _ => None,
    }
}

fn terrain_tint(terrain: Terrain, discovered: bool, biome: Option<Biome>) -> Color {
    if terrain == Terrain::Floor {
        if let Some(biome) = biome {
            return match (biome, discovered) {
                (Biome::Ocean, true) => Color::srgb(0.42, 0.62, 0.72),
                (Biome::Ocean, false) => Color::srgb(0.15, 0.25, 0.34),
                (Biome::Coast, true) => Color::srgb(0.76, 0.73, 0.61),
                (Biome::Coast, false) => Color::srgb(0.31, 0.31, 0.26),
                (Biome::Desert, true) => Color::srgb(0.87, 0.72, 0.45),
                (Biome::Desert, false) => Color::srgb(0.36, 0.28, 0.17),
                (Biome::Grassland, true) => Color::srgb(0.65, 0.75, 0.48),
                (Biome::Grassland, false) => Color::srgb(0.22, 0.31, 0.19),
                (Biome::TemperateForest, true) => Color::srgb(0.48, 0.66, 0.43),
                (Biome::TemperateForest, false) => Color::srgb(0.16, 0.26, 0.17),
                (Biome::Taiga, true) => Color::srgb(0.48, 0.64, 0.61),
                (Biome::Taiga, false) => Color::srgb(0.17, 0.27, 0.28),
                (Biome::Tundra, true) => Color::srgb(0.72, 0.77, 0.77),
                (Biome::Tundra, false) => Color::srgb(0.29, 0.33, 0.35),
                (Biome::Alpine, true) => Color::srgb(0.67, 0.70, 0.75),
                (Biome::Alpine, false) => Color::srgb(0.24, 0.27, 0.33),
            };
        }
    }

    match (terrain, discovered) {
        (Terrain::Sand, true) => Color::srgb(0.83, 0.70, 0.47),
        (Terrain::Sand, false) => Color::srgb(0.34, 0.27, 0.18),
        (Terrain::Water, true) => Color::srgb(0.34, 0.57, 0.70),
        (Terrain::Water, false) => Color::srgb(0.10, 0.19, 0.29),
        (Terrain::Ford, true) => Color::srgb(0.67, 0.65, 0.58),
        (Terrain::Ford, false) => Color::srgb(0.29, 0.29, 0.27),
        (Terrain::Bridge, true) => Color::srgb(0.68, 0.49, 0.31),
        (Terrain::Bridge, false) => Color::srgb(0.29, 0.20, 0.13),
        (Terrain::Floor, true) => Color::srgb(0.86, 0.78, 0.64),
        (Terrain::Ash, true) => Color::srgb(0.69, 0.72, 0.75),
        (Terrain::Rubble, true) => Color::srgb(0.78, 0.68, 0.54),
        (Terrain::Wall, true) => Color::srgb(0.64, 0.67, 0.70),
        (Terrain::Floor, false) => Color::srgb(0.31, 0.28, 0.23),
        (Terrain::Ash, false) => Color::srgb(0.25, 0.28, 0.31),
        (Terrain::Rubble, false) => Color::srgb(0.31, 0.26, 0.20),
        (Terrain::Wall, false) => Color::srgb(0.24, 0.26, 0.29),
    }
}

fn local_map_config_for_layout(layout: Option<&str>) -> LocalMapConfig {
    match layout {
        // A chamber is an intentionally compact interior, not an outdoor region.
        Some("shrine_chamber") => LocalMapConfig {
            width: 32,
            height: 24,
        },
        _ => LocalMapConfig::default(),
    }
}

fn world_surface_context(game: &GameState) -> (u64, u32) {
    let generation = game.world.generation;
    let world_seed = game
        .world
        .geography_seed
        .or_else(|| generation.map(|metadata| metadata.seed))
        .unwrap_or(game.world.id);
    let ruleset_version = game.world.geography_ruleset_version.max(
        generation
            .map(|metadata| metadata.geography_ruleset_version)
            .unwrap_or(0),
    );
    (world_seed, ruleset_version)
}

fn world_surface_sampler(game: &GameState) -> GlobalSurfaceSampler {
    let (world_seed, ruleset_version) = world_surface_context(game);
    GlobalSurfaceSampler::new(world_seed, ruleset_version)
}

fn location_surface(
    game: &GameState,
    location_id: EntityId,
    area_id: &str,
    map_config: LocalMapConfig,
) -> Option<LocalSurfaceMap> {
    let geography = game
        .world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)?;
    let (world_seed, ruleset_version) = world_surface_context(game);

    let (offset_x_mm, offset_z_mm) = game
        .world
        .spatial_area_by_id(area_id)
        .map(|area| {
            (
                area.transform.horizontal_offset_x_mm,
                area.transform.horizontal_offset_z_mm,
            )
        })
        .or_else(|| {
            game.world
                .spatial_area_blueprint_by_id(area_id)
                .map(|blueprint| {
                    (
                        blueprint.horizontal_offset_x_mm,
                        blueprint.horizontal_offset_z_mm,
                    )
                })
        })
        .unwrap_or_default();

    LocalSurfaceMap::sample_location_with_offset(
        world_seed,
        ruleset_version,
        geography.anchor,
        map_config.width,
        map_config.height,
        offset_x_mm,
        offset_z_mm,
    )
}

fn generate_prefetched_blueprint_map(
    game: &GameState,
    blueprint: &SpatialAreaBlueprint,
) -> Option<(LocalMap, Option<LocalSurfaceMap>)> {
    let location = game.world.location_by_id(blueprint.owner_location_id)?;
    if blueprint.environment == SpatialEnvironment::Uncalibrated
        || blueprint.width == 0
        || blueprint.height == 0
        || blueprint.tile_size_mm == 0
    {
        return None;
    }
    let map_config = LocalMapConfig {
        width: blueprint.width,
        height: blueprint.height,
    };
    let area_layout_id = blueprint
        .layout_id
        .as_deref()
        .or(location.spatial_layout.as_deref());
    let surface = if blueprint_requires_surface_projection(blueprint) {
        location_surface(game, location.id, &blueprint.id, map_config)
    } else {
        None
    };
    if blueprint.environment == SpatialEnvironment::Surface && surface.is_none() {
        return None;
    }
    let preferred_river_crossings = surface
        .as_ref()
        .map(|surface| route_local_river_crossing_targets(game, location.id, surface))
        .unwrap_or_default();
    let world_seed = game
        .world
        .generation
        .map(|generation| generation.seed)
        .unwrap_or(game.world.id);
    let location_key = format!("location.{}", location.id);
    let generation_key = format!("{location_key}#area:{}", blueprint.local_key);
    let mut map = if let Some(surface) = surface.as_ref() {
        generate_local_map_with_surface_and_crossings(
            world_seed,
            generation_key,
            map_config,
            surface,
            &preferred_river_crossings,
        )
    } else {
        generate_local_map_with_layout(world_seed, generation_key, map_config, area_layout_id)
    };
    map.location_id = location_key;
    if surface.is_some() {
        crate::spatial::apply_local_map_layout(&mut map, area_layout_id);
    }

    if let Some(entry) = blueprint.entry_position {
        if map.contains(entry) && map.is_walkable(entry) {
            map.entry = entry;
        }
    }

    let discoveries = game
        .campaign_content
        .as_ref()
        .and_then(|content| {
            content
                .world
                .locations
                .iter()
                .find(|content_location| content_location.name == location.name)
        })
        .map(|content_location| {
            content_location
                .spatial_discoveries
                .iter()
                .map(|discovery| SpatialDiscoveryDefinition {
                    id: discovery.id.clone(),
                    title: discovery.title.clone(),
                    description: discovery.description.clone(),
                    prerequisites: discovery.requires_evidence.clone(),
                    any_prerequisites: discovery.requires_any_evidence.clone(),
                    conclusion_prerequisites: discovery.requires_conclusions.clone(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if game.world.primary_spatial_area_id(location.id) == blueprint.id {
        apply_authored_spatial_discoveries(&mut map, &discoveries);
    }

    let transform = location_entry_spatial_origin(
        game,
        location.id,
        &blueprint.id,
        map.width,
        map.height,
        map.entry,
    )
    .and_then(|origin| {
        let reference_global_position = GlobalSpatialPosition {
            x_mm: origin
                .global_position
                .x_mm
                .checked_sub(blueprint.horizontal_offset_x_mm)?,
            y_mm: origin
                .global_position
                .y_mm
                .checked_sub(blueprint.floor_level_offset_mm)?,
            z_mm: origin
                .global_position
                .z_mm
                .checked_sub(blueprint.horizontal_offset_z_mm)?,
        };
        Some(SpatialAreaTransform {
            version: crate::spatial::SPATIAL_AREA_TRANSFORM_VERSION,
            reference_tile: Some(map.entry),
            reference_global_position: Some(reference_global_position),
            tile_size_mm: origin.tile_size_mm,
            horizontal_offset_x_mm: blueprint.horizontal_offset_x_mm,
            horizontal_offset_z_mm: blueprint.horizontal_offset_z_mm,
            floor_level_offset_mm: blueprint.floor_level_offset_mm,
        })
    });

    if game.world.primary_spatial_area_id(location.id) == blueprint.id {
        let mut routes = game
            .world
            .routes_from(location.id)
            .map(|(route, target_location_id)| {
                let geography = route.geography.as_ref();
                let profile = geography
                    .map(|geography| geography.profile)
                    .filter(|profile| *profile != RouteProfile::Unavailable);
                let authored_preference = game.campaign_content.as_ref().and_then(|content| {
                    let source = content
                        .world
                        .locations
                        .iter()
                        .find(|entry| entry.name == location.name)?;
                    let target_name = game.world.location_by_id(target_location_id)?.name.as_str();
                    let target = content
                        .world
                        .locations
                        .iter()
                        .find(|entry| entry.name == target_name)?;
                    source.exit_preference(&target.id)
                });
                let preferred_side = authored_preference.map(|(side, _)| side).or_else(|| {
                    geography
                        .and_then(|geography| {
                            geography.heading_from(route.location_a_id == location.id)
                        })
                        .map(|heading| match heading {
                            RouteHeading::North => crate::spatial::MapExitSide::North,
                            RouteHeading::East => crate::spatial::MapExitSide::East,
                            RouteHeading::South => crate::spatial::MapExitSide::South,
                            RouteHeading::West => crate::spatial::MapExitSide::West,
                        })
                });
                MapRouteDestination {
                    route_id: route.id.clone(),
                    target_location_id,
                    profile,
                    preferred_side,
                    preferred_edge_offset_q16: authored_preference.and_then(|(_, offset)| offset),
                    frontier_id: route
                        .id
                        .strip_prefix("route.")
                        .filter(|id| id.starts_with("frontier."))
                        .map(str::to_owned),
                }
            })
            .collect::<Vec<_>>();
        if let Some(surface) = surface.as_ref() {
            for route in &mut routes {
                let authored_preference = game.campaign_content.as_ref().and_then(|content| {
                    let source = content
                        .world
                        .locations
                        .iter()
                        .find(|entry| entry.name == location.name)?;
                    let target_name = game
                        .world
                        .location_by_id(route.target_location_id)?
                        .name
                        .as_str();
                    let target = content
                        .world
                        .locations
                        .iter()
                        .find(|entry| entry.name == target_name)?;
                    source.exit_preference(&target.id)
                });
                if authored_preference.is_some() {
                    continue;
                }
                let Some((geography, from_a)) =
                    game.world
                        .route_by_id(&route.route_id)
                        .and_then(|route_record| {
                            route_record.geography.as_ref().map(|geography| {
                                (geography, route_record.location_a_id == location.id)
                            })
                        })
                else {
                    continue;
                };
                if let Some(edge) = surface.route_edge(&geography.path, from_a) {
                    route.preferred_side = Some(match edge.side {
                        crate::geography::local_surface::LocalSurfaceEdgeSide::North => {
                            crate::spatial::MapExitSide::North
                        }
                        crate::geography::local_surface::LocalSurfaceEdgeSide::East => {
                            crate::spatial::MapExitSide::East
                        }
                        crate::geography::local_surface::LocalSurfaceEdgeSide::South => {
                            crate::spatial::MapExitSide::South
                        }
                        crate::geography::local_surface::LocalSurfaceEdgeSide::West => {
                            crate::spatial::MapExitSide::West
                        }
                    });
                    route.preferred_edge_offset_q16 = Some(edge.offset_q16);
                }
            }
        }
        if blueprint.environment == SpatialEnvironment::Surface {
            routes.retain(|route| {
                game.world
                    .location_by_id(route.target_location_id)
                    .is_none_or(|target| {
                        target.spatial_environment != Some(SpatialEnvironment::Surface)
                    })
            });
        }
        configure_map_routes(&mut map, &routes);
        let frontiers = frontier::frontier_targets_for_location(&game.world, location.id);
        configure_map_frontiers(&mut map, &frontiers);
        let cave_targets =
            crate::geography::caves::connection_targets_for_location(&game.world, location.id);
        if let Some(transform) = transform.as_ref() {
            configure_map_cave_connections_with_transform(
                &mut map,
                &cave_targets,
                &routes,
                transform,
                blueprint.environment,
            );
        }
    }
    configure_map_area_connections(
        &mut map,
        &game.world.spatial_area_connections,
        &blueprint.id,
        location.id,
    );
    sync_map_interactable_placements(
        &mut map,
        game,
        location.id,
        &blueprint.id,
        surface.as_ref(),
        transform.as_ref(),
    );
    Some((map, surface))
}

fn route_local_river_crossing_targets(
    game: &GameState,
    location_id: EntityId,
    surface: &LocalSurfaceMap,
) -> Vec<GridPosition> {
    let mut targets = game
        .world
        .routes
        .iter()
        .filter(|route| route.location_a_id == location_id || route.location_b_id == location_id)
        .flat_map(|route| {
            let from_a = route.location_a_id == location_id;
            route
                .geography
                .as_ref()
                .into_iter()
                .flat_map(move |geography| geography.resolved_travel_crossings(from_a))
        })
        .filter(|crossing| crossing.kind == RouteCrossingKind::River)
        .filter_map(|crossing| {
            let midpoint = crossing.river_banks?.midpoint()?;
            let tile = surface.tile_for_position(midpoint)?;
            Some(GridPosition {
                x: tile.x,
                y: tile.y,
            })
        })
        .collect::<Vec<_>>();
    targets.sort_by_key(|position| (position.y, position.x));
    targets.dedup();
    targets
}

fn footstep_surface_for_position(
    map: &LocalMap,
    surface: Option<&LocalSurfaceMap>,
    biome: Option<Biome>,
    underground: bool,
    position: Vec2,
) -> FootstepSurface {
    let cell = GridPosition {
        x: position.x.floor().max(0.0) as u16,
        y: position.y.floor().max(0.0) as u16,
    };
    let terrain = map.terrain_at(cell).unwrap_or(Terrain::Wall);
    let local_biome = surface_sample_at(surface, cell)
        .filter(|sample| sample.water() == SurfaceWaterFeature::Land)
        .map(|sample| sample.biome())
        .or(biome);
    footstep_surface_for_terrain(terrain, local_biome, underground)
}

fn footstep_surface_for_terrain(
    terrain: Terrain,
    biome: Option<Biome>,
    underground: bool,
) -> FootstepSurface {
    match terrain {
        Terrain::Ash | Terrain::Sand => FootstepSurface::Dirt,
        Terrain::Rubble => FootstepSurface::Gravel,
        Terrain::Ford | Terrain::Water => FootstepSurface::ShallowWater,
        Terrain::Bridge => FootstepSurface::Wood,
        Terrain::Wall => FootstepSurface::Stone,
        Terrain::Floor if underground => FootstepSurface::Stone,
        Terrain::Floor => match biome {
            Some(Biome::Grassland | Biome::TemperateForest | Biome::Taiga) => {
                FootstepSurface::Grass
            }
            Some(Biome::Tundra) => FootstepSurface::Snow,
            Some(Biome::Alpine) => FootstepSurface::Gravel,
            Some(Biome::Coast | Biome::Desert | Biome::Ocean) => FootstepSurface::Dirt,
            None => FootstepSurface::Stone,
        },
    }
}

fn surface_sample_at(
    surface: Option<&LocalSurfaceMap>,
    position: GridPosition,
) -> Option<LocalSurfaceSample> {
    surface.and_then(|surface| surface.sample_at_tile(position.x, position.y))
}

fn surface_terrain_tint(
    terrain: Terrain,
    discovered: bool,
    sample: Option<LocalSurfaceSample>,
) -> Option<Color> {
    let sample = sample?;
    let biome = (sample.water() == SurfaceWaterFeature::Land).then_some(sample.biome());
    let base = terrain_tint(terrain, discovered, biome);
    let mut rgba = base.to_srgba();

    let shoreline_strength = f32::from(sample.shoreline_strength_q16()) / f32::from(u16::MAX);
    if sample.water() == SurfaceWaterFeature::Ocean && shoreline_strength > 0.0 {
        let shallow = if discovered {
            Color::srgb(0.48, 0.69, 0.76).to_srgba()
        } else {
            Color::srgb(0.18, 0.30, 0.37).to_srgba()
        };
        rgba.red += (shallow.red - rgba.red) * shoreline_strength;
        rgba.green += (shallow.green - rgba.green) * shoreline_strength;
        rgba.blue += (shallow.blue - rgba.blue) * shoreline_strength;
        return Some(Color::srgba(rgba.red, rgba.green, rgba.blue, rgba.alpha));
    }

    // Elevation and ridge strength add interpolated relief shading without
    // changing walkability, terrain classification, or the persisted local map.
    let elevation = (sample.elevation_q16() as f32 / 65_536.0).clamp(-1.0, 1.0);
    let mut shade = 0.94 + (elevation + 1.0) * 0.06;
    shade -= sample.mountain_ridge_strength_q16() as f32 / 65_535.0 * 0.08;
    if sample.water() == SurfaceWaterFeature::Land {
        shade += 0.035 * shoreline_strength;
    }

    rgba.red = (rgba.red * shade).clamp(0.0, 1.0);
    rgba.green = (rgba.green * shade).clamp(0.0, 1.0);
    rgba.blue = (rgba.blue * shade).clamp(0.0, 1.0);
    Some(Color::srgba(rgba.red, rgba.green, rgba.blue, rgba.alpha))
}

struct SurfaceDetailContext<'a> {
    map: &'a LocalMap,
    position: GridPosition,
    world_position: Vec2,
    terrain: Terrain,
    discovered: bool,
    sample: Option<LocalSurfaceSample>,
}

fn spawn_surface_details(
    commands: &mut Commands,
    context: SurfaceDetailContext<'_>,
    details_spawned: &mut usize,
) {
    let SurfaceDetailContext {
        map,
        position,
        world_position,
        terrain,
        discovered,
        sample,
    } = context;
    if *details_spawned >= MAX_SURFACE_DETAILS_PER_MAP
        || map.layout_id.as_deref() == Some("shrine_chamber")
        || !discovered
        || map.entry == position
        || map
            .props
            .iter()
            .any(|prop| prop.footprint_contains(position, map.width))
        || map.exits.iter().any(|exit| exit.position == position)
        || map
            .points_of_interest
            .iter()
            .any(|poi| poi.position == position)
        || map
            .interactables
            .iter()
            .any(|actor| actor.position == position)
        || map
            .encounters
            .iter()
            .any(|encounter| encounter.position == position)
    {
        return;
    }
    let Some(sample) = sample else {
        return;
    };
    let hash = surface_detail_hash(position, sample);
    if sample.water() != SurfaceWaterFeature::Land {
        if sample.water() == SurfaceWaterFeature::Ocean
            && sample.is_shoreline()
            && hash.is_multiple_of(4)
        {
            let mask = sample.shoreline_mask();
            let vertical_normal = mask
                & (crate::geography::coast::direction::NORTH
                    | crate::geography::coast::direction::SOUTH)
                != 0;
            let horizontal_normal = mask
                & (crate::geography::coast::direction::EAST
                    | crate::geography::coast::direction::WEST)
                != 0;
            let angle = match (vertical_normal, horizontal_normal) {
                (true, false) => 0.0,
                (false, true) => std::f32::consts::FRAC_PI_2,
                _ => std::f32::consts::FRAC_PI_4,
            };
            let foam =
                Sprite::from_color(Color::srgba(0.66, 0.82, 0.86, 0.72), Vec2::new(13.0, 2.0));
            *details_spawned += 1;
            commands.spawn((
                SpatialWorldEntity,
                foam,
                Transform::from_xyz(
                    world_position.x,
                    world_position.y + 1.0,
                    GROUND_TERRAIN_DEPTH + 0.01,
                )
                .with_rotation(Quat::from_rotation_z(angle)),
            ));
        }
        return;
    }

    let depth = depth_for(Vec2::new(
        f32::from(position.x) + 0.5,
        f32::from(position.y) + 0.5,
    )) + 0.015;

    if terrain == Terrain::Rubble
        && (sample.is_mountain_barrier() || sample.biome() == Biome::Alpine)
        && hash.is_multiple_of(3)
    {
        let rock = Sprite::from_color(
            if discovered {
                Color::srgb(0.43, 0.46, 0.50)
            } else {
                Color::srgb(0.20, 0.23, 0.27)
            },
            Vec2::new(20.0, 9.0),
        );
        *details_spawned += 1;
        commands.spawn((
            SpatialWorldEntity,
            rock,
            Transform::from_xyz(world_position.x, world_position.y + 4.0, depth)
                .with_rotation(Quat::from_rotation_z(-0.35)),
        ));
        let rock_facet =
            Sprite::from_color(Color::srgba(0.72, 0.74, 0.76, 0.72), Vec2::new(8.0, 3.0));
        commands.spawn((
            SpatialWorldEntity,
            rock_facet,
            Transform::from_xyz(
                world_position.x - 2.0,
                world_position.y + 7.0,
                depth + 0.001,
            )
            .with_rotation(Quat::from_rotation_z(0.25)),
        ));
    }

    if terrain != Terrain::Floor {
        return;
    }

    let vegetation_chance = match sample.biome() {
        Biome::TemperateForest => 3,
        Biome::Taiga => 4,
        Biome::Grassland if sample.moisture_q16() >= 28_000 => 9,
        Biome::Tundra if sample.moisture_q16() >= 34_000 => 12,
        _ => return,
    };
    if !hash.is_multiple_of(vegetation_chance) {
        return;
    }

    let (canopy, trunk) = match sample.biome() {
        Biome::TemperateForest => (Color::srgb(0.12, 0.25, 0.17), Color::srgb(0.30, 0.22, 0.15)),
        Biome::Taiga => (Color::srgb(0.13, 0.25, 0.25), Color::srgb(0.27, 0.22, 0.17)),
        Biome::Grassland => (Color::srgb(0.31, 0.43, 0.22), Color::srgb(0.38, 0.31, 0.19)),
        Biome::Tundra => (Color::srgb(0.37, 0.43, 0.39), Color::srgb(0.35, 0.34, 0.29)),
        _ => return,
    };
    *details_spawned += 1;
    let trunk_sprite = Sprite::from_color(trunk, Vec2::new(3.0, 7.0));
    commands.spawn((
        SpatialWorldEntity,
        trunk_sprite,
        Transform::from_xyz(world_position.x, world_position.y + 5.0, depth + 0.001),
    ));
    let canopy_sprite = Sprite::from_color(canopy, Vec2::new(13.0, 11.0));
    commands.spawn((
        SpatialWorldEntity,
        canopy_sprite,
        Transform::from_xyz(world_position.x, world_position.y + 12.0, depth + 0.002),
    ));
    let highlight_sprite =
        Sprite::from_color(Color::srgba(0.48, 0.58, 0.37, 0.75), Vec2::new(6.0, 4.0));
    commands.spawn((
        SpatialWorldEntity,
        highlight_sprite,
        Transform::from_xyz(
            world_position.x - 2.0,
            world_position.y + 15.0,
            depth + 0.003,
        ),
    ));
}

fn surface_detail_hash(position: GridPosition, sample: LocalSurfaceSample) -> u32 {
    let mut value = u32::from(position.x).wrapping_mul(0x9E37_79B9)
        ^ u32::from(position.y).wrapping_mul(0x85EB_CA6B)
        ^ sample.elevation_q16() as u32
        ^ sample.moisture_q16();
    value ^= value >> 16;
    value = value.wrapping_mul(0x7FEB_352D);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846C_A68B);
    value ^ (value >> 16)
}

fn location_geology(
    game: &GameState,
    location_id: EntityId,
) -> Option<(GeologicalMaterial, crate::geography::MacroCoordinate)> {
    let anchor = game
        .world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)?
        .anchor;
    if anchor.stratum >= 0 {
        return None;
    }
    let generation = game.world.generation;
    let world_seed = game
        .world
        .geography_seed
        .or_else(|| generation.map(|metadata| metadata.seed))
        .unwrap_or(game.world.id);
    let ruleset_version = game.world.geography_ruleset_version.max(
        generation
            .map(|metadata| metadata.geography_ruleset_version)
            .unwrap_or(0),
    );
    let material = geology::sample_geology(world_seed, ruleset_version, anchor)?.material();
    Some((material, anchor))
}

fn underground_terrain_image_index(terrain: Terrain) -> usize {
    match terrain {
        Terrain::Floor | Terrain::Ash | Terrain::Rubble | Terrain::Ford => 2,
        Terrain::Wall => 3,
        Terrain::Sand | Terrain::Water | Terrain::Bridge => terrain_image_index(terrain),
    }
}

/// Returns the sprite-atlas cell for a material floor or raised-rock ledge.
/// The sheet is arranged as three material columns (granite, slate, basalt)
/// and two rows (floor, ledge).
fn underground_geology_tile_index(terrain: Terrain, material: GeologicalMaterial) -> Option<usize> {
    let column = match material {
        GeologicalMaterial::PaleGranite => 0,
        GeologicalMaterial::VeilSlate => 1,
        GeologicalMaterial::CinderBasalt => 2,
    };
    let row = match terrain {
        Terrain::Floor | Terrain::Ash | Terrain::Rubble | Terrain::Ford => 0,
        Terrain::Wall => 1,
        Terrain::Sand | Terrain::Water | Terrain::Bridge => return None,
    };
    Some(row * GEOLOGY_TILE_COLUMNS as usize + column)
}

fn geological_texture_discovery_tint(discovered: bool) -> Color {
    if discovered {
        Color::WHITE
    } else {
        Color::srgb(0.48, 0.48, 0.48)
    }
}

fn geological_terrain_tint(
    terrain: Terrain,
    material: GeologicalMaterial,
    discovered: bool,
) -> Color {
    let (wall_top, _wall_face, floor) = geological_material_palette(material, discovered);
    match terrain {
        Terrain::Wall => wall_top,
        Terrain::Floor | Terrain::Ash | Terrain::Rubble | Terrain::Ford => floor,
        Terrain::Sand | Terrain::Water | Terrain::Bridge => terrain_tint(terrain, discovered, None),
    }
}

fn geological_wall_face_tint(material: GeologicalMaterial, discovered: bool) -> Color {
    let (_, wall_face, _) = geological_material_palette(material, discovered);
    wall_face
}

fn geological_material_palette(
    material: GeologicalMaterial,
    discovered: bool,
) -> (Color, Color, Color) {
    let (wall_top, wall_face, floor) = match material {
        GeologicalMaterial::PaleGranite => {
            ((0.68, 0.66, 0.61), (0.48, 0.47, 0.44), (0.55, 0.52, 0.46))
        }
        GeologicalMaterial::VeilSlate => {
            ((0.53, 0.59, 0.63), (0.37, 0.42, 0.46), (0.43, 0.47, 0.49))
        }
        GeologicalMaterial::CinderBasalt => {
            ((0.54, 0.43, 0.39), (0.38, 0.30, 0.28), (0.45, 0.36, 0.33))
        }
    };
    let shade = if discovered { 1.0 } else { 0.48 };
    let tint =
        |(red, green, blue): (f32, f32, f32)| Color::srgb(red * shade, green * shade, blue * shade);
    (tint(wall_top), tint(wall_face), tint(floor))
}

struct GeologicalDetailContext<'a> {
    map: &'a LocalMap,
    position: GridPosition,
    world_position: Vec2,
    terrain: Terrain,
    discovered: bool,
    material: GeologicalMaterial,
    anchor: crate::geography::MacroCoordinate,
}

fn spawn_geological_details(
    commands: &mut Commands,
    context: GeologicalDetailContext<'_>,
    details_spawned: &mut usize,
) {
    let GeologicalDetailContext {
        map,
        position,
        world_position,
        terrain,
        discovered,
        material,
        anchor,
    } = context;
    if *details_spawned >= MAX_SURFACE_DETAILS_PER_MAP
        || !discovered
        || !matches!(terrain, Terrain::Wall | Terrain::Rubble)
        || map.entry == position
        || map
            .props
            .iter()
            .any(|prop| prop.footprint_contains(position, map.width))
        || map.exits.iter().any(|exit| exit.position == position)
        || map
            .points_of_interest
            .iter()
            .any(|poi| poi.position == position)
        || map
            .interactables
            .iter()
            .any(|actor| actor.position == position)
        || map
            .encounters
            .iter()
            .any(|encounter| encounter.position == position)
    {
        return;
    }

    let hash = geological_detail_hash(position, anchor, material);
    if !hash.is_multiple_of(5) {
        return;
    }
    let tile_center = Vec2::new(f32::from(position.x) + 0.5, f32::from(position.y) + 0.5);
    let (y_offset, depth) = if terrain == Terrain::Wall {
        (
            WALL_HEIGHT + 5.0,
            terrain_depth(terrain, tile_center) + 0.002,
        )
    } else {
        (3.0, GROUND_TERRAIN_DEPTH + 0.02)
    };
    let (shard_color, facet_color) = match material {
        GeologicalMaterial::PaleGranite => {
            (Color::srgb(0.49, 0.47, 0.43), Color::srgb(0.78, 0.75, 0.68))
        }
        GeologicalMaterial::VeilSlate => {
            (Color::srgb(0.32, 0.38, 0.42), Color::srgb(0.63, 0.68, 0.70))
        }
        GeologicalMaterial::CinderBasalt => {
            (Color::srgb(0.34, 0.25, 0.23), Color::srgb(0.63, 0.43, 0.38))
        }
    };
    let shard = Sprite::from_color(shard_color, Vec2::new(12.0, 4.0));
    commands.spawn((
        SpatialWorldEntity,
        shard,
        Transform::from_xyz(world_position.x, world_position.y + y_offset, depth).with_rotation(
            Quat::from_rotation_z(if hash & 1 == 0 { -0.38 } else { 0.32 }),
        ),
    ));
    let facet = Sprite::from_color(facet_color, Vec2::new(4.0, 2.0));
    commands.spawn((
        SpatialWorldEntity,
        facet,
        Transform::from_xyz(
            world_position.x - 2.0,
            world_position.y + y_offset + 1.5,
            depth + 0.001,
        ),
    ));
    *details_spawned += 1;
}

fn geological_detail_hash(
    position: GridPosition,
    anchor: crate::geography::MacroCoordinate,
    material: GeologicalMaterial,
) -> u32 {
    let material_key = match material {
        GeologicalMaterial::PaleGranite => 0x1357_9BDF_u32,
        GeologicalMaterial::VeilSlate => 0x2468_ACE0_u32,
        GeologicalMaterial::CinderBasalt => 0xA5A5_5A5A_u32,
    };
    let mut value = u32::from(position.x).wrapping_mul(0x9E37_79B9)
        ^ u32::from(position.y).wrapping_mul(0x85EB_CA6B)
        ^ (anchor.x as u64 as u32).rotate_left(7)
        ^ (anchor.y as u64 as u32).rotate_left(17)
        ^ (anchor.stratum as u32).rotate_left(23)
        ^ material_key;
    value ^= value >> 16;
    value = value.wrapping_mul(0x7FEB_352D);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846C_A68B);
    value ^ (value >> 16)
}

fn location_biome(game: &GameState, location_id: EntityId) -> Option<Biome> {
    let anchor = game
        .world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)?
        .anchor;
    let generation = game.world.generation;
    let world_seed = game
        .world
        .geography_seed
        .or_else(|| generation.map(|metadata| metadata.seed))
        .unwrap_or(game.world.id);
    let ruleset_version = game.world.geography_ruleset_version.max(
        generation
            .map(|metadata| metadata.geography_ruleset_version)
            .unwrap_or(0),
    );

    climate::sample_surface(world_seed, ruleset_version, anchor).map(|sample| sample.biome())
}

fn spatial_prop_tint(kind: SpatialPropKind, discovered: bool) -> Color {
    match (kind, discovered) {
        (SpatialPropKind::Pillar, true) => Color::srgb(0.73, 0.77, 0.80),
        (SpatialPropKind::Table, true) => Color::srgb(0.82, 0.68, 0.48),
        (SpatialPropKind::Pillar, false) => Color::srgb(0.27, 0.30, 0.33),
        (SpatialPropKind::Table, false) => Color::srgb(0.33, 0.27, 0.20),
    }
}

fn map_to_world(position: Vec2, map: Option<&LocalMap>) -> Vec2 {
    let (width, height) = map
        .map(|map| (f32::from(map.width), f32::from(map.height)))
        .unwrap_or((64.0, 48.0));
    Vec2::new(
        (position.x - position.y - (width - height) * 0.5) * TILE_HALF_WIDTH,
        ((width + height) * 0.5 - position.x - position.y) * TILE_HALF_HEIGHT,
    )
}

fn surface_height_screen_offset(elevation_mm: i64) -> f32 {
    (elevation_mm as f64 / 1_000.0 * f64::from(SURFACE_HEIGHT_SCREEN_SCALE)) as f32
}

fn project_global_surface_position(
    position: GlobalSpatialPosition,
    origin: SpatialOrigin,
) -> Option<Vec2> {
    let local = origin.to_local(position)?;
    let x_tiles = local.x_mm as f64 / LOCAL_SURFACE_TILE_SIZE_MM as f64;
    let z_tiles = local.z_mm as f64 / LOCAL_SURFACE_TILE_SIZE_MM as f64;
    let x = ((x_tiles - z_tiles) * f64::from(TILE_HALF_WIDTH)) as f32;
    let y = ((-x_tiles - z_tiles) * f64::from(TILE_HALF_HEIGHT)) as f32
        + surface_height_screen_offset(local.y_mm);
    (x.is_finite() && y.is_finite()).then_some(Vec2::new(x, y))
}

fn surface_chunk_presentation_offset(
    coordinate: SurfaceChunkCoordinate,
    origin: SpatialOrigin,
) -> Option<Vec2> {
    let (chunk_x_mm, chunk_z_mm) = coordinate.origin_xz_mm()?;
    let center = GlobalSpatialPosition::from_millimetres(
        chunk_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
        0,
        chunk_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
    );
    project_global_surface_position(center, origin)
}

fn map_to_world_in_area_frame(
    position: Vec2,
    map: &LocalMap,
    surface: Option<&LocalSurfaceMap>,
    presentation_origin: Option<SpatialOrigin>,
    local_origin: Option<LocalSpatialAreaOrigin>,
    presentation_offset: Vec2,
) -> Vec2 {
    let projected = if surface.is_none() {
        local_origin
            .zip(presentation_origin)
            .and_then(|(local_origin, presentation_origin)| {
                global_position_from_local_area(local_origin, position)
                    .and_then(|global| project_global_surface_position(global, presentation_origin))
            })
            .unwrap_or_else(|| map_to_world(position, Some(map)))
    } else {
        map_to_world_rebased(position, map, surface, presentation_origin, None)
    };
    if presentation_origin.is_some() {
        projected + presentation_offset
    } else {
        projected
    }
}

fn map_to_world_rebased(
    position: Vec2,
    map: &LocalMap,
    surface: Option<&LocalSurfaceMap>,
    origin: Option<SpatialOrigin>,
    sampler: Option<&mut GlobalSurfaceSampler>,
) -> Vec2 {
    if let (Some(surface), Some(origin)) = (surface, origin) {
        if let (Some(offset_x), Some(offset_z)) = (
            local_surface_offset_mm(position.x),
            local_surface_offset_mm(position.y),
        ) {
            if let Some((x_mm, z_mm)) =
                surface.unbounded_global_horizontal_position_at_map_offset_mm(offset_x, offset_z)
            {
                let elevation = sampler
                    .and_then(|sampler| sampler.sample_at_global_position(x_mm, z_mm))
                    .and_then(|sample| sample.height_above_sea_level_mm())
                    .or_else(|| {
                        surface
                            .global_position_at_map_offset_mm(offset_x, offset_z)
                            .map(|global| global.y_mm)
                    })
                    .unwrap_or_default();
                if let Some(projected) = project_global_surface_position(
                    GlobalSpatialPosition::from_millimetres(x_mm, elevation, z_mm),
                    origin,
                ) {
                    return projected;
                }
            }
        }
    }
    map_to_world_on_surface(position, map, surface)
}

fn map_to_world_on_surface(
    position: Vec2,
    map: &LocalMap,
    surface: Option<&LocalSurfaceMap>,
) -> Vec2 {
    let mut projected = map_to_world(position, Some(map));
    if let Some(elevation_mm) = surface
        .and_then(|surface| global_surface_position_at_local_position(surface, position))
        .map(|global| global.y_mm)
    {
        projected.y += surface_height_screen_offset(elevation_mm);
    }
    projected
}

fn map_to_world_on_global_surface(
    position: Vec2,
    map: &LocalMap,
    surface: Option<&LocalSurfaceMap>,
    sampler: Option<&mut GlobalSurfaceSampler>,
) -> Vec2 {
    let mut projected = map_to_world(position, Some(map));
    if let (Some(surface), Some(sampler)) = (surface, sampler) {
        if let Some(elevation_mm) =
            global_surface_position_at_local_position_unbounded(surface, sampler, position)
                .map(|global| global.y_mm)
        {
            projected.y += surface_height_screen_offset(elevation_mm);
        }
    }
    projected
}

/// Build one projected surface mesh from the same authoritative samples used by
/// the renderer-neutral heightfield. Shared global vertices remain coincident.
fn surface_chunk_backdrop_mesh(coordinate: SurfaceChunkCoordinate) -> Option<Mesh> {
    let (origin_x_mm, origin_z_mm) = coordinate.origin_xz_mm()?;
    let chunk_origin = SpatialOrigin::new(GlobalSpatialPosition::from_millimetres(
        origin_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
        0,
        origin_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
    ));
    let edge_mm = u16::try_from(SPATIAL_CHUNK_EDGE_MM).ok()?;
    let mut positions = Vec::with_capacity(4);
    for (x_mm, z_mm) in [(0, 0), (edge_mm, 0), (0, edge_mm), (edge_mm, edge_mm)] {
        let global_x_mm = origin_x_mm.checked_add(i64::from(x_mm))?;
        let global_z_mm = origin_z_mm.checked_add(i64::from(z_mm))?;
        let projected = project_global_surface_position(
            GlobalSpatialPosition::from_millimetres(global_x_mm, 0, global_z_mm),
            chunk_origin,
        )?;
        positions.push([projected.x, projected.y, 0.0]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U16(vec![0, 2, 1, 1, 2, 3]));
    Some(mesh)
}

/// Project water cells as a flat reference-level surface. This is a visual
/// placeholder only: it does not invent ocean bathymetry or affect collision.
fn surface_water_mesh(chunk: &SurfaceHeightfieldChunk) -> Option<Mesh> {
    let (origin_x_mm, origin_z_mm) = chunk.coordinate.origin_xz_mm()?;
    let chunk_origin = SpatialOrigin::new(GlobalSpatialPosition::from_millimetres(
        origin_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
        0,
        origin_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
    ));
    let mut positions = Vec::with_capacity(chunk.vertices.len());
    for vertex in &chunk.vertices {
        let global_x_mm = origin_x_mm.checked_add(i64::from(vertex.x_mm))?;
        let global_z_mm = origin_z_mm.checked_add(i64::from(vertex.z_mm))?;
        let projected = project_global_surface_position(
            GlobalSpatialPosition::from_millimetres(global_x_mm, 0, global_z_mm),
            chunk_origin,
        )?;
        positions.push([projected.x, projected.y, 0.0]);
    }

    let mut indices = Vec::new();
    let edge = usize::from(crate::spatial_streaming::SURFACE_CHUNK_VERTICES_PER_EDGE);
    for row in 0..usize::from(crate::spatial_streaming::SURFACE_CHUNK_INTERVALS) {
        for column in 0..usize::from(crate::spatial_streaming::SURFACE_CHUNK_INTERVALS) {
            let top_left = row * edge + column;
            let top_right = top_left + 1;
            let bottom_left = (row + 1) * edge + column;
            let bottom_right = bottom_left + 1;
            for triangle in [
                [top_left, bottom_left, top_right],
                [top_right, bottom_left, bottom_right],
            ] {
                let water_vertices = triangle
                    .iter()
                    .filter(|index| chunk.vertices[**index].water != SurfaceWaterFeature::Land)
                    .count();
                // Classify each half-cell independently so mixed shoreline cells
                // do not expose a one-metre strip of the neutral backing surface.
                if water_vertices >= 2 {
                    indices.extend([
                        u16::try_from(triangle[0]).ok()?,
                        u16::try_from(triangle[1]).ok()?,
                        u16::try_from(triangle[2]).ok()?,
                    ]);
                }
            }
        }
    }
    if indices.is_empty() {
        return None;
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U16(indices));
    Some(mesh)
}

/// Build one projected land-relief mesh from the same authoritative samples used by
/// the renderer-neutral heightfield. Shared global vertices remain coincident.
fn surface_heightfield_mesh(chunk: &SurfaceHeightfieldChunk) -> Option<Mesh> {
    let (origin_x_mm, origin_z_mm) = chunk.coordinate.origin_xz_mm()?;
    let chunk_origin = SpatialOrigin::new(GlobalSpatialPosition::from_millimetres(
        origin_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
        0,
        origin_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2)?,
    ));
    let mut positions = Vec::with_capacity(chunk.vertices.len());
    let mut uvs = Vec::with_capacity(chunk.vertices.len());

    for vertex in &chunk.vertices {
        let global_x_mm = origin_x_mm.checked_add(i64::from(vertex.x_mm))?;
        let global_z_mm = origin_z_mm.checked_add(i64::from(vertex.z_mm))?;
        let elevation = vertex.elevation_mm.unwrap_or_default();
        let projected = project_global_surface_position(
            GlobalSpatialPosition::from_millimetres(global_x_mm, elevation, global_z_mm),
            chunk_origin,
        )?;
        positions.push([projected.x, projected.y, 0.0]);
        uvs.push([
            f32::from(vertex.x_mm) / SPATIAL_CHUNK_EDGE_MM as f32,
            f32::from(vertex.z_mm) / SPATIAL_CHUNK_EDGE_MM as f32,
        ]);
    }

    let indices = chunk
        .triangles
        .iter()
        .flat_map(|triangle| triangle.iter().copied())
        .collect::<Vec<_>>();
    if indices.is_empty() {
        return None;
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U16(indices));
    Some(mesh)
}

/// Reuses mesh handles while chunks move between active and prefetch residency.
fn update_surface_terrain_mesh_cache(
    surface: &LocalSurfaceMap,
    residency: &SurfaceChunkResidency,
    cache: &mut SurfaceTerrainMeshCache,
    meshes: &mut Assets<Mesh>,
) {
    let key = SurfaceTerrainMeshCacheKey::new(surface);
    if cache.key != Some(key) {
        clear_surface_terrain_mesh_cache(cache);
        cache.key = Some(key);
    }

    let resident = residency.resident_coordinates().collect::<HashSet<_>>();
    // Dropping the cached strong handle lets Bevy release the render-world asset
    // after any previous scene entities using it have been despawned.
    cache
        .meshes
        .retain(|coordinate, _handle| resident.contains(coordinate));
    cache
        .water_meshes
        .retain(|coordinate, _handle| resident.contains(coordinate));
    cache
        .backdrop_meshes
        .retain(|coordinate, _handle| resident.contains(coordinate));
    cache
        .modification_signatures
        .retain(|coordinate, _signature| resident.contains(coordinate));

    for coordinate in residency.active_coordinates() {
        let Some(resident_chunk) = residency.chunk(coordinate) else {
            continue;
        };

        if let std::collections::hash_map::Entry::Vacant(entry) =
            cache.backdrop_meshes.entry(coordinate)
        {
            if let Some(mesh) = surface_chunk_backdrop_mesh(coordinate) {
                entry.insert(meshes.add(mesh));
            }
        }

        let signature = resident_chunk.modification_signature;
        if cache.modification_signatures.get(&coordinate) == Some(&signature) {
            continue;
        }
        cache.meshes.remove(&coordinate);
        cache.water_meshes.remove(&coordinate);
        cache.modification_signatures.remove(&coordinate);
        let Some(chunk) = resident_chunk.geometry.as_ref() else {
            continue;
        };
        if let Some(mesh) = surface_heightfield_mesh(chunk) {
            cache.meshes.insert(coordinate, meshes.add(mesh));
        }
        if let Some(mesh) = surface_water_mesh(chunk) {
            cache.water_meshes.insert(coordinate, meshes.add(mesh));
        }
        cache.modification_signatures.insert(coordinate, signature);
    }
}

fn clear_surface_terrain_mesh_cache(cache: &mut SurfaceTerrainMeshCache) {
    cache.meshes.clear();
    cache.water_meshes.clear();
    cache.backdrop_meshes.clear();
    cache.modification_signatures.clear();
    cache.key = None;
}

fn depth_for(position: Vec2) -> f32 {
    (position.x + position.y) * DEPTH_STEP
}

/// Ground terrain is a background surface, not an occluder. Only wall tops
/// participate in the painter's order with actors and other world objects.
fn terrain_depth(terrain: Terrain, tile_center: Vec2) -> f32 {
    match terrain {
        Terrain::Floor
        | Terrain::Ash
        | Terrain::Rubble
        | Terrain::Sand
        | Terrain::Water
        | Terrain::Ford
        | Terrain::Bridge => GROUND_TERRAIN_DEPTH,
        // A wall top's ground-contact line is the tile center. Adjacent cells
        // can share the same ground depth in this projection; favor the actor on
        // that tie so the full top diamond does not hide a laterally adjacent player.
        Terrain::Wall => depth_for(tile_center) + PLAYER_DEPTH_OFFSET - WALL_TOP_DEPTH_BIAS,
    }
}

fn wall_face_depth(tile_center: Vec2) -> f32 {
    // Both wall faces meet the ground at the tile's front edge, one depth step
    // closer than the tile center. This keeps occlusion aligned with their base.
    depth_for(tile_center + Vec2::splat(0.5)) + PLAYER_DEPTH_OFFSET + WALL_FACE_DEPTH_BIAS
}

/// Props sort by their ground-contact line, like moving actors. The small
/// negative bias gives the player priority on an exact depth tie.
fn prop_depth(ground_position: Vec2) -> f32 {
    depth_for(ground_position) + PLAYER_DEPTH_OFFSET - WALL_TOP_DEPTH_BIAS
}

/// Moving actors sort by their continuous ground-contact position. Ground
/// terrain uses its own background layer, so smooth depth changes cannot put
/// the player behind a floor diamond while crossing a tile.
fn depth_for_position(position: Vec2) -> f32 {
    depth_for(position)
}

fn projected_screen_delta(world_delta: Vec2) -> Vec2 {
    Vec2::new(
        (world_delta.x - world_delta.y) * TILE_HALF_WIDTH,
        -(world_delta.x + world_delta.y) * TILE_HALF_HEIGHT,
    )
}

pub(super) fn screen_direction_to_world(screen_direction: Vec2) -> Vec2 {
    if screen_direction.length_squared() == 0.0 {
        return Vec2::ZERO;
    }
    let direction = screen_direction.normalize();
    Vec2::new(
        direction.x / (2.0 * TILE_HALF_WIDTH) - direction.y / (2.0 * TILE_HALF_HEIGHT),
        -direction.x / (2.0 * TILE_HALF_WIDTH) - direction.y / (2.0 * TILE_HALF_HEIGHT),
    )
}

fn camera_target_with_dead_zone(player: Vec2, camera: Vec2, viewport: Vec2) -> Vec2 {
    if viewport.x <= 0.0 || viewport.y <= 0.0 {
        return player;
    }

    let half_dead_zone = viewport * (CAMERA_DEAD_ZONE_FRACTION * 0.5);
    let offset = player - camera;
    let correction = Vec2::new(
        if offset.x > half_dead_zone.x {
            offset.x - half_dead_zone.x
        } else if offset.x < -half_dead_zone.x {
            offset.x + half_dead_zone.x
        } else {
            0.0
        },
        if offset.y > half_dead_zone.y {
            offset.y - half_dead_zone.y
        } else if offset.y < -half_dead_zone.y {
            offset.y + half_dead_zone.y
        } else {
            0.0
        },
    );
    camera + correction
}

fn camera_follow_position(
    player: Vec2,
    player_grid_position: Vec2,
    camera: Vec2,
    viewport: Vec2,
    map: &LocalMap,
    outdoor: bool,
    delta_secs: f32,
) -> Vec2 {
    let unbounded_outdoor = outdoor;
    let dead_zone_target = camera_target_with_dead_zone(player, camera, viewport);

    let target = if unbounded_outdoor {
        dead_zone_target
    } else {
        camera_target_in_current_room(dead_zone_target, player_grid_position, map, viewport)
    };
    let target = if unbounded_outdoor {
        target
    } else {
        clamp_camera_target(target, map, viewport)
    };

    let elapsed = if delta_secs.is_finite() {
        delta_secs.max(0.0)
    } else {
        0.0
    };
    let amount = (1.0 - (-CAMERA_LERP_SPEED * elapsed).exp()).clamp(0.0, 1.0);
    let interpolated = camera.lerp(target, amount);

    if unbounded_outdoor {
        interpolated
    } else {
        clamp_camera_target(interpolated, map, viewport)
    }
}

fn camera_target_in_current_room(
    target: Vec2,
    player_grid_position: Vec2,
    map: &LocalMap,
    viewport: Vec2,
) -> Vec2 {
    if !player_grid_position.is_finite()
        || player_grid_position.x < 0.0
        || player_grid_position.y < 0.0
        || player_grid_position.x >= f32::from(map.width)
        || player_grid_position.y >= f32::from(map.height)
    {
        return target;
    }

    let position = GridPosition {
        x: player_grid_position.x.floor() as u16,
        y: player_grid_position.y.floor() as u16,
    };
    let Some(room) = map.room_at(position) else {
        return target;
    };
    let mut minimum = Vec2::splat(f32::INFINITY);
    let mut maximum = Vec2::splat(f32::NEG_INFINITY);

    for cell in &room.cells {
        let center = map_to_world(
            Vec2::new(f32::from(cell.x) + 0.5, f32::from(cell.y) + 0.5),
            Some(map),
        );
        minimum = minimum.min(center);
        maximum = maximum.max(center);
    }

    if !minimum.is_finite() || !maximum.is_finite() {
        return target;
    }

    // Include the floor diamond and the visible height of nearby wall tops.
    minimum -= Vec2::new(TILE_HALF_WIDTH, WALL_HEIGHT);
    maximum += Vec2::new(TILE_HALF_WIDTH, TILE_HALF_HEIGHT);

    Vec2::new(
        clamp_camera_axis(target.x, minimum.x, maximum.x, viewport.x * 0.5),
        clamp_camera_axis(target.y, minimum.y, maximum.y, viewport.y * 0.5),
    )
}

fn clamp_camera_axis(target: f32, min: f32, max: f32, viewport_half_extent: f32) -> f32 {
    let lower = min + viewport_half_extent;
    let upper = max - viewport_half_extent;
    if lower > upper {
        (min + max) * 0.5
    } else {
        target.clamp(lower, upper)
    }
}

fn clamp_camera_target(target: Vec2, map: &LocalMap, viewport: Vec2) -> Vec2 {
    let map_half_width = (f32::from(map.width) + f32::from(map.height)) * TILE_HALF_WIDTH * 0.5;
    let map_half_height = (f32::from(map.width) + f32::from(map.height)) * TILE_HALF_HEIGHT * 0.5;
    // Wall tops extend farther upward than the floor tiles extend downward.
    let min_y = -map_half_height - (WALL_HEIGHT - TILE_HALF_HEIGHT);
    let max_y = map_half_height;
    Vec2::new(
        clamp_camera_axis(target.x, -map_half_width, map_half_width, viewport.x * 0.5),
        clamp_camera_axis(target.y, min_y, max_y, viewport.y * 0.5),
    )
}

fn available_interactions(
    map: &LocalMap,
    game: &GameState,
    position: Vec2,
) -> Vec<AvailableInteraction> {
    discover_available_interactions(map, game, (position.x, position.y))
}

#[cfg(test)]
fn nearest_interaction_target(
    map: &LocalMap,
    game: &GameState,
    position: Vec2,
) -> Option<AvailableInteraction> {
    available_interactions(map, game, position)
        .into_iter()
        .next()
}

fn interaction_prompt_label(
    interactions: &[AvailableInteraction],
    game: &GameState,
    map: &LocalMap,
) -> String {
    let Some(interaction) = interactions.first() else {
        return "Interact".to_string();
    };
    let target_name = match &interaction.target {
        InteractionTarget::Npc(id) => game
            .npcs
            .iter()
            .find(|npc| npc.id == *id)
            .map(|npc| npc.name.clone()),
        InteractionTarget::Corpse(id) => game
            .corpses
            .iter()
            .find(|corpse| corpse.id == *id)
            .map(|corpse| corpse.former_name.clone()),
        InteractionTarget::PointOfInterest(id) => map
            .points_of_interest
            .iter()
            .find(|poi| poi.id == *id)
            .map(|poi| poi.title.clone()),
        InteractionTarget::Passage { destination_id, .. } => game
            .world
            .location_by_id(*destination_id)
            .map(|location| location.name.clone()),
        InteractionTarget::Door { .. } => Some("Door".to_string()),
        InteractionTarget::Encounter(id) => map
            .encounters
            .iter()
            .find(|encounter| encounter.id == *id)
            .map(|encounter| encounter.enemy_name.clone()),
    }
    .unwrap_or_else(|| "Interact".to_string());
    let target_count = interactions
        .iter()
        .map(|entry| entry.target.stable_key())
        .collect::<HashSet<_>>()
        .len();
    if target_count > 1 {
        format!("{target_name} (+{})", target_count - 1)
    } else {
        target_name
    }
}

fn exit_interaction_available(map: &LocalMap, position: Vec2, exit: &MapExit) -> bool {
    crate::interaction_actions::map_exit_interaction_available(map, (position.x, position.y), exit)
}

fn poi_interaction_available_for(
    map: &LocalMap,
    position: Vec2,
    poi: &crate::spatial::PointOfInterest,
) -> bool {
    crate::interaction_actions::point_of_interest_interaction_available(
        map,
        (position.x, position.y),
        poi,
    )
}

#[cfg(test)]
fn has_line_of_sight(map: &LocalMap, start: Vec2, target: Vec2) -> bool {
    crate::interaction_actions::has_clear_line_of_sight(
        map,
        (start.x, start.y),
        (target.x, target.y),
    )
}

#[cfg(test)]
fn advance_outdoor_position(
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    sampler: &mut GlobalSurfaceSampler,
    position: Vec2,
    direction: Vec2,
    delta_secs: f32,
    speed_pixels_per_second: f32,
) -> Vec2 {
    if !direction.is_finite()
        || direction.length_squared() == 0.0
        || !delta_secs.is_finite()
        || delta_secs <= 0.0
        || !speed_pixels_per_second.is_finite()
        || speed_pixels_per_second <= 0.0
    {
        return position;
    }

    let elapsed = delta_secs.min(MAX_MOVEMENT_FRAME_DELTA_SECONDS);
    let delta = direction * speed_pixels_per_second * elapsed;
    let max_axis_distance = delta.abs().max_element();
    if max_axis_distance <= f32::EPSILON {
        return position;
    }

    let steps = (max_axis_distance / MAX_MOVEMENT_STEP_DISTANCE)
        .ceil()
        .max(1.0) as usize;
    let step = delta / steps as f32;
    let mut result = position;

    for _ in 0..steps {
        let candidate_x = Vec2::new(result.x + step.x, result.y);
        if is_outdoor_position_walkable(map, surface, sampler, candidate_x, None)
            && can_cross_outdoor_position_edge(map, result, candidate_x)
        {
            result.x = candidate_x.x;
        }

        let candidate_y = Vec2::new(result.x, result.y + step.y);
        if is_outdoor_position_walkable(map, surface, sampler, candidate_y, None)
            && can_cross_outdoor_position_edge(map, result, candidate_y)
        {
            result.y = candidate_y.y;
        }
    }

    result
}

#[cfg(test)]
fn advance_position(
    map: &LocalMap,
    position: Vec2,
    world_units_per_pixel: Vec2,
    delta_secs: f32,
    speed_pixels_per_second: f32,
) -> Vec2 {
    if !world_units_per_pixel.is_finite()
        || world_units_per_pixel.length_squared() == 0.0
        || !delta_secs.is_finite()
        || delta_secs <= 0.0
        || !speed_pixels_per_second.is_finite()
        || speed_pixels_per_second <= 0.0
    {
        return position;
    }

    let elapsed = delta_secs.min(MAX_MOVEMENT_FRAME_DELTA_SECONDS);
    let delta = world_units_per_pixel * speed_pixels_per_second * elapsed;
    let max_axis_distance = delta.abs().max_element();
    if max_axis_distance <= f32::EPSILON {
        return position;
    }

    // Keep collision checks frequent enough that a slow frame cannot step over
    // a narrow blocked footprint. Axis-separated resolution still permits
    // sliding along walls and props.
    let steps = (max_axis_distance / MAX_MOVEMENT_STEP_DISTANCE)
        .ceil()
        .max(1.0) as usize;
    let step = delta / steps as f32;
    let mut result = position;

    for _ in 0..steps {
        let candidate_x = result.x + step.x;
        let candidate_x_position = Vec2::new(candidate_x, result.y);
        if is_position_walkable(map, candidate_x_position)
            && can_cross_position_edge(map, result, candidate_x_position)
        {
            result.x = candidate_x;
        }

        let candidate_y = result.y + step.y;
        let candidate_y_position = Vec2::new(result.x, candidate_y);
        if is_position_walkable(map, candidate_y_position)
            && can_cross_position_edge(map, result, candidate_y_position)
        {
            result.y = candidate_y;
        }
    }

    result
}

#[cfg(test)]
fn can_cross_outdoor_position_edge(map: &LocalMap, from: Vec2, to: Vec2) -> bool {
    let cell = |position: Vec2| -> Option<GridPosition> {
        if !position.is_finite()
            || position.x < 0.0
            || position.y < 0.0
            || position.x >= f32::from(map.width)
            || position.y >= f32::from(map.height)
        {
            return None;
        }

        Some(GridPosition {
            x: position.x.floor() as u16,
            y: position.y.floor() as u16,
        })
    };

    match (cell(from), cell(to)) {
        (Some(from), Some(to)) => from == to || map.can_cross_edge(from, to),
        _ => true,
    }
}

fn is_outdoor_position_walkable(
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    sampler: &mut GlobalSurfaceSampler,
    position: Vec2,
    global_position: Option<GlobalSpatialPosition>,
) -> bool {
    if !position.is_finite() {
        return false;
    }

    let radius = PLAYER_COLLISION_HALF_EXTENT;
    let offsets = [
        Vec2::ZERO,
        Vec2::new(-radius, 0.0),
        Vec2::new(radius, 0.0),
        Vec2::new(0.0, -radius),
        Vec2::new(0.0, radius),
        Vec2::new(-radius, -radius),
        Vec2::new(-radius, radius),
        Vec2::new(radius, -radius),
        Vec2::new(radius, radius),
    ];

    offsets.into_iter().all(|offset| {
        let sample_position = position + offset;
        if !sample_position.is_finite() {
            return false;
        }

        let inside_local_map = sample_position.x >= 0.0
            && sample_position.y >= 0.0
            && sample_position.x < f32::from(map.width)
            && sample_position.y < f32::from(map.height);
        if inside_local_map {
            let cell = GridPosition {
                x: sample_position.x.floor() as u16,
                y: sample_position.y.floor() as u16,
            };
            let Some(surface_sample) = surface.sample_at_tile(cell.x, cell.y) else {
                return false;
            };
            return surface_sample.water() == SurfaceWaterFeature::Land
                && map.is_walkable(cell)
                && !map.encounters.iter().any(|encounter| {
                    encounter.status == SpatialEncounterStatus::Active && encounter.position == cell
                });
        }

        let sample = if let Some(global) = global_position {
            let Some(delta_x_mm) = local_surface_offset_mm(offset.x) else {
                return false;
            };
            let Some(delta_z_mm) = local_surface_offset_mm(offset.y) else {
                return false;
            };
            let Some(x_mm) = global.x_mm.checked_add(delta_x_mm) else {
                return false;
            };
            let Some(z_mm) = global.z_mm.checked_add(delta_z_mm) else {
                return false;
            };
            sampler.sample_at_global_position(x_mm, z_mm)
        } else {
            global_surface_sample_at_local_position(surface, sampler, sample_position)
        };
        sample.is_some_and(|sample| sample.water() == SurfaceWaterFeature::Land)
    })
}

fn footstep_surface_for_outdoor_position(
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    sampler: &mut GlobalSurfaceSampler,
    biome: Option<Biome>,
    underground: bool,
    position: Vec2,
    global_position: Option<GlobalSpatialPosition>,
) -> FootstepSurface {
    let inside_local_map = position.x >= 0.0
        && position.y >= 0.0
        && position.x < f32::from(map.width)
        && position.y < f32::from(map.height);
    if inside_local_map {
        return footstep_surface_for_position(map, Some(surface), biome, underground, position);
    }

    let sample = global_position
        .and_then(|global| sampler.sample_at_global_position(global.x_mm, global.z_mm))
        .or_else(|| global_surface_sample_at_local_position(surface, sampler, position));
    let Some(sample) = sample else {
        return FootstepSurface::Stone;
    };
    let terrain = if sample.water() == SurfaceWaterFeature::Land {
        Terrain::Floor
    } else {
        Terrain::Water
    };
    footstep_surface_for_terrain(terrain, Some(sample.biome()), false)
}

#[cfg(test)]
fn can_cross_position_edge(map: &LocalMap, from: Vec2, to: Vec2) -> bool {
    let from_cell = GridPosition {
        x: from.x.floor().max(0.0) as u16,
        y: from.y.floor().max(0.0) as u16,
    };
    let to_cell = GridPosition {
        x: to.x.floor().max(0.0) as u16,
        y: to.y.floor().max(0.0) as u16,
    };
    from_cell == to_cell || map.can_cross_edge(from_cell, to_cell)
}

fn nearest_walkable_spawn_position(
    map: &LocalMap,
    preferred: GridPosition,
    mut is_walkable: impl FnMut(Vec2) -> bool,
) -> Option<Vec2> {
    let center = Vec2::new(f32::from(preferred.x) + 0.5, f32::from(preferred.y) + 0.5);
    if is_walkable(center) {
        return Some(center);
    }

    let max_distance = u32::from(map.width) + u32::from(map.height);
    for distance in 1..=max_distance {
        for y in 0..map.height {
            for x in 0..map.width {
                let cell_distance =
                    u32::from(x.abs_diff(preferred.x)) + u32::from(y.abs_diff(preferred.y));
                if cell_distance != distance {
                    continue;
                }
                let position = Vec2::new(f32::from(x) + 0.5, f32::from(y) + 0.5);
                if is_walkable(position) {
                    return Some(position);
                }
            }
        }
    }

    None
}

fn is_position_walkable(map: &LocalMap, position: Vec2) -> bool {
    let radius = PLAYER_COLLISION_HALF_EXTENT;
    let samples = [
        Vec2::ZERO,
        Vec2::new(-radius, 0.0),
        Vec2::new(radius, 0.0),
        Vec2::new(0.0, -radius),
        Vec2::new(0.0, radius),
        Vec2::new(-radius, -radius),
        Vec2::new(-radius, radius),
        Vec2::new(radius, -radius),
        Vec2::new(radius, radius),
    ];
    samples.into_iter().all(|offset| {
        let sample = position + offset;
        if sample.x < 0.0
            || sample.y < 0.0
            || sample.x >= f32::from(map.width)
            || sample.y >= f32::from(map.height)
        {
            return false;
        }
        let cell = GridPosition {
            x: sample.x.floor() as u16,
            y: sample.y.floor() as u16,
        };
        map.is_walkable(cell)
            && !map.encounters.iter().any(|encounter| {
                encounter.status == SpatialEncounterStatus::Active && encounter.position == cell
            })
    })
}

#[cfg(test)]
#[path = "../tests/unit/bevy_spatial.rs"]
mod tests;
