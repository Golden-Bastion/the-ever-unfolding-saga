//! Start-screen developer tools and isolated visual experimentation sessions.
//!
//! Character Lab reads the same merged campaign catalogue as gameplay and calls
//! the shared portrait compositor, keeping preview output on the gameplay path.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

use bevy::prelude::*;
use bevy::text::TextLayout;

use crate::benchmark::{
    summarize_samples, BenchmarkMemoryMetrics, BenchmarkMetrics, BenchmarkProfile,
    BenchmarkStagePlan, BenchmarkStageResult, BenchmarkWorkload,
};
use crate::bevy_interactions::{self, PortraitImageCache, PortraitSlotControl};
use crate::bevy_lifecycle::LifecycleState;
use crate::bevy_presentation::{
    self, BevyScreenRoot, GameplayInputQueue, NavigationState, ScreenId,
};
use crate::bevy_spatial::{self, SpatialExplorationState};
use crate::character_appearance::generate_character_portrait;
use crate::content::{loader::load_campaign_content_report, CharacterPartContent};
use crate::game_paths::GamePaths;
use crate::geography::routes::{RouteHeading, RouteProfile};
use crate::geography::{
    local_surface::{GlobalSurfaceSampler, LocalSurfaceMap, LOCAL_SURFACE_TILE_SIZE_MM},
    MacroCoordinate, MacroSpatialAddress, GEOGRAPHY_RULESET_VERSION,
};
use crate::input::InputEvent;
use crate::model::{GameState, RouteDirection, ThreatState, WorldGenerationMetadata, WorldRoute};
use crate::presentation::{CharacterPortraitLayerView, CharacterPortraitView};
use crate::spatial::{
    apply_authored_spatial_discoveries, configure_map_routes, ensure_spatial_entity_placements,
    generate_local_map_with_layout, generate_local_map_with_surface_and_crossings, DoorState,
    GridEdge, GridPosition, LocalMap, LocalMapConfig, MapExit, MapRouteDestination,
    PointOfInterest, SpatialDiscoveryDefinition, SpatialDoor, SpatialEntityKind,
    SpatialEntityPlacement, SpatialPropKind, SpatialRoom, Terrain,
};
use crate::spatial_character::{compose_rgba_layers, placeholder_layer_atlas};
use crate::spatial_chunks::{GlobalSpatialPosition, SPATIAL_CHUNK_EDGE_MM};
#[cfg(not(target_os = "android"))]
use crate::spatial_fixtures::load_spatial_fixture;
use crate::spatial_fixtures::{list_spatial_fixtures, save_spatial_fixture, SpatialFixtureEntry};
use crate::spatial_streaming::{
    SpatialAreaDescriptor, SpatialAreaStreamingConfig, SpatialAreaStreamingPlan,
    SurfaceChunkCoordinate, SurfaceChunkResidency, SurfaceChunkStreamingConfig,
    SurfaceChunkStreamingPlan, SurfaceHeightfieldChunk,
};

const CHARACTER_LAB_ACTIONS: &[(&str, &str)] = &[
    ("display", "Toggle selected layer visibility"),
    ("choice", "Randomize combination"),
    ("cancel", "Reset combination"),
    ("back", "Back to Developer Tools"),
];

const WORLD_LAB_ACTIONS: &[(&str, &str)] = &[
    ("back", "Decrease seed"),
    ("continue", "Increase seed"),
    ("display", "Cycle map dimensions"),
    ("choice", "Toggle spatial layout"),
    ("choice", "Cycle world location"),
    ("investigate", "Generate map"),
    ("edit", "Edit map"),
    ("explore", "Play-test map"),
    ("write", "Save / export fixture"),
    ("folder", "Browse / load fixtures"),
    ("cancel", "Reset settings"),
    ("back", "Back to Developer Tools"),
];

const WORLD_LAB_EDITOR_ACTIONS: &[(&str, &str)] = &[
    ("back", "Move cursor west"),
    ("continue", "Move cursor east"),
    ("back", "Move cursor north"),
    ("continue", "Move cursor south"),
    ("display", "Cycle selected terrain"),
    ("choice", "Cycle selected value or door state"),
    ("display", "Cycle editor tool"),
    ("investigate", "Place selected object"),
    ("explore", "Pick up / drop selected object"),
    ("cancel", "Remove selected object"),
    ("back", "Back to World Lab"),
];

const WORLD_LAB_SIZES: [(u16, u16); 3] = [(64, 48), (80, 56), (96, 64)];

const BENCHMARK_ACTIONS: &[(&str, &str); 5] = &[
    ("choice", "Next workload"),
    ("display", "Next profile"),
    ("explore", "Start / stop benchmark"),
    ("cancel", "Clear results"),
    ("back", "Back to Developer Tools"),
];

const BENCHMARK_ASSET_REFERENCES: [&str; 9] = [
    "spatial/terrain_floor.png",
    "spatial/terrain_ash.png",
    "spatial/terrain_rubble.png",
    "spatial/terrain_wall_top.png",
    "spatial/wall_face_left.png",
    "spatial/wall_face_right.png",
    "spatial/prop_pillar.png",
    "spatial/prop_table.png",
    "spatial/player_oathbound_animated.png",
];

fn benchmark_asset_references(scale: u8) -> &'static [&'static str] {
    match scale {
        1 => &BENCHMARK_ASSET_REFERENCES[..3],
        2 => &BENCHMARK_ASSET_REFERENCES[..6],
        _ => &BENCHMARK_ASSET_REFERENCES,
    }
}

fn lab_workspace_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        min_height: px(0),
        flex_basis: px(0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        flex_direction: FlexDirection::Row,
        column_gap: px(10),
        ..default()
    }
}

fn lab_panel_node() -> Node {
    Node {
        width: percent(50),
        height: percent(100),
        min_width: px(0),
        min_height: px(0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        padding: UiRect::all(px(8)),
        flex_direction: FlexDirection::Column,
        row_gap: px(5),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(4)),
        overflow: Overflow::scroll(),
        scrollbar_width: bevy_presentation::UI_GOTHIC_SCROLLBAR_TRACK_WIDTH_PX,
        ..default()
    }
}

fn spawn_world_lab_panel(commands: &mut Commands, parent: Entity) -> Entity {
    let panel = commands
        .spawn((
            bevy::input_focus::tab_navigation::TabGroup::modal(),
            bevy_presentation::TouchScrollablePanel,
            lab_panel_node(),
            bevy_presentation::UiSurface,
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE),
        ))
        .id();
    commands.entity(parent).add_child(panel);
    panel
}

fn spawn_world_lab_map_preview(
    commands: &mut Commands,
    panel: Entity,
    heading: &str,
    legend: &str,
    preview: Option<String>,
    empty_message: &str,
) {
    bevy_presentation::spawn_label(commands, panel, heading);
    if let Some(preview) = preview {
        bevy_presentation::spawn_muted_label(commands, panel, legend);
        let map_label = bevy_presentation::spawn_muted_label(commands, panel, preview);
        // Wrapping a character grid would change its dimensions and make the
        // map harder to read as a spatial preview.
        commands.entity(map_label).insert(TextLayout::no_wrap());
    } else {
        bevy_presentation::spawn_muted_label(commands, panel, empty_message);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorldLabOptions {
    seed: u64,
    size_index: usize,
    location_index: usize,
    shrine_layout: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum WorldLabEditorTool {
    #[default]
    Prop,
    PointOfInterest,
    Passage,
    Actor,
    Room,
    Door,
}

impl Default for WorldLabOptions {
    fn default() -> Self {
        Self {
            seed: 1,
            size_index: 0,
            location_index: 0,
            shrine_layout: false,
        }
    }
}

#[derive(Debug, Clone)]
struct CharacterLabSlot {
    name: String,
    parts: Vec<CharacterPartContent>,
    selected_part: usize,
    visible: bool,
}

#[derive(Debug, Clone)]
struct WorldLabFixtureEntry {
    path: PathBuf,
    name: String,
    details: String,
    map: Option<LocalMap>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
struct WorldLabActor {
    entity_id: u64,
    kind: SpatialEntityKind,
    label: String,
}

#[derive(Debug, Clone)]
struct WorldLabScenario {
    world: crate::model::World,
    location_id: u64,
    actors: Vec<WorldLabActor>,
}

impl From<SpatialFixtureEntry> for WorldLabFixtureEntry {
    fn from(entry: SpatialFixtureEntry) -> Self {
        Self {
            path: entry.path,
            name: entry.name,
            details: entry.details,
            map: entry.map,
            error: entry.error,
        }
    }
}

#[derive(Default)]
struct BenchmarkLabState {
    workload: BenchmarkWorkload,
    profile: BenchmarkProfile,
    run: Option<BenchmarkRun>,
    message: Option<String>,
    original_camera_scale: Option<Vec3>,
}

struct BenchmarkRun {
    workload: BenchmarkWorkload,
    profile: BenchmarkProfile,
    stages: Vec<BenchmarkStagePlan>,
    stage_index: usize,
    warmups_remaining: usize,
    completed_samples: usize,
    iteration: u64,
    workload_samples_ns: Vec<u64>,
    frame_samples_ns: Vec<u64>,
    results: Vec<BenchmarkStageResult>,
    started_at: Instant,
    scene_setup_ns: Option<u64>,
    memory_baseline_bytes: Option<u64>,
    memory_peak_bytes: Option<u64>,
    memory_final_bytes: Option<u64>,
    complete: bool,
}

impl BenchmarkRun {
    fn new(workload: BenchmarkWorkload, profile: BenchmarkProfile) -> Self {
        let mut stages = profile.stage_plans();
        if workload == BenchmarkWorkload::SpatialSceneRendering {
            // Discard the first rendered frame, which builds the production scene.
            for stage in &mut stages {
                stage.warmup_samples += 1;
            }
        }
        let warmups_remaining = stages.first().map_or(0, |stage| stage.warmup_samples);
        Self {
            workload,
            profile,
            stages,
            stage_index: 0,
            warmups_remaining,
            completed_samples: 0,
            iteration: 0,
            workload_samples_ns: Vec::new(),
            frame_samples_ns: Vec::new(),
            results: Vec::new(),
            started_at: Instant::now(),
            scene_setup_ns: None,
            memory_baseline_bytes: None,
            memory_peak_bytes: None,
            memory_final_bytes: None,
            complete: false,
        }
    }
}

#[derive(Component)]
struct CharacterLabRoot;

#[derive(Component)]
struct CharacterLabWorkspace;

#[derive(Component)]
struct CharacterLabViewerHost;

#[derive(Component)]
struct CharacterLabControlsHost;

#[derive(Resource, Default)]
struct DeveloperToolsState {
    slots: Vec<CharacterLabSlot>,
    selected_slot: usize,
    seed: u64,
    load_warnings: Vec<String>,
    world_lab: WorldLabOptions,
    world_lab_generated_options: Option<WorldLabOptions>,
    world_lab_status: Option<String>,
    world_lab_cursor: Option<GridPosition>,
    world_lab_prop_kind: Option<SpatialPropKind>,
    world_lab_editor_tool: WorldLabEditorTool,
    world_lab_held_prop: Option<String>,
    world_lab_held_point_of_interest: Option<String>,
    world_lab_held_passage: Option<String>,
    world_lab_held_actor: Option<(u64, SpatialEntityKind)>,
    world_lab_destination_index: usize,
    world_lab_actor_index: usize,
    world_lab_room_index: usize,
    world_lab_door_state: DoorState,
    world_lab_scenario: Option<WorldLabScenario>,
    world_lab_fixtures: Vec<WorldLabFixtureEntry>,
    benchmark_lab: BenchmarkLabState,
    dirty: bool,
    rendered_screen: Option<ScreenId>,
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<DeveloperToolsState>()
        .add_systems(Startup, initialize)
        .add_systems(
            Update,
            (
                developer_tools_input,
                advance_benchmark,
                cleanup_benchmark_scene,
                render_if_active,
            )
                .chain(),
        );
}

fn initialize(mut state: ResMut<DeveloperToolsState>) {
    let report = load_campaign_content_report();
    state.slots = build_slots(report.content.character_parts);
    state.load_warnings = report.warnings;
    state.selected_slot = 0;
    state.seed = 0;
    state.dirty = true;
}

fn build_slots(parts: Vec<CharacterPartContent>) -> Vec<CharacterLabSlot> {
    let mut grouped = BTreeMap::<String, Vec<CharacterPartContent>>::new();
    for part in parts.into_iter().filter(|part| {
        part.selection != crate::content::CharacterPartSelection::SpatialAppearance
            && !part.asset.trim().is_empty()
    }) {
        grouped.entry(part.slot.clone()).or_default().push(part);
    }

    let mut slots = grouped
        .into_iter()
        .map(|(name, mut parts)| {
            parts.sort_by(|left, right| {
                left.id
                    .cmp(&right.id)
                    .then_with(|| left.asset.cmp(&right.asset))
            });
            CharacterLabSlot {
                name,
                parts,
                selected_part: 0,
                visible: true,
            }
        })
        .collect::<Vec<_>>();
    slots.sort_by(|left, right| {
        crate::bevy_interactions::portrait_slot_order_rank(&left.name)
            .cmp(&crate::bevy_interactions::portrait_slot_order_rank(
                &right.name,
            ))
            .then_with(|| left.name.cmp(&right.name))
    });
    slots
}

fn build_preview_portrait(slots: &[CharacterLabSlot]) -> CharacterPortraitView {
    let mut layers = slots
        .iter()
        .filter(|slot| slot.visible)
        .filter_map(|slot| slot.parts.get(slot.selected_part))
        .filter(|part| !part.asset.trim().is_empty())
        .map(|part| CharacterPortraitLayerView {
            id: part.id.clone(),
            slot: part.slot.clone(),
            asset: part.asset.clone(),
            layer: part.layer,
        })
        .collect::<Vec<_>>();

    layers.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    CharacterPortraitView { layers }
}

fn cycle_index(current: usize, len: usize, direction: isize) -> usize {
    if len == 0 {
        return 0;
    }
    match direction.cmp(&0) {
        std::cmp::Ordering::Less => {
            if current == 0 || current >= len {
                len - 1
            } else {
                current - 1
            }
        }
        std::cmp::Ordering::Greater => {
            if current >= len - 1 {
                0
            } else {
                current + 1
            }
        }
        std::cmp::Ordering::Equal => current.min(len - 1),
    }
}

fn character_lab_control_target(selected: usize, slot_count: usize) -> Option<(usize, isize)> {
    let control_count = slot_count.saturating_mul(2);
    (selected < control_count).then(|| {
        let control = selected / 2;
        (control, if selected.is_multiple_of(2) { -1 } else { 1 })
    })
}

fn character_lab_action_count(slot_count: usize) -> usize {
    slot_count
        .saturating_mul(2)
        .saturating_add(CHARACTER_LAB_ACTIONS.len())
}

fn cycle_slot_part(state: &mut DeveloperToolsState, slot_index: usize, direction: isize) {
    let Some(slot) = state.slots.get_mut(slot_index) else {
        return;
    };
    state.selected_slot = slot_index;
    let choice_count =
        crate::character_appearance::appearance_slot_choice_count(&slot.name, slot.parts.len());
    slot.selected_part = cycle_index(slot.selected_part, choice_count, direction);
    state.dirty = true;
}

fn randomize_combination(state: &mut DeveloperToolsState) {
    let parts = state
        .slots
        .iter()
        .flat_map(|slot| slot.parts.iter().cloned())
        .collect::<Vec<_>>();
    if parts.is_empty() {
        return;
    }

    state.seed = state.seed.wrapping_add(1);
    let generated = generate_character_portrait(&parts, state.seed, &[]);
    for slot in &mut state.slots {
        if let Some(layer) = generated.iter().find(|layer| layer.slot == slot.name) {
            if let Some(index) = slot.parts.iter().position(|part| part.id == layer.id) {
                slot.selected_part = index;
            }
        } else if crate::character_appearance::appearance_slot_has_none_choice(&slot.name)
            && !slot.parts.is_empty()
        {
            slot.selected_part = slot.parts.len();
        }
    }
    state.dirty = true;
}

fn reset_combination(state: &mut DeveloperToolsState) {
    for slot in &mut state.slots {
        slot.selected_part = 0;
        slot.visible = true;
    }
    state.selected_slot = 0;
    state.seed = 0;
    state.dirty = true;
}

fn generate_world_lab_game(seed: u64) -> GameState {
    let content = load_campaign_content_report().content;
    let config = crate::procedural::WorldGenerationConfig::default();
    let mut world = crate::procedural::generate_world("World Lab", seed, config);
    world.generation = Some(WorldGenerationMetadata {
        seed,
        region_count: config.region_count,
        location_count: config.location_count,
        extra_edges: config.extra_edges,
        geography_ruleset_version: crate::geography::GEOGRAPHY_RULESET_VERSION,
    });
    crate::procedural::place_authored_content(&mut world, &content);
    let character = world.spawn_character("World Lab Tester".into(), "Observer".into());
    let mut game = GameState {
        world,
        character,
        threat: ThreatState::default(),
        corpses: Vec::new(),
        factions: Vec::new(),
        npcs: Vec::new(),
        quests: Vec::new(),
        last_announced_location_id: None,
        rng_state: seed,
        campaign_content: Some(content),
    };
    crate::game::world::bootstrap_campaign_content(&mut game);
    game
}

fn world_lab_actor_catalog(game: &GameState, location_id: u64) -> Vec<WorldLabActor> {
    let mut actors = game
        .npcs
        .iter()
        .filter(|npc| npc.location_id == location_id)
        .map(|npc| WorldLabActor {
            entity_id: npc.id,
            kind: SpatialEntityKind::Npc,
            label: format!("{} - {}", npc.name, npc.title),
        })
        .collect::<Vec<_>>();
    actors.extend(
        game.corpses
            .iter()
            .filter(|corpse| corpse.location_id == location_id && !corpse.inventory.is_empty())
            .map(|corpse| WorldLabActor {
                entity_id: corpse.id,
                kind: SpatialEntityKind::Corpse,
                label: format!("Remains of {}", corpse.former_name),
            }),
    );
    actors.sort_by_key(|actor| actor.entity_id);
    actors
}

fn generate_world_lab_session(options: WorldLabOptions) -> (LocalMap, WorldLabScenario) {
    let game = generate_world_lab_game(options.seed);
    let location_index = options
        .location_index
        .min(game.world.locations.len().saturating_sub(1));
    let location = game.world.locations[location_index].clone();
    let (width, height) = WORLD_LAB_SIZES[options.size_index.min(WORLD_LAB_SIZES.len() - 1)];
    let layout = if options.shrine_layout {
        Some("shrine_chamber")
    } else {
        location.spatial_layout.as_deref()
    };
    let mut map = generate_local_map_with_layout(
        options.seed,
        format!("location.{}", location.id),
        LocalMapConfig { width, height },
        layout,
    );
    let map_routes = game
        .world
        .routes_from(location.id)
        .map(|(route, target_location_id)| {
            let geography = route.geography.as_ref();
            let profile = geography
                .map(|geography| geography.profile)
                .filter(|profile| *profile != RouteProfile::Unavailable);
            let preferred_side = geography
                .and_then(|geography| geography.heading_from(route.location_a_id == location.id))
                .map(|heading| match heading {
                    RouteHeading::North => crate::spatial::MapExitSide::North,
                    RouteHeading::East => crate::spatial::MapExitSide::East,
                    RouteHeading::South => crate::spatial::MapExitSide::South,
                    RouteHeading::West => crate::spatial::MapExitSide::West,
                });
            MapRouteDestination {
                route_id: route.id.clone(),
                target_location_id,
                profile,
                preferred_side,
                preferred_edge_offset_q16: None,
                frontier_id: None,
            }
        })
        .collect::<Vec<_>>();
    configure_map_routes(&mut map, &map_routes);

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
    apply_authored_spatial_discoveries(&mut map, &discoveries);

    let actors = world_lab_actor_catalog(&game, location.id);
    let actor_refs = actors
        .iter()
        .map(|actor| (actor.entity_id, actor.kind))
        .collect::<Vec<_>>();
    ensure_spatial_entity_placements(&mut map, &actor_refs);

    let scenario = WorldLabScenario {
        world: game.world.clone(),
        location_id: location.id,
        actors,
    };
    (map, scenario)
}

#[cfg(test)]
fn generate_world_lab_map(options: WorldLabOptions) -> LocalMap {
    generate_world_lab_session(options).0
}

fn restore_world_lab_scenario(map: &LocalMap) -> Option<WorldLabScenario> {
    let location_id = map
        .location_id
        .strip_prefix("location.")?
        .parse::<u64>()
        .ok()?;
    let game = generate_world_lab_game(map.seed);
    game.world.location_by_id(location_id)?;

    let mut scenario = WorldLabScenario {
        world: game.world.clone(),
        location_id,
        actors: world_lab_actor_catalog(&game, location_id),
    };
    let valid_destinations = scenario
        .world
        .locations
        .iter()
        .map(|location| location.id)
        .filter(|id| *id != location_id)
        .collect::<Vec<_>>();
    scenario
        .world
        .routes
        .retain(|route| route.location_a_id != location_id && route.location_b_id != location_id);
    for exit in map
        .exits
        .iter()
        .filter(|exit| valid_destinations.contains(&exit.target_location_id))
    {
        let route_id = exit.route_id.clone().unwrap_or_else(|| {
            format!(
                "route.world_lab.restored.{}.{}",
                location_id.min(exit.target_location_id),
                location_id.max(exit.target_location_id)
            )
        });
        if scenario.world.route_by_id(&route_id).is_none() {
            scenario.world.add_route(WorldRoute::new(
                route_id,
                location_id,
                exit.target_location_id,
                RouteDirection::Bidirectional,
            ));
        }
    }
    scenario.world.rebuild_location_exit_cache();
    Some(scenario)
}

fn world_lab_map_preview(map: &LocalMap) -> String {
    world_lab_map_preview_with_cursor(map, None, None, None)
}

fn world_lab_map_preview_with_cursor(
    map: &LocalMap,
    cursor: Option<GridPosition>,
    held_prop_id: Option<&str>,
    held_point_of_interest_id: Option<&str>,
) -> String {
    world_lab_map_preview_with_all_holds(
        map,
        cursor,
        held_prop_id,
        held_point_of_interest_id,
        None,
        None,
    )
}

fn world_lab_map_preview_with_all_holds(
    map: &LocalMap,
    cursor: Option<GridPosition>,
    held_prop_id: Option<&str>,
    held_point_of_interest_id: Option<&str>,
    held_passage_id: Option<&str>,
    held_actor_id: Option<u64>,
) -> String {
    let mut preview = String::with_capacity(usize::from(map.width) * (usize::from(map.height) + 1));
    for y in 0..map.height {
        for x in 0..map.width {
            let position = GridPosition { x, y };
            let marker = if cursor == Some(position) {
                'X'
            } else if position == map.entry {
                '@'
            } else if let Some(point) = map
                .points_of_interest
                .iter()
                .find(|point| point.position == position)
            {
                if held_point_of_interest_id == Some(point.id.as_str()) {
                    'Q'
                } else {
                    '?'
                }
            } else if let Some(exit) = map.exits.iter().find(|exit| exit.position == position) {
                if held_passage_id == Some(exit.id.as_str()) {
                    'D'
                } else {
                    'E'
                }
            } else if let Some(actor) = map
                .interactables
                .iter()
                .find(|actor| actor.position == position)
            {
                if held_actor_id == Some(actor.entity_id) {
                    'A'
                } else {
                    match actor.kind {
                        SpatialEntityKind::Npc => 'N',
                        SpatialEntityKind::Corpse => 'C',
                    }
                }
            } else if let Some(prop) = map
                .props
                .iter()
                .find(|prop| prop.footprint_contains(position, map.width))
            {
                if held_prop_id == Some(prop.id.as_str()) {
                    'H'
                } else {
                    'P'
                }
            } else {
                match map.terrain_at(position).unwrap_or(Terrain::Wall) {
                    Terrain::Floor => '.',
                    Terrain::Ash => ':',
                    Terrain::Rubble => '%',
                    Terrain::Sand => ',',
                    Terrain::Water => '~',
                    Terrain::Ford => ';',
                    Terrain::Bridge => '=',
                    Terrain::Wall => '#',
                }
            };
            preview.push(marker);
        }
        if y + 1 < map.height {
            preview.push('\n');
        }
    }
    preview
}

fn world_lab_terrain_name(terrain: Terrain) -> &'static str {
    match terrain {
        Terrain::Floor => "Floor",
        Terrain::Ash => "Ash",
        Terrain::Rubble => "Rubble",
        Terrain::Sand => "Sand",
        Terrain::Water => "Water",
        Terrain::Ford => "Ford",
        Terrain::Bridge => "Bridge",
        Terrain::Wall => "Wall",
    }
}

fn world_lab_prop_name(kind: SpatialPropKind) -> &'static str {
    match kind {
        SpatialPropKind::Pillar => "Pillar",
        SpatialPropKind::Table => "Table",
    }
}

fn world_lab_editor_tool_name(tool: WorldLabEditorTool) -> &'static str {
    match tool {
        WorldLabEditorTool::Prop => "Prop",
        WorldLabEditorTool::PointOfInterest => "Point of Interest",
        WorldLabEditorTool::Passage => "Passage",
        WorldLabEditorTool::Actor => "Actor",
        WorldLabEditorTool::Room => "Room",
        WorldLabEditorTool::Door => "Door",
    }
}

fn cycle_world_lab_editor_tool(state: &mut DeveloperToolsState) {
    if state.world_lab_held_prop.is_some()
        || state.world_lab_held_point_of_interest.is_some()
        || state.world_lab_held_passage.is_some()
        || state.world_lab_held_actor.is_some()
    {
        state.world_lab_status = Some("Drop the held object before switching editor tools.".into());
        return;
    }
    state.world_lab_editor_tool = match state.world_lab_editor_tool {
        WorldLabEditorTool::Prop => WorldLabEditorTool::PointOfInterest,
        WorldLabEditorTool::PointOfInterest => WorldLabEditorTool::Passage,
        WorldLabEditorTool::Passage => WorldLabEditorTool::Actor,
        WorldLabEditorTool::Actor => WorldLabEditorTool::Room,
        WorldLabEditorTool::Room => WorldLabEditorTool::Door,
        WorldLabEditorTool::Door => WorldLabEditorTool::Prop,
    };
    state.world_lab_status = Some(format!(
        "Editor tool set to {}.",
        world_lab_editor_tool_name(state.world_lab_editor_tool)
    ));
}

fn world_lab_cursor(state: &DeveloperToolsState, map: &LocalMap) -> GridPosition {
    state
        .world_lab_cursor
        .filter(|position| map.contains(*position))
        .unwrap_or(map.entry)
}

fn move_world_lab_cursor(
    state: &mut DeveloperToolsState,
    spatial: &SpatialExplorationState,
    dx: i32,
    dy: i32,
) {
    let Some(map) = bevy_spatial::sandbox_map(spatial) else {
        return;
    };
    let current = world_lab_cursor(state, map);
    state.world_lab_cursor = Some(GridPosition {
        x: (i32::from(current.x) + dx).clamp(0, i32::from(map.width - 1)) as u16,
        y: (i32::from(current.y) + dy).clamp(0, i32::from(map.height - 1)) as u16,
    });
}

fn cycle_world_lab_terrain(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let Some(map) = bevy_spatial::sandbox_map_mut(spatial) else {
        state.world_lab_status = Some("No editable temporary map is available.".into());
        return;
    };
    let Some(current) = map.terrain_at(position) else {
        state.world_lab_status = Some("The selected map cell is outside the map.".into());
        return;
    };
    let next = match current {
        Terrain::Floor => Terrain::Sand,
        Terrain::Sand => Terrain::Ash,
        Terrain::Ash => Terrain::Rubble,
        Terrain::Rubble => Terrain::Water,
        Terrain::Water => Terrain::Ford,
        Terrain::Ford => Terrain::Bridge,
        Terrain::Bridge => Terrain::Wall,
        Terrain::Wall => Terrain::Floor,
    };
    if map.set_terrain_for_editor(position, next) {
        state.world_lab_status = Some(format!(
            "Changed ({}, {}) to {}.",
            position.x,
            position.y,
            world_lab_terrain_name(next)
        ));
    } else {
        state.world_lab_status = Some(
            "That cell is reserved for an entry, actor, passage, discovery, room, or prop.".into(),
        );
    }
}

fn next_world_lab_prop_id(map: &LocalMap) -> String {
    for index in 1_u64.. {
        let id = format!("{}.editor_prop.{index}", map.location_id);
        if !map.props.iter().any(|prop| prop.id == id) {
            return id;
        }
    }
    unreachable!("the prop ID sequence is bounded by available memory");
}

fn place_world_lab_prop(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    if state.world_lab_held_prop.is_some() {
        state.world_lab_status = Some("Drop the held prop before placing another.".into());
        return;
    }
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let kind = state.world_lab_prop_kind.unwrap_or(SpatialPropKind::Pillar);
    let placed = if let Some(map) = bevy_spatial::sandbox_map_mut(spatial) {
        let id = next_world_lab_prop_id(map);
        map.place_prop(id, kind, position)
    } else {
        false
    };
    state.world_lab_status = Some(if placed {
        format!(
            "Placed {} at ({}, {}).",
            world_lab_prop_name(kind),
            position.x,
            position.y
        )
    } else {
        "The prop needs a clear, walkable footprint away from reserved cells.".into()
    });
}

fn pick_up_or_drop_world_lab_prop(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    if let Some(held_id) = state.world_lab_held_prop.clone() {
        let moved = bevy_spatial::sandbox_map_mut(spatial)
            .is_some_and(|map| map.move_prop(&held_id, position));
        if moved {
            state.world_lab_held_prop = None;
            state.world_lab_held_point_of_interest = None;
            state.world_lab_status =
                Some(format!("Moved prop to ({}, {}).", position.x, position.y));
        } else {
            state.world_lab_status =
                Some("The prop cannot fit there; choose a clear walkable footprint.".into());
        }
        return;
    }
    let selected = bevy_spatial::sandbox_map(spatial).and_then(|map| {
        map.props
            .iter()
            .find(|prop| prop.footprint_contains(position, map.width))
            .map(|prop| (prop.id.clone(), prop.kind, prop.position))
    });
    if let Some((id, kind, origin)) = selected {
        state.world_lab_held_prop = Some(id);
        state.world_lab_status = Some(format!(
            "Holding {} from ({}, {}). Move the cursor, then choose Pick up / drop prop.",
            world_lab_prop_name(kind),
            origin.x,
            origin.y
        ));
    } else {
        state.world_lab_status = Some("There is no prop under the selected cell.".into());
    }
}

fn remove_world_lab_prop(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let removed =
        bevy_spatial::sandbox_map_mut(spatial).and_then(|map| map.remove_prop_at(position));
    if let Some(prop) = removed {
        if state.world_lab_held_prop.as_deref() == Some(prop.id.as_str()) {
            state.world_lab_held_prop = None;
            state.world_lab_held_point_of_interest = None;
        }
        state.world_lab_status = Some(format!("Removed {}.", world_lab_prop_name(prop.kind)));
    } else {
        state.world_lab_status = Some("There is no prop under the selected cell.".into());
    }
}

fn next_world_lab_point_of_interest_id(map: &LocalMap) -> String {
    for index in 1_u64.. {
        let id = format!("{}.editor_poi.{index}", map.location_id);
        if !map.points_of_interest.iter().any(|point| point.id == id) {
            return id;
        }
    }
    unreachable!("the point-of-interest ID sequence is bounded by available memory");
}

fn place_world_lab_point_of_interest(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let placed = if let Some(map) = bevy_spatial::sandbox_map_mut(spatial) {
        let id = next_world_lab_point_of_interest_id(map);
        let ordinal = id.rsplit('.').next().unwrap_or("1").to_string();
        map.place_point_of_interest(PointOfInterest {
            id,
            position,
            title: format!("World Lab Discovery {ordinal}"),
            description: "A temporary point of interest authored in World Lab.".into(),
            discovered: false,
            interacted: false,
            prerequisites: Vec::new(),
            any_prerequisites: Vec::new(),
            conclusion_prerequisites: Vec::new(),
        })
    } else {
        false
    };
    state.world_lab_status = Some(if placed {
        format!(
            "Placed a World Lab discovery at ({}, {}).",
            position.x, position.y
        )
    } else {
        "A discovery needs a free, walkable cell away from entries, passages, actors, other discoveries, and props.".into()
    });
}

fn place_world_lab_room(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let room_id = bevy_spatial::sandbox_map(spatial).map(|map| {
        format!(
            "{}.editor_room.{}",
            map.location_id,
            state.world_lab_room_index + 1
        )
    });
    let Some(room_id) = room_id else {
        state.world_lab_status = Some("No editable map is available.".into());
        return;
    };

    let success = bevy_spatial::sandbox_map_mut(spatial).is_some_and(|map| {
        if !map.is_walkable(position) || map.room_at(position).is_some() {
            return false;
        }
        if let Some(room) = map.rooms.iter_mut().find(|room| room.id == room_id) {
            room.cells.push(position);
        } else {
            map.rooms.push(SpatialRoom {
                id: room_id.clone(),
                cells: vec![position],
            });
        }
        true
    });
    state.world_lab_status = Some(if success {
        format!("Assigned ({}, {}) to {}.", position.x, position.y, room_id)
    } else {
        "Room cells must be walkable and cannot already belong to another room.".into()
    });
}

fn place_world_lab_door(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let result = bevy_spatial::sandbox_map_mut(spatial).and_then(|map| {
        let neighbours = [
            GridPosition {
                x: position.x.saturating_add(1),
                y: position.y,
            },
            GridPosition {
                x: position.x,
                y: position.y.saturating_add(1),
            },
        ];
        let (edge, room_a, room_b) = neighbours.into_iter().find_map(|neighbour| {
            let edge = GridEdge::new(position, neighbour)?;
            let room_a = map.room_at(edge.a)?.id.clone();
            let room_b = map.room_at(edge.b)?.id.clone();
            (room_a != room_b && !map.doors.iter().any(|door| door.edge == edge))
                .then_some((edge, room_a, room_b))
        })?;
        let id = (1_u64..)
            .map(|index| format!("{}.editor_door.{index}", map.location_id))
            .find(|id| !map.doors.iter().any(|door| door.id == *id))?;
        map.doors.push(SpatialDoor {
            id: id.clone(),
            edge,
            room_a,
            room_b,
            state: state.world_lab_door_state,
        });
        Some(id)
    });
    state.world_lab_status = Some(
        result
            .map(|id| format!("Placed {id} on an available east/south room boundary."))
            .unwrap_or_else(|| {
                "A door needs an unused east or south edge between cells assigned to different rooms."
                    .into()
            }),
    );
}

fn remove_world_lab_room_cell(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let removed = bevy_spatial::sandbox_map_mut(spatial).and_then(|map| {
        let room_index = map
            .rooms
            .iter()
            .position(|room| room.cells.contains(&position))?;
        map.rooms[room_index].cells.retain(|cell| *cell != position);
        map.doors
            .retain(|door| door.edge.a != position && door.edge.b != position);
        let id = map.rooms[room_index].id.clone();
        if map.rooms[room_index].cells.is_empty() {
            map.rooms.remove(room_index);
            map.doors
                .retain(|door| door.room_a != id && door.room_b != id);
        }
        Some(id)
    });
    state.world_lab_status = Some(
        removed
            .map(|id| format!("Removed ({}, {}) from {id}.", position.x, position.y))
            .unwrap_or_else(|| "The selected cell does not belong to a room.".into()),
    );
}

fn remove_world_lab_door(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let removed = bevy_spatial::sandbox_map_mut(spatial).and_then(|map| {
        let edges = [
            GridPosition {
                x: position.x.saturating_add(1),
                y: position.y,
            },
            GridPosition {
                x: position.x,
                y: position.y.saturating_add(1),
            },
        ]
        .into_iter()
        .filter_map(|neighbour| GridEdge::new(position, neighbour))
        .collect::<Vec<_>>();
        let index = map
            .doors
            .iter()
            .position(|door| edges.contains(&door.edge))?;
        Some(map.doors.remove(index).id)
    });
    state.world_lab_status = Some(
        removed
            .map(|id| format!("Removed {id}."))
            .unwrap_or_else(|| {
                "There is no door on an east/south edge of the selected cell.".into()
            }),
    );
}

fn place_world_lab_object(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    if state.world_lab_held_prop.is_some()
        || state.world_lab_held_point_of_interest.is_some()
        || state.world_lab_held_passage.is_some()
        || state.world_lab_held_actor.is_some()
    {
        state.world_lab_status = Some("Drop the held object before placing another.".into());
        return;
    }
    match state.world_lab_editor_tool {
        WorldLabEditorTool::Prop => place_world_lab_prop(state, spatial),
        WorldLabEditorTool::PointOfInterest => place_world_lab_point_of_interest(state, spatial),
        WorldLabEditorTool::Passage => place_world_lab_passage(state, spatial),
        WorldLabEditorTool::Actor => place_world_lab_actor(state, spatial),
        WorldLabEditorTool::Room => place_world_lab_room(state, spatial),
        WorldLabEditorTool::Door => place_world_lab_door(state, spatial),
    }
}

fn pick_up_or_drop_world_lab_point_of_interest(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    if let Some(id) = state.world_lab_held_point_of_interest.clone() {
        let moved = bevy_spatial::sandbox_map_mut(spatial)
            .is_some_and(|map| map.move_point_of_interest(&id, position));
        if moved {
            state.world_lab_held_point_of_interest = None;
            state.world_lab_status = Some(format!(
                "Moved the World Lab discovery to ({}, {}).",
                position.x, position.y
            ));
        } else {
            state.world_lab_status =
                Some("The discovery cannot move there; choose a free, walkable cell.".into());
        }
        return;
    }

    let selected = bevy_spatial::sandbox_map(spatial).and_then(|map| {
        map.points_of_interest
            .iter()
            .find(|point| point.position == position)
            .map(|point| (point.id.clone(), point.title.clone()))
    });
    if let Some((id, title)) = selected {
        state.world_lab_held_point_of_interest = Some(id);
        state.world_lab_status = Some(format!(
            "Holding {title} from ({}, {}). Move the cursor, then choose Pick up / drop selected object.",
            position.x, position.y
        ));
    } else {
        state.world_lab_status =
            Some("There is no point of interest under the selected cell.".into());
    }
}

fn pick_up_or_drop_world_lab_object(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    match state.world_lab_editor_tool {
        WorldLabEditorTool::Prop => pick_up_or_drop_world_lab_prop(state, spatial),
        WorldLabEditorTool::PointOfInterest => {
            pick_up_or_drop_world_lab_point_of_interest(state, spatial)
        }
        WorldLabEditorTool::Passage => pick_up_or_drop_world_lab_passage(state, spatial),
        WorldLabEditorTool::Actor => pick_up_or_drop_world_lab_actor(state, spatial),
        WorldLabEditorTool::Room | WorldLabEditorTool::Door => {
            state.world_lab_status =
                Some("Room and door topology is edited directly at the selected cells.".into());
        }
    }
}

fn world_lab_destinations(state: &DeveloperToolsState) -> Vec<(u64, String)> {
    let Some(scenario) = state.world_lab_scenario.as_ref() else {
        return Vec::new();
    };
    scenario
        .world
        .locations
        .iter()
        .filter(|location| {
            location.id != scenario.location_id
                && !scenario
                    .world
                    .has_route_between(scenario.location_id, location.id)
        })
        .map(|location| (location.id, location.name.clone()))
        .collect()
}

fn selected_world_lab_destination(state: &DeveloperToolsState) -> Option<(u64, String)> {
    let destinations = world_lab_destinations(state);
    if destinations.is_empty() {
        return None;
    }
    destinations
        .get(state.world_lab_destination_index % destinations.len())
        .cloned()
}

fn selected_world_lab_actor(state: &DeveloperToolsState) -> Option<WorldLabActor> {
    let actors = &state.world_lab_scenario.as_ref()?.actors;
    if actors.is_empty() {
        return None;
    }
    actors
        .get(state.world_lab_actor_index % actors.len())
        .cloned()
}

fn cycle_world_lab_selected_value(state: &mut DeveloperToolsState) {
    match state.world_lab_editor_tool {
        WorldLabEditorTool::Prop => {
            state.world_lab_prop_kind = Some(
                match state.world_lab_prop_kind.unwrap_or(SpatialPropKind::Pillar) {
                    SpatialPropKind::Pillar => SpatialPropKind::Table,
                    SpatialPropKind::Table => SpatialPropKind::Pillar,
                },
            );
            let kind = state.world_lab_prop_kind.unwrap_or(SpatialPropKind::Pillar);
            state.world_lab_status =
                Some(format!("Prop type set to {}.", world_lab_prop_name(kind)));
        }
        WorldLabEditorTool::PointOfInterest => {
            state.world_lab_status = Some(
                "Point of interest details are editable through the fixture format; placement uses the default temporary discovery.".into(),
            );
        }
        WorldLabEditorTool::Passage => {
            let count = world_lab_destinations(state).len();
            if count == 0 {
                state.world_lab_status = Some(
                    "Every connected world location already has a passage, or no destination is available.".into(),
                );
            } else {
                state.world_lab_destination_index = (state.world_lab_destination_index + 1) % count;
                let (_, name) =
                    selected_world_lab_destination(state).expect("destination count is non-zero");
                state.world_lab_status = Some(format!("Passage destination set to {name}."));
            }
        }
        WorldLabEditorTool::Actor => {
            let count = state
                .world_lab_scenario
                .as_ref()
                .map(|scenario| scenario.actors.len())
                .unwrap_or(0);
            if count == 0 {
                state.world_lab_status =
                    Some("No NPC or searchable remains exist at this world location.".into());
            } else {
                state.world_lab_actor_index = (state.world_lab_actor_index + 1) % count;
                let actor = selected_world_lab_actor(state).expect("actor count is non-zero");
                state.world_lab_status = Some(format!("Actor set to {}.", actor.label));
            }
        }
        WorldLabEditorTool::Room => {
            state.world_lab_room_index = (state.world_lab_room_index + 1) % 2;
            state.world_lab_status = Some(format!(
                "Room group set to {}.",
                state.world_lab_room_index + 1
            ));
        }
        WorldLabEditorTool::Door => {
            state.world_lab_door_state = match state.world_lab_door_state {
                DoorState::Open => DoorState::Closed,
                DoorState::Closed => DoorState::Locked,
                DoorState::Locked => DoorState::Open,
            };
            state.world_lab_status = Some(format!(
                "New door state set to {:?}.",
                state.world_lab_door_state
            ));
        }
    }
}

fn link_world_lab_locations(state: &mut DeveloperToolsState, target_id: u64, route_id: &str) {
    let Some(scenario) = state.world_lab_scenario.as_mut() else {
        return;
    };
    let source_location_id = scenario.location_id;
    if scenario.world.route_by_id(route_id).is_none() {
        scenario.world.add_route(WorldRoute::new(
            route_id,
            source_location_id,
            target_id,
            RouteDirection::Bidirectional,
        ));
    }
}

fn unlink_world_lab_route(state: &mut DeveloperToolsState, target_id: u64, route_id: Option<&str>) {
    let Some(scenario) = state.world_lab_scenario.as_mut() else {
        return;
    };
    if let Some(route_id) = route_id {
        scenario.world.remove_route(route_id);
    } else {
        scenario
            .world
            .remove_routes_between(scenario.location_id, target_id);
    }
}

fn place_world_lab_passage(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    if state.world_lab_scenario.is_none() {
        state.world_lab_status = Some(
            "This fixture has no matching disposable world graph; generate a World Lab map to author passages.".into(),
        );
        return;
    }
    let Some((destination_id, destination_name)) = selected_world_lab_destination(state) else {
        state.world_lab_status =
            Some("No unconnected destination is available for a new passage.".into());
        return;
    };
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let source_location_id = state
        .world_lab_scenario
        .as_ref()
        .map(|scenario| scenario.location_id)
        .expect("World Lab scenario was checked above");
    let route_id = format!(
        "route.world_lab.{}.{}",
        source_location_id.min(destination_id),
        source_location_id.max(destination_id)
    );
    let placed = bevy_spatial::sandbox_map_mut(spatial).is_some_and(|map| {
        let id = format!("{}.route.{}", map.location_id, route_id);
        map.place_map_exit(
            MapExit {
                id,
                route_id: Some(route_id.clone()),
                route_profile: None,
                frontier: None,
                cave_target: None,
                position,
                target_location_id: destination_id,
            },
            &[destination_id],
        )
    });
    if placed {
        link_world_lab_locations(state, destination_id, &route_id);
        state.world_lab_status = Some(format!(
            "Connected {destination_name} through a passage at ({}, {}).",
            position.x, position.y
        ));
    } else {
        state.world_lab_status = Some(
            "A passage must be on a free edge cell, with a clear route to the entry and a valid destination.".into(),
        );
    }
}

fn pick_up_or_drop_world_lab_passage(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    if let Some(id) = state.world_lab_held_passage.clone() {
        let moved = bevy_spatial::sandbox_map_mut(spatial)
            .is_some_and(|map| map.move_map_exit(&id, position));
        if moved {
            state.world_lab_held_passage = None;
            state.world_lab_status = Some(format!(
                "Moved passage to ({}, {}).",
                position.x, position.y
            ));
        } else {
            state.world_lab_status =
                Some("The passage needs a free edge cell and a clear route to the entry.".into());
        }
        return;
    }
    let selected = bevy_spatial::sandbox_map(spatial).and_then(|map| {
        map.exits
            .iter()
            .find(|exit| exit.position == position)
            .map(|exit| (exit.id.clone(), exit.target_location_id))
    });
    if let Some((id, target_id)) = selected {
        state.world_lab_held_passage = Some(id);
        let name = state
            .world_lab_scenario
            .as_ref()
            .and_then(|scenario| scenario.world.location_by_id(target_id))
            .map(|location| location.name.as_str())
            .unwrap_or("unknown destination");
        state.world_lab_status = Some(format!(
            "Holding passage to {name}. Move to another edge cell, then drop it."
        ));
    } else {
        state.world_lab_status = Some("There is no passage under the selected cell.".into());
    }
}

fn remove_world_lab_passage(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let removed =
        bevy_spatial::sandbox_map_mut(spatial).and_then(|map| map.remove_map_exit_at(position));
    if let Some(exit) = removed {
        if state.world_lab_held_passage.as_deref() == Some(exit.id.as_str()) {
            state.world_lab_held_passage = None;
        }
        unlink_world_lab_route(state, exit.target_location_id, exit.route_id.as_deref());
        state.world_lab_status = Some(format!(
            "Removed passage to world location {}.",
            exit.target_location_id
        ));
    } else {
        state.world_lab_status = Some("There is no passage under the selected cell.".into());
    }
}

fn place_world_lab_actor(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    if state.world_lab_scenario.is_none() {
        state.world_lab_status = Some(
            "This fixture has no matching disposable world entities; generate a World Lab map to author actors.".into(),
        );
        return;
    }
    let Some(actor) = selected_world_lab_actor(state) else {
        state.world_lab_status =
            Some("No NPC or searchable remains are available at this location.".into());
        return;
    };
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let valid_entities = state
        .world_lab_scenario
        .as_ref()
        .map(|scenario| {
            scenario
                .actors
                .iter()
                .map(|actor| (actor.entity_id, actor.kind))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let placed = bevy_spatial::sandbox_map_mut(spatial).is_some_and(|map| {
        map.place_spatial_entity(
            SpatialEntityPlacement {
                entity_id: actor.entity_id,
                kind: actor.kind,
                position,
            },
            &valid_entities,
        )
    });
    state.world_lab_status = Some(if placed {
        format!(
            "Placed {} at ({}, {}).",
            actor.label, position.x, position.y
        )
    } else {
        format!(
            "{} must have a free, walkable cell and can only be placed once.",
            actor.label
        )
    });
}

fn pick_up_or_drop_world_lab_actor(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    if let Some((entity_id, kind)) = state.world_lab_held_actor {
        let moved = bevy_spatial::sandbox_map_mut(spatial)
            .is_some_and(|map| map.move_spatial_entity(entity_id, kind, position));
        if moved {
            state.world_lab_held_actor = None;
            state.world_lab_status = Some(format!(
                "Moved actor {entity_id} to ({}, {}).",
                position.x, position.y
            ));
        } else {
            state.world_lab_status = Some("The actor needs a free, walkable cell.".into());
        }
        return;
    }
    let selected = bevy_spatial::sandbox_map(spatial).and_then(|map| {
        map.interactables
            .iter()
            .find(|actor| actor.position == position)
            .map(|actor| (actor.entity_id, actor.kind))
    });
    if let Some((entity_id, kind)) = selected {
        state.world_lab_held_actor = Some((entity_id, kind));
        let label = state
            .world_lab_scenario
            .as_ref()
            .and_then(|scenario| {
                scenario
                    .actors
                    .iter()
                    .find(|actor| actor.entity_id == entity_id)
            })
            .map(|actor| actor.label.as_str())
            .unwrap_or("world actor");
        state.world_lab_status = Some(format!(
            "Holding {label}. Move to a free cell, then drop the actor."
        ));
    } else {
        state.world_lab_status = Some("There is no actor under the selected cell.".into());
    }
}

fn remove_world_lab_actor(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let removed = bevy_spatial::sandbox_map_mut(spatial)
        .and_then(|map| map.remove_spatial_entity_at(position));
    if let Some(actor) = removed {
        if state.world_lab_held_actor == Some((actor.entity_id, actor.kind)) {
            state.world_lab_held_actor = None;
        }
        let label = state
            .world_lab_scenario
            .as_ref()
            .and_then(|scenario| {
                scenario
                    .actors
                    .iter()
                    .find(|entry| entry.entity_id == actor.entity_id)
            })
            .map(|entry| entry.label.as_str())
            .unwrap_or("world actor");
        state.world_lab_status = Some(format!(
            "Removed the placement for {label}. The world entity remains available to place again."
        ));
    } else {
        state.world_lab_status = Some("There is no actor under the selected cell.".into());
    }
}

fn remove_world_lab_point_of_interest(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
) {
    let position = state
        .world_lab_cursor
        .unwrap_or(GridPosition { x: 0, y: 0 });
    let removed = bevy_spatial::sandbox_map_mut(spatial)
        .and_then(|map| map.remove_point_of_interest_at(position));
    if let Some(point) = removed {
        if state.world_lab_held_point_of_interest.as_deref() == Some(point.id.as_str()) {
            state.world_lab_held_point_of_interest = None;
        }
        state.world_lab_status = Some(format!("Removed {}.", point.title));
    } else {
        state.world_lab_status =
            Some("There is no point of interest under the selected cell.".into());
    }
}

fn remove_world_lab_object(state: &mut DeveloperToolsState, spatial: &mut SpatialExplorationState) {
    match state.world_lab_editor_tool {
        WorldLabEditorTool::Prop => remove_world_lab_prop(state, spatial),
        WorldLabEditorTool::PointOfInterest => remove_world_lab_point_of_interest(state, spatial),
        WorldLabEditorTool::Passage => remove_world_lab_passage(state, spatial),
        WorldLabEditorTool::Actor => remove_world_lab_actor(state, spatial),
        WorldLabEditorTool::Room => remove_world_lab_room_cell(state, spatial),
        WorldLabEditorTool::Door => remove_world_lab_door(state, spatial),
    }
}

fn world_lab_cell_details(map: &LocalMap, position: GridPosition) -> String {
    let terrain = map
        .terrain_at(position)
        .map(world_lab_terrain_name)
        .unwrap_or("Outside map");
    let mut markers = Vec::new();
    if position == map.entry {
        markers.push("entry".to_string());
    }
    for poi in &map.points_of_interest {
        if poi.position == position {
            markers.push(format!("point of interest: {}", poi.title));
        }
    }
    if let Some(room) = map.room_at(position) {
        markers.push(format!("room: {}", room.id));
    }
    for door in &map.doors {
        if door.edge.a == position || door.edge.b == position {
            markers.push(format!("door: {} ({:?})", door.id, door.state));
        }
    }
    for exit in map.exits.iter().filter(|exit| exit.position == position) {
        markers.push(format!(
            "passage to world location {}",
            exit.target_location_id
        ));
    }
    for actor in map
        .interactables
        .iter()
        .filter(|actor| actor.position == position)
    {
        let kind = match actor.kind {
            SpatialEntityKind::Npc => "NPC",
            SpatialEntityKind::Corpse => "searchable remains",
        };
        markers.push(format!("{kind} entity {}", actor.entity_id));
    }
    if let Some(prop) = map
        .props
        .iter()
        .find(|prop| prop.footprint_contains(position, map.width))
    {
        markers.push(format!("prop: {}", world_lab_prop_name(prop.kind)));
    }
    let markers = if markers.is_empty() {
        "unreserved cell".to_string()
    } else {
        markers.join(", ")
    };
    format!(
        "Selected cell ({}, {}) | {} | {}",
        position.x, position.y, terrain, markers
    )
}

fn refresh_world_lab_fixtures(state: &mut DeveloperToolsState) {
    let paths = GamePaths::get();
    match list_spatial_fixtures(&[
        paths.developer_fixtures_dir.as_path(),
        paths.spatial_fixture_imports_dir.as_path(),
    ]) {
        Ok(fixtures) => {
            state.world_lab_fixtures = fixtures.into_iter().map(Into::into).collect();
        }
        Err(error) => {
            state.world_lab_status = Some(format!("Could not read World Lab fixtures: {error}"));
        }
    }
    state.dirty = true;
}

fn clear_world_lab_holds(state: &mut DeveloperToolsState) {
    state.world_lab_held_prop = None;
    state.world_lab_held_point_of_interest = None;
    state.world_lab_held_passage = None;
    state.world_lab_held_actor = None;
}

fn activate_world_lab_map(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
    navigation: &mut NavigationState,
    mut map: LocalMap,
    name: &str,
) {
    clear_world_lab_holds(state);
    state.world_lab_cursor = Some(map.entry);
    state.world_lab.seed = map.seed;
    state.world_lab.shrine_layout = map.layout_id.as_deref() == Some("shrine_chamber");
    state.world_lab_scenario = restore_world_lab_scenario(&map);
    if let Some(scenario) = state.world_lab_scenario.as_ref() {
        if let Some(index) = scenario
            .world
            .locations
            .iter()
            .position(|location| location.id == scenario.location_id)
        {
            state.world_lab.location_index = index;
        }
        let location_ids = scenario
            .world
            .locations
            .iter()
            .map(|location| location.id)
            .collect::<HashSet<_>>();
        let actor_ids = scenario
            .actors
            .iter()
            .map(|actor| (actor.entity_id, actor.kind))
            .collect::<Vec<_>>();
        map.exits
            .retain(|exit| location_ids.contains(&exit.target_location_id));
        map.interactables
            .retain(|actor| actor_ids.contains(&(actor.entity_id, actor.kind)));
        state.world_lab_status = Some(format!(
            "Loaded fixture: {name}. World graph and actor references were restored from seed {}.",
            map.seed
        ));
    } else {
        map.exits.clear();
        map.interactables.clear();
        state.world_lab_status = Some(format!(
            "Loaded fixture: {name}. Its original world graph or entity identities are unavailable; unsupported passage and actor references were discarded."
        ));
    }
    let actor_ids = state
        .world_lab_scenario
        .as_ref()
        .map(|scenario| {
            scenario
                .actors
                .iter()
                .map(|actor| (actor.entity_id, actor.kind))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    bevy_spatial::set_sandbox_map(spatial, map);
    bevy_spatial::set_sandbox_actor_entities(spatial, &actor_ids);
    state.world_lab_generated_options = Some(state.world_lab);
    navigation.current_screen = Some(ScreenId::WorldLab);
    navigation.selected = 6;
    state.dirty = true;
}

fn export_world_lab_fixture(state: &mut DeveloperToolsState, spatial: &SpatialExplorationState) {
    let Some(map) = bevy_spatial::sandbox_map(spatial) else {
        state.world_lab_status = Some("Generate or load a map before exporting a fixture.".into());
        return;
    };
    let name = format!("World Lab Seed {}", map.seed);
    let paths = GamePaths::get();
    let saved = match save_spatial_fixture(&paths.developer_fixtures_dir, &name, map) {
        Ok(path) => path,
        Err(error) => {
            state.world_lab_status = Some(format!("Could not save World Lab fixture: {error}"));
            return;
        }
    };
    let file_name = saved
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "world-lab-fixture.Irondahl-map.json".to_string());

    #[cfg(not(target_os = "android"))]
    {
        let Some(destination) = rfd::FileDialog::new()
            .set_title("Export World Lab fixture")
            .set_file_name(&file_name)
            .add_filter("Irondahl spatial map fixtures", &["json"])
            .save_file()
        else {
            state.world_lab_status = Some(format!(
                "Saved {name} internally. External export was cancelled."
            ));
            refresh_world_lab_fixtures(state);
            return;
        };
        match std::fs::copy(&saved, &destination) {
            Ok(_) => {
                state.world_lab_status = Some(format!(
                    "Saved {name} internally and exported it to {}.",
                    destination.display()
                ));
            }
            Err(error) => {
                state.world_lab_status = Some(format!(
                    "Saved internally, but could not export the fixture: {error}"
                ));
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        if crate::bevy_lifecycle::android_request_storage_export(
            &saved,
            &file_name,
            "application/json",
        ) {
            state.world_lab_status = Some(format!(
                "Saved {name} internally. Choose a destination for the JSON export."
            ));
        } else {
            state.world_lab_status = Some(format!(
                "Saved {name} internally, but the Android document picker is unavailable."
            ));
        }
    }
    refresh_world_lab_fixtures(state);
}

fn import_world_lab_fixture(
    state: &mut DeveloperToolsState,
    _spatial: &mut SpatialExplorationState,
    _navigation: &mut NavigationState,
) {
    #[cfg(not(target_os = "android"))]
    {
        let Some(source) = rfd::FileDialog::new()
            .set_title("Import a World Lab fixture")
            .add_filter("Irondahl spatial map fixtures", &["json"])
            .pick_file()
        else {
            state.world_lab_status = Some("Fixture import cancelled.".into());
            state.dirty = true;
            return;
        };
        match load_spatial_fixture(&source) {
            Ok(fixture) => {
                let paths = GamePaths::get();
                match save_spatial_fixture(
                    &paths.developer_fixtures_dir,
                    &fixture.name,
                    &fixture.map,
                ) {
                    Ok(saved) => {
                        state.world_lab_status = Some(format!(
                            "Imported {} as {}.",
                            source.display(),
                            saved.display()
                        ));
                        activate_world_lab_map(
                            state,
                            _spatial,
                            _navigation,
                            fixture.map,
                            &fixture.name,
                        );
                        refresh_world_lab_fixtures(state);
                    }
                    Err(error) => {
                        state.world_lab_status =
                            Some(format!("Could not keep the imported fixture: {error}"));
                        state.dirty = true;
                    }
                }
            }
            Err(error) => {
                state.world_lab_status =
                    Some(format!("Could not import World Lab fixture: {error}"));
                state.dirty = true;
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        if crate::bevy_options::android_request_storage_import("spatial_fixtures") {
            state.world_lab_status = Some(
                "Choose a World Lab .json fixture. Return here and choose Refresh to inspect it."
                    .into(),
            );
        } else {
            state.world_lab_status = Some("The Android document picker is unavailable.".into());
        }
        state.dirty = true;
    }
}

fn load_world_lab_fixture(
    state: &mut DeveloperToolsState,
    spatial: &mut SpatialExplorationState,
    navigation: &mut NavigationState,
    index: usize,
) {
    let Some(entry) = state.world_lab_fixtures.get(index).cloned() else {
        return;
    };
    let Some(map) = entry.map else {
        state.world_lab_status = Some(format!(
            "Cannot load {}: {}",
            entry.name,
            entry.error.unwrap_or_else(|| "fixture is invalid".into())
        ));
        state.dirty = true;
        return;
    };

    let paths = GamePaths::get();
    if entry.path.starts_with(&paths.spatial_fixture_imports_dir) {
        match save_spatial_fixture(&paths.developer_fixtures_dir, &entry.name, &map) {
            Ok(_) => {
                if let Err(error) = std::fs::remove_file(&entry.path) {
                    bevy::log::warn!(
                        "Could not remove imported World Lab fixture {}: {error}",
                        entry.path.display()
                    );
                }
            }
            Err(error) => {
                state.world_lab_status =
                    Some(format!("Could not install imported fixture: {error}"));
                state.dirty = true;
                return;
            }
        }
    }

    refresh_world_lab_fixtures(state);
    activate_world_lab_map(state, spatial, navigation, map, &entry.name);
}

fn is_developer_tool_screen(screen: ScreenId) -> bool {
    matches!(
        screen,
        ScreenId::DeveloperTools
            | ScreenId::CharacterLab
            | ScreenId::WorldLab
            | ScreenId::WorldLabEditor
            | ScreenId::WorldLabFixtures
            | ScreenId::BenchmarkLab
    )
}

fn screen_action_count(screen: ScreenId, state: &DeveloperToolsState) -> usize {
    match screen {
        ScreenId::DeveloperTools => 4,
        ScreenId::CharacterLab => character_lab_action_count(state.slots.len()),
        ScreenId::BenchmarkLab => BENCHMARK_ACTIONS.len(),
        ScreenId::WorldLab => WORLD_LAB_ACTIONS.len(),
        ScreenId::WorldLabEditor => WORLD_LAB_EDITOR_ACTIONS.len(),
        ScreenId::WorldLabFixtures => state.world_lab_fixtures.len() + 3,
        _ => 0,
    }
}

fn return_to_start(
    state: &mut DeveloperToolsState,
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
) {
    navigation.current_screen = Some(ScreenId::Lifecycle);
    navigation.return_screen = None;
    navigation.selected = 0;
    state.rendered_screen = None;
    state.dirty = false;
    lifecycle.mark_dirty();
}

fn developer_tools_input(
    mut state: ResMut<DeveloperToolsState>,
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    mut input_queue: ResMut<GameplayInputQueue>,
    mut spatial: ResMut<SpatialExplorationState>,
) {
    let Some(screen) = navigation.current_screen else {
        return;
    };
    if !is_developer_tool_screen(screen) || input_queue.0.is_empty() {
        return;
    }

    for event in std::mem::take(&mut input_queue.0) {
        let count = screen_action_count(screen, &state);
        match event {
            InputEvent::Up => {
                navigation.selected = navigation.selected.saturating_sub(1);
            }
            InputEvent::Down => {
                navigation.selected = (navigation.selected + 1).min(count.saturating_sub(1));
            }
            InputEvent::Home => {
                navigation.selected = 0;
            }
            InputEvent::SetSelection(index) => {
                navigation.selected = index.min(count.saturating_sub(1));
            }
            InputEvent::End => {
                navigation.selected = count.saturating_sub(1);
            }
            InputEvent::Confirm => {
                match screen {
                    ScreenId::DeveloperTools => match navigation.selected {
                        0 => {
                            navigation.current_screen = Some(ScreenId::CharacterLab);
                            navigation.selected = 0;
                            state.dirty = true;
                        }
                        1 => {
                            if bevy_spatial::sandbox_map(&spatial).is_none() {
                                let (map, scenario) = generate_world_lab_session(state.world_lab);
                                let actor_ids = scenario
                                    .actors
                                    .iter()
                                    .map(|actor| (actor.entity_id, actor.kind))
                                    .collect::<Vec<_>>();
                                bevy_spatial::set_sandbox_map(&mut spatial, map);
                                bevy_spatial::set_sandbox_actor_entities(&mut spatial, &actor_ids);
                                state.world_lab_scenario = Some(scenario);
                                state.world_lab_generated_options = Some(state.world_lab);
                                state.world_lab_status =
                                    Some("A default map is ready to inspect or play-test.".into());
                            }
                            navigation.current_screen = Some(ScreenId::WorldLab);
                            navigation.selected = 0;
                            state.dirty = true;
                        }
                        2 => {
                            navigation.current_screen = Some(ScreenId::BenchmarkLab);
                            navigation.selected = 0;
                            state.dirty = true;
                        }
                        _ => {
                            return_to_start(&mut state, &mut lifecycle, &mut navigation);
                        }
                    },
                    ScreenId::CharacterLab => {
                        if let Some((slot_index, direction)) =
                            character_lab_control_target(navigation.selected, state.slots.len())
                        {
                            cycle_slot_part(&mut state, slot_index, direction);
                        } else {
                            match navigation.selected - state.slots.len().saturating_mul(2) {
                                0 => {
                                    let selected_slot = state.selected_slot;
                                    if let Some(slot) = state.slots.get_mut(selected_slot) {
                                        slot.visible = !slot.visible;
                                        state.dirty = true;
                                    }
                                }
                                1 => randomize_combination(&mut state),
                                2 => reset_combination(&mut state),
                                3 => {
                                    navigation.current_screen = Some(ScreenId::DeveloperTools);
                                    navigation.selected = 0;
                                    state.dirty = true;
                                }
                                _ => {}
                            }
                        }
                    }
                    ScreenId::WorldLab => {
                        match navigation.selected {
                            0 => {
                                state.world_lab.seed = state.world_lab.seed.saturating_sub(1);
                                state.world_lab_status = Some(
                                    "Settings changed. Generate a map before play-testing.".into(),
                                );
                            }
                            1 => {
                                state.world_lab.seed = state.world_lab.seed.saturating_add(1);
                                state.world_lab_status = Some(
                                    "Settings changed. Generate a map before play-testing.".into(),
                                );
                            }
                            2 => {
                                state.world_lab.size_index =
                                    (state.world_lab.size_index + 1) % WORLD_LAB_SIZES.len();
                                state.world_lab_status = Some(
                                    "Settings changed. Generate a map before play-testing.".into(),
                                );
                            }
                            3 => {
                                state.world_lab.shrine_layout = !state.world_lab.shrine_layout;
                                state.world_lab_status = Some(
                                    "Settings changed. Generate a map before play-testing.".into(),
                                );
                            }
                            4 => {
                                let count = state
                                    .world_lab_scenario
                                    .as_ref()
                                    .map(|scenario| scenario.world.locations.len())
                                    .unwrap_or_else(|| {
                                        crate::procedural::WorldGenerationConfig::default()
                                            .location_count
                                    });
                                state.world_lab.location_index =
                                    (state.world_lab.location_index + 1) % count.max(1);
                                state.world_lab_status = Some(
                                    "World location changed. Generate a map to load its graph and actors.".into(),
                                );
                            }
                            5 => {
                                let (map, scenario) = generate_world_lab_session(state.world_lab);
                                state.world_lab_cursor = Some(map.entry);
                                clear_world_lab_holds(&mut state);
                                let actor_ids = scenario
                                    .actors
                                    .iter()
                                    .map(|actor| (actor.entity_id, actor.kind))
                                    .collect::<Vec<_>>();
                                state.world_lab_scenario = Some(scenario);
                                bevy_spatial::set_sandbox_map(&mut spatial, map);
                                bevy_spatial::set_sandbox_actor_entities(&mut spatial, &actor_ids);
                                state.world_lab_generated_options = Some(state.world_lab);
                                state.world_lab_status =
                                    Some("Map generated from the selected world location.".into());
                            }
                            6 => {
                                if let Some(map) = bevy_spatial::sandbox_map(&spatial) {
                                    state.world_lab_cursor = Some(world_lab_cursor(&state, map));
                                    clear_world_lab_holds(&mut state);
                                    navigation.current_screen = Some(ScreenId::WorldLabEditor);
                                    navigation.selected = 0;
                                } else {
                                    state.world_lab_status =
                                        Some("Generate a map before opening the editor.".into());
                                }
                            }
                            7 => {
                                if state.world_lab_generated_options == Some(state.world_lab)
                                    && bevy_spatial::sandbox_map(&spatial).is_some()
                                {
                                    bevy_spatial::start_sandbox_playtest(
                                        &mut spatial,
                                        &mut navigation,
                                    );
                                } else {
                                    state.world_lab_status = Some(
                                        "Generate a map with the current settings before play-testing."
                                            .into(),
                                    );
                                }
                            }
                            8 => export_world_lab_fixture(&mut state, &spatial),
                            9 => {
                                refresh_world_lab_fixtures(&mut state);
                                navigation.current_screen = Some(ScreenId::WorldLabFixtures);
                                navigation.selected = 0;
                            }
                            10 => {
                                state.world_lab = WorldLabOptions::default();
                                let (map, scenario) = generate_world_lab_session(state.world_lab);
                                state.world_lab_cursor = Some(map.entry);
                                clear_world_lab_holds(&mut state);
                                let actor_ids = scenario
                                    .actors
                                    .iter()
                                    .map(|actor| (actor.entity_id, actor.kind))
                                    .collect::<Vec<_>>();
                                state.world_lab_scenario = Some(scenario);
                                bevy_spatial::set_sandbox_map(&mut spatial, map);
                                bevy_spatial::set_sandbox_actor_entities(&mut spatial, &actor_ids);
                                state.world_lab_generated_options = Some(state.world_lab);
                                state.world_lab_status =
                                    Some("Settings reset and map regenerated.".into());
                            }
                            11 => {
                                navigation.current_screen = Some(ScreenId::DeveloperTools);
                                navigation.selected = 0;
                            }
                            _ => {}
                        }
                        state.dirty = true;
                    }
                    ScreenId::BenchmarkLab => {
                        match navigation.selected {
                            0 => {
                                state.benchmark_lab.workload = state.benchmark_lab.workload.next();
                                state.benchmark_lab.run = None;
                                state.benchmark_lab.message = None;
                            }
                            1 => {
                                state.benchmark_lab.profile = state.benchmark_lab.profile.next();
                                state.benchmark_lab.run = None;
                                state.benchmark_lab.message = None;
                            }
                            2 => {
                                if state
                                    .benchmark_lab
                                    .run
                                    .as_ref()
                                    .is_some_and(|run| !run.complete)
                                {
                                    state.benchmark_lab.run = None;
                                    state.benchmark_lab.message = Some(
                                        "Benchmark stopped. Partial measurements discarded.".into(),
                                    );
                                } else {
                                    start_benchmark(&mut state.benchmark_lab);
                                }
                            }
                            3 => {
                                state.benchmark_lab.run = None;
                                state.benchmark_lab.message =
                                    Some("Benchmark results cleared.".into());
                            }
                            4 => {
                                if state
                                    .benchmark_lab
                                    .run
                                    .as_ref()
                                    .is_some_and(|run| !run.complete)
                                {
                                    state.benchmark_lab.run = None;
                                    state.benchmark_lab.message = Some(
                                        "Benchmark stopped. Partial measurements discarded.".into(),
                                    );
                                }
                                navigation.current_screen = Some(ScreenId::DeveloperTools);
                                navigation.selected = 2;
                            }
                            _ => {}
                        }
                        state.dirty = true;
                    }
                    ScreenId::WorldLabFixtures => {
                        let fixture_count = state.world_lab_fixtures.len();
                        if navigation.selected < fixture_count {
                            let selected = navigation.selected;
                            load_world_lab_fixture(
                                &mut state,
                                &mut spatial,
                                &mut navigation,
                                selected,
                            );
                        } else if navigation.selected == fixture_count {
                            import_world_lab_fixture(&mut state, &mut spatial, &mut navigation);
                        } else if navigation.selected == fixture_count + 1 {
                            refresh_world_lab_fixtures(&mut state);
                            state.world_lab_status = Some(format!(
                                "Refreshed fixture list: {} file(s).",
                                state.world_lab_fixtures.len()
                            ));
                        } else {
                            navigation.current_screen = Some(ScreenId::WorldLab);
                            navigation.selected = 9;
                            state.dirty = true;
                        }
                    }
                    ScreenId::WorldLabEditor => {
                        match navigation.selected {
                            0 => move_world_lab_cursor(&mut state, &spatial, -1, 0),
                            1 => move_world_lab_cursor(&mut state, &spatial, 1, 0),
                            2 => move_world_lab_cursor(&mut state, &spatial, 0, -1),
                            3 => move_world_lab_cursor(&mut state, &spatial, 0, 1),
                            4 => cycle_world_lab_terrain(&mut state, &mut spatial),
                            5 => cycle_world_lab_selected_value(&mut state),
                            6 => cycle_world_lab_editor_tool(&mut state),
                            7 => place_world_lab_object(&mut state, &mut spatial),
                            8 => pick_up_or_drop_world_lab_object(&mut state, &mut spatial),
                            9 => remove_world_lab_object(&mut state, &mut spatial),
                            10 => {
                                clear_world_lab_holds(&mut state);
                                navigation.current_screen = Some(ScreenId::WorldLab);
                                navigation.selected = 6;
                            }
                            _ => {}
                        }
                        state.dirty = true;
                    }
                    _ => {}
                }
                break;
            }
            InputEvent::Cancel => {
                match screen {
                    ScreenId::CharacterLab => {
                        navigation.current_screen = Some(ScreenId::DeveloperTools);
                        navigation.selected = 0;
                        state.dirty = true;
                    }
                    ScreenId::DeveloperTools => {
                        return_to_start(&mut state, &mut lifecycle, &mut navigation);
                    }
                    ScreenId::WorldLab => {
                        navigation.current_screen = Some(ScreenId::DeveloperTools);
                        navigation.selected = 0;
                        state.dirty = true;
                    }
                    ScreenId::WorldLabEditor => {
                        clear_world_lab_holds(&mut state);
                        navigation.current_screen = Some(ScreenId::WorldLab);
                        navigation.selected = 6;
                        state.dirty = true;
                    }
                    ScreenId::WorldLabFixtures => {
                        navigation.current_screen = Some(ScreenId::WorldLab);
                        navigation.selected = 9;
                        state.dirty = true;
                    }
                    ScreenId::BenchmarkLab => {
                        if state
                            .benchmark_lab
                            .run
                            .as_ref()
                            .is_some_and(|run| !run.complete)
                        {
                            state.benchmark_lab.run = None;
                            state.benchmark_lab.message =
                                Some("Benchmark stopped. Partial measurements discarded.".into());
                        } else {
                            navigation.current_screen = Some(ScreenId::DeveloperTools);
                            navigation.selected = 2;
                        }
                        state.dirty = true;
                    }
                    _ => {}
                }
                break;
            }
            _ => {}
        }
    }
}

fn render_hub(commands: &mut Commands, navigation: &NavigationState) {
    let root = bevy_presentation::spawn_screen(commands, "DEVELOPER TOOLS");
    let panel = bevy_presentation::spawn_panel(commands, root);
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        "Visual development workspaces. No campaign or save is required.",
    );

    let character_lab =
        bevy_presentation::spawn_action_button(commands, panel, 0, "character", "Character Lab");
    if navigation.selected == 0 {
        commands
            .entity(character_lab)
            .insert(bevy_presentation::UiSelected);
    }

    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        "World Lab creates temporary spaces with the real spatial generator and renderer.",
    );

    let world_lab =
        bevy_presentation::spawn_action_button(commands, panel, 1, "explore", "World Lab");
    if navigation.selected == 1 {
        commands
            .entity(world_lab)
            .insert(bevy_presentation::UiSelected);
    }

    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        "Generate deterministic spaces and play-test them in the spatial renderer.",
    );

    let benchmark_lab =
        bevy_presentation::spawn_action_button(commands, panel, 2, "insight", "Benchmark Lab");
    if navigation.selected == 2 {
        commands
            .entity(benchmark_lab)
            .insert(bevy_presentation::UiSelected);
    }
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        "Measure repeatable CPU workloads and frame pacing on this device.",
    );

    let back = bevy_presentation::spawn_action_button(commands, panel, 3, "back", "Back");
    if navigation.selected == 3 {
        commands.entity(back).insert(bevy_presentation::UiSelected);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_character_lab(
    commands: &mut Commands,
    navigation: &NavigationState,
    state: &DeveloperToolsState,
    images: &mut Assets<Image>,
    cache: &mut PortraitImageCache,
    existing_hosts: Option<(Entity, Entity, Entity, Entity)>,
    children: &Query<&Children>,
) {
    let (_root, _workspace, viewer, controls) = if let Some(hosts) = existing_hosts {
        let (root, workspace, viewer, controls) = hosts;
        bevy_presentation::clear_tab_content(commands, viewer, children);
        bevy_presentation::clear_tab_content(commands, controls, children);
        (root, workspace, viewer, controls)
    } else {
        let root = bevy_presentation::spawn_screen(commands, "CHARACTER LAB");
        commands.entity(root).insert(CharacterLabRoot);
        bevy_presentation::spawn_muted_label(
            commands,
            root,
            "Temporary portrait sandbox. Changes never touch campaign characters or content files.",
        );

        let workspace = commands
            .spawn((CharacterLabWorkspace, lab_workspace_node()))
            .id();
        commands.entity(root).add_child(workspace);

        let viewer = commands
            .spawn((
                CharacterLabViewerHost,
                Node {
                    width: percent(50),
                    height: percent(100),
                    min_width: px(0),
                    min_height: px(0),
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    ..default()
                },
            ))
            .id();
        commands.entity(workspace).add_child(viewer);

        let controls = commands
            .spawn((
                CharacterLabControlsHost,
                bevy_presentation::TouchScrollablePanel,
                lab_panel_node(),
                bevy_presentation::UiSurface,
                BackgroundColor(bevy_presentation::THEME_SURFACE),
                BorderColor::all(bevy_presentation::THEME_BORDER),
            ))
            .id();
        commands.entity(workspace).add_child(controls);
        (root, workspace, viewer, controls)
    };

    let portrait = build_preview_portrait(&state.slots);
    let detail = format!(
        "Seed {} | {} visible layers",
        state.seed,
        portrait.layers.len()
    );
    let slot_controls = state
        .slots
        .iter()
        .enumerate()
        .map(|(index, slot)| PortraitSlotControl {
            name: slot.name.clone(),
            selected_part: slot.selected_part,
            choice_count: crate::character_appearance::appearance_slot_choice_count(
                &slot.name,
                slot.parts.len(),
            ),
            previous_index: index * 2,
            next_index: index * 2 + 1,
        })
        .collect::<Vec<_>>();
    bevy_interactions::render_character_appearance_viewer(
        commands,
        viewer,
        "ASSEMBLED CHARACTER",
        Some(&detail),
        &portrait,
        &slot_controls,
        navigation.selected,
        Some("No portrait layers are selected."),
        images,
        cache,
    );

    bevy_presentation::spawn_label(commands, controls, "ASSEMBLY CONTROLS");
    bevy_presentation::spawn_muted_label(
        commands,
        controls,
        "Use the arrows beside each portrait layer to change its part. Visibility applies to the most recently selected layer.",
    );

    if let Some(slot) = state.slots.get(state.selected_slot) {
        bevy_presentation::spawn_label(
            commands,
            controls,
            format!(
                "SLOT {}/{}: {}",
                state.selected_slot + 1,
                state.slots.len(),
                slot.name
            ),
        );
        if let Some(part) = slot.parts.get(slot.selected_part) {
            bevy_presentation::spawn_label(commands, controls, format!("PART: {}", part.id));
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                format!("Asset: {}", part.asset),
            );
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                format!(
                    "Part {}/{} | Draw layer {} | Weight {}{}",
                    slot.selected_part + 1,
                    slot.parts.len(),
                    part.layer,
                    part.weight,
                    if part.weight == 0 {
                        " (excluded from random generation)"
                    } else {
                        ""
                    }
                ),
            );
            if !part.requires_tags.is_empty() {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!("Requires tags: {}", part.requires_tags.join(", ")),
                );
            }
            if !part.excludes_tags.is_empty() {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!("Excludes tags: {}", part.excludes_tags.join(", ")),
                );
            }
        } else if slot.parts.is_empty() {
            bevy_presentation::spawn_muted_label(commands, controls, "This slot has no parts.");
        } else {
            bevy_presentation::spawn_label(commands, controls, "PART: none");
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                "No portrait layer is selected for this slot.",
            );
        }
        bevy_presentation::spawn_muted_label(
            commands,
            controls,
            if slot.visible {
                "Layer visibility: visible"
            } else {
                "Layer visibility: hidden"
            },
        );
        bevy_presentation::spawn_label(commands, controls, "AVAILABLE PARTS");
        for (index, part) in slot.parts.iter().enumerate() {
            let marker = if index == slot.selected_part {
                ">"
            } else {
                " "
            };
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                format!("{marker} {} - {}", part.id, part.asset),
            );
        }
        if crate::character_appearance::appearance_slot_has_none_choice(&slot.name)
            && !slot.parts.is_empty()
        {
            let marker = if slot.selected_part == slot.parts.len() {
                ">"
            } else {
                " "
            };
            bevy_presentation::spawn_muted_label(commands, controls, format!("{marker} None"));
        }
    } else {
        bevy_presentation::spawn_muted_label(
            commands,
            controls,
            "No character parts were found in the loaded base/mod content.",
        );
    }

    bevy_presentation::spawn_label(commands, controls, "CURRENT COMPOSITION");
    let active = build_preview_portrait(&state.slots);
    if active.layers.is_empty() {
        bevy_presentation::spawn_muted_label(commands, controls, "No visible layers.");
    }
    for layer in &active.layers {
        bevy_presentation::spawn_muted_label(
            commands,
            controls,
            format!("{} / {} (layer {})", layer.slot, layer.id, layer.layer),
        );
    }

    let active_assets = active
        .layers
        .iter()
        .map(|layer| layer.asset.as_str())
        .collect::<HashSet<_>>();
    let mut missing = cache
        .missing
        .iter()
        .filter(|asset| active_assets.contains(asset.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    missing.sort();
    if !missing.is_empty() {
        bevy_presentation::spawn_label(commands, controls, "SELECTED ASSET LOAD FAILURES");
        for asset in missing {
            let detail = cache
                .failures
                .get(&asset)
                .map(|error| format!("{asset}: {error}"))
                .unwrap_or(asset);
            bevy_presentation::spawn_muted_label(commands, controls, detail);
        }
    }

    if !state.load_warnings.is_empty() {
        bevy_presentation::spawn_label(commands, controls, "CONTENT DIAGNOSTICS");
        for warning in state.load_warnings.iter().take(3) {
            bevy_presentation::spawn_muted_label(commands, controls, warning);
        }
    }

    let action_offset = state.slots.len().saturating_mul(2);
    for (index, (icon, label)) in CHARACTER_LAB_ACTIONS.iter().enumerate() {
        let action_index = action_offset + index;
        let button =
            bevy_presentation::spawn_action_button(commands, controls, action_index, *icon, *label);
        if navigation.selected == action_index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn start_benchmark(state: &mut BenchmarkLabState) {
    state.run = Some(BenchmarkRun::new(state.workload, state.profile));
    state.message = Some(format!(
        "Running {} profile for {}.",
        state.profile.label(),
        state.workload.label()
    ));
}

fn execute_benchmark_workload(
    workload: BenchmarkWorkload,
    scale: u8,
    seed: u64,
) -> Result<(), String> {
    let mut peak_memory_bytes = None;
    execute_benchmark_workload_with_peak_memory(workload, scale, seed, &mut peak_memory_bytes)
}

fn execute_benchmark_workload_with_peak_memory(
    workload: BenchmarkWorkload,
    scale: u8,
    seed: u64,
    peak_memory_bytes: &mut Option<u64>,
) -> Result<(), String> {
    match workload {
        BenchmarkWorkload::CharacterComposition => {
            const SLOTS: [&str; 12] = [
                "torso",
                "arms",
                "legs",
                "face",
                "hair",
                "armour",
                "cloak",
                "boots",
                "weapon",
                "shield",
                "accessory",
                "condition",
            ];
            let layer_count = match scale {
                1 => 6,
                2 => 9,
                _ => 12,
            };
            let mut layers = Vec::with_capacity(layer_count);
            for (index, slot) in SLOTS.iter().take(layer_count).enumerate() {
                let layer = placeholder_layer_atlas(
                    32,
                    48,
                    6,
                    8,
                    slot,
                    [
                        70_u8.saturating_add((index as u8).saturating_mul(11)),
                        90_u8.saturating_add((index as u8).saturating_mul(7)),
                        110_u8.saturating_add((index as u8).saturating_mul(5)),
                        255,
                    ],
                )?;
                layers.push(layer);
            }
            let atlas = compose_rgba_layers(192, 384, layers)?;
            std::hint::black_box(atlas);
        }
        BenchmarkWorkload::LocalMapGeneration => {
            let (width, height) = match scale {
                1 => (64, 48),
                2 => (96, 64),
                _ => (128, 96),
            };
            let map = generate_local_map_with_layout(
                seed,
                format!("benchmark.location.{seed}"),
                LocalMapConfig { width, height },
                None,
            );
            std::hint::black_box(map);
        }
        BenchmarkWorkload::SurfaceChunkReconstruction => {
            let chunk_radius = i64::from(scale);
            let map_dimension = u16::from(scale).saturating_mul(8);
            let surface = LocalSurfaceMap::sample_location(
                seed,
                GEOGRAPHY_RULESET_VERSION,
                MacroCoordinate::ORIGIN,
                map_dimension,
                map_dimension,
            )
            .ok_or_else(|| "Unable to sample benchmark surface projection.".to_string())?;
            let mut chunks = Vec::new();
            for z in (1 - chunk_radius)..=chunk_radius {
                for x in (1 - chunk_radius)..=chunk_radius {
                    let chunk = SurfaceHeightfieldChunk::from_local_surface_map(
                        &surface,
                        SurfaceChunkCoordinate { x, z },
                    )
                    .ok_or_else(|| {
                        "Benchmark surface chunk fell outside its source map.".to_string()
                    })?;
                    chunks.push(chunk);
                }
            }
            std::hint::black_box(chunks);
        }
        BenchmarkWorkload::SurfaceChunkResidency => {
            let (width, height) = benchmark_spatial_dimensions(scale);
            let anchor = MacroCoordinate::ORIGIN
                .surface_reference_position()
                .ok_or_else(|| "Unable to resolve benchmark surface anchor.".to_string())?;
            let shift_positions = benchmark_surface_residency_shift_positions(anchor, width)
                .ok_or_else(|| "Unable to calculate benchmark boundary shifts.".to_string())?;
            let mut sampler = GlobalSurfaceSampler::new(seed, GEOGRAPHY_RULESET_VERSION);
            let config = SurfaceChunkStreamingConfig {
                active_radius: 3,
                prefetch_radius: 4,
                max_resident_chunks: 81,
            };
            let mut residency = SurfaceChunkResidency::default();
            for position in shift_positions {
                let plan = SurfaceChunkStreamingPlan::around(position, config)
                    .map_err(|error| format!("Invalid benchmark streaming plan: {error:?}"))?;
                residency.reconcile_global(&mut sampler, &plan, &[], 0);
            }
            std::hint::black_box(residency);

            if scale >= 3 {
                let maximum_radius = SurfaceChunkStreamingConfig::MAX_RADIUS;
                let maximum_edge = usize::from(maximum_radius) * 2 + 1;
                let maximum_config = SurfaceChunkStreamingConfig {
                    active_radius: maximum_radius,
                    prefetch_radius: maximum_radius,
                    max_resident_chunks: maximum_edge.saturating_mul(maximum_edge),
                };
                let maximum_position = benchmark_surface_residency_max_window_center(
                    anchor,
                    width,
                    height,
                    maximum_radius,
                )
                .ok_or_else(|| {
                    "Unable to calculate maximum-window benchmark position.".to_string()
                })?;
                let maximum_plan =
                    SurfaceChunkStreamingPlan::around(maximum_position, maximum_config)
                        .map_err(|error| format!("Invalid maximum-radius plan: {error:?}"))?;
                let mut maximum_residency = SurfaceChunkResidency::default();
                maximum_residency.reconcile_global(&mut sampler, &maximum_plan, &[], 0);
                std::hint::black_box(maximum_residency);
            }

            benchmark_authored_area_residency(scale, anchor, seed, peak_memory_bytes)?;
        }
        BenchmarkWorkload::WorldGraphGeneration => {
            let (region_count, location_count, extra_edges) = match scale {
                1 => (3, 12, 8),
                2 => (6, 24, 16),
                _ => (12, 48, 24),
            };
            let world = crate::procedural::generate_world(
                "Benchmark World",
                seed,
                crate::procedural::WorldGenerationConfig {
                    region_count,
                    location_count,
                    extra_edges,
                },
            );
            std::hint::black_box(world);
        }
        BenchmarkWorkload::SpatialSceneRendering => {
            return Err("Spatial-scene rendering is executed by the ECS scene harness.".into());
        }
        BenchmarkWorkload::AssetPreparation => {
            return Err("Asset preparation is executed by the asset-loading harness.".into());
        }
    }
    Ok(())
}

fn benchmark_authored_area_residency(
    scale: u8,
    anchor: GlobalSpatialPosition,
    seed: u64,
    peak_memory_bytes: &mut Option<u64>,
) -> Result<(), String> {
    // Keep the candidate counts square so each scale represents a regular,
    // deterministic grid of persisted outdoor areas.
    let side = match scale {
        1 => 8_i64,
        2 => 16_i64,
        _ => 32_i64,
    };
    let (map_width, map_height) = benchmark_spatial_dimensions(scale);
    let area_width_mm = i64::from(map_width)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)
        .ok_or_else(|| "Benchmark area width overflowed.".to_string())?;
    let area_depth_mm = i64::from(map_height)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)
        .ok_or_else(|| "Benchmark area depth overflowed.".to_string())?;
    let spacing_x_mm = area_width_mm
        .checked_add(64_000)
        .ok_or_else(|| "Benchmark area X spacing overflowed.".to_string())?;
    let spacing_z_mm = area_depth_mm
        .checked_add(64_000)
        .ok_or_else(|| "Benchmark area Z spacing overflowed.".to_string())?;

    let area_count = usize::try_from(side * side)
        .map_err(|_| "Benchmark area count is not representable.".to_string())?;
    let mut areas = Vec::with_capacity(area_count);
    for index in 0..area_count {
        let column = (index % side as usize) as i64;
        let row = (index / side as usize) as i64;
        let x_offset_mm = (column - side / 2)
            .checked_mul(spacing_x_mm)
            .ok_or_else(|| "Benchmark area X offset overflowed.".to_string())?;
        let z_offset_mm = (row - side / 2)
            .checked_mul(spacing_z_mm)
            .ok_or_else(|| "Benchmark area Z offset overflowed.".to_string())?;
        let x_mm = anchor
            .x_mm
            .checked_add(x_offset_mm)
            .ok_or_else(|| "Benchmark area X coordinate overflowed.".to_string())?;
        let z_mm = anchor
            .z_mm
            .checked_add(z_offset_mm)
            .ok_or_else(|| "Benchmark area Z coordinate overflowed.".to_string())?;
        let descriptor = SpatialAreaDescriptor::around_anchor(
            format!("benchmark.area.{index:04}"),
            GlobalSpatialPosition::from_millimetres(x_mm, anchor.y_mm, z_mm),
            area_width_mm,
            area_depth_mm,
        )
        .ok_or_else(|| "Unable to create benchmark area descriptor.".to_string())?;
        areas.push(descriptor);
    }

    let mut resident_areas: Vec<(String, LocalMap, LocalSurfaceMap)> = Vec::new();
    let config = SpatialAreaStreamingConfig {
        active_radius_mm: 512_000,
        prefetch_radius_mm: 1_024_000,
        max_resident_areas: 8,
    };
    for step in -2_i64..=5 {
        let x_mm = anchor
            .x_mm
            .checked_add(
                step.checked_mul(spacing_x_mm)
                    .ok_or_else(|| "Benchmark player X shift overflowed.".to_string())?,
            )
            .ok_or_else(|| "Benchmark player X position overflowed.".to_string())?;
        let z_shift = (step.rem_euclid(3) - 1)
            .checked_mul(spacing_z_mm)
            .ok_or_else(|| "Benchmark player Z shift overflowed.".to_string())?;
        let z_mm = anchor
            .z_mm
            .checked_add(z_shift)
            .ok_or_else(|| "Benchmark player Z position overflowed.".to_string())?;
        let position = GlobalSpatialPosition::from_millimetres(x_mm, anchor.y_mm, z_mm);
        let plan = SpatialAreaStreamingPlan::around(position, &areas, config)
            .ok_or_else(|| "Unable to create benchmark authored-area plan.".to_string())?;
        let active_ids = plan.active_ids().map(str::to_owned).collect::<Vec<_>>();
        resident_areas.retain(|(id, _, _)| active_ids.iter().any(|active| active == id));
        for id in active_ids {
            if resident_areas
                .iter()
                .any(|(resident, _, _)| resident == &id)
            {
                continue;
            }
            let area = areas
                .iter()
                .find(|area| area.id == id)
                .ok_or_else(|| "Benchmark plan referenced an unknown area.".to_string())?;
            let center_x_mm =
                i64::try_from((i128::from(area.min_x_mm) + i128::from(area.max_x_mm)) / 2)
                    .map_err(|_| "Benchmark area center X overflowed.".to_string())?;
            let center_z_mm =
                i64::try_from((i128::from(area.min_z_mm) + i128::from(area.max_z_mm)) / 2)
                    .map_err(|_| "Benchmark area center Z overflowed.".to_string())?;
            let macro_anchor = MacroSpatialAddress::from_surface_position(
                GlobalSpatialPosition::from_millimetres(center_x_mm, anchor.y_mm, center_z_mm),
            )
            .sample;
            let surface = LocalSurfaceMap::sample_location(
                seed,
                GEOGRAPHY_RULESET_VERSION,
                macro_anchor,
                map_width,
                map_height,
            )
            .ok_or_else(|| "Unable to project benchmark resident area surface.".to_string())?;
            let map = generate_local_map_with_surface_and_crossings(
                seed,
                format!("benchmark.location.{id}"),
                LocalMapConfig {
                    width: map_width,
                    height: map_height,
                },
                &surface,
                &[],
            );
            resident_areas.push((id, map, surface));
        }
        if let Some(memory_bytes) = crate::benchmark_platform::process_resident_bytes() {
            *peak_memory_bytes = Some(peak_memory_bytes.unwrap_or(0).max(memory_bytes));
        }
        std::hint::black_box(&resident_areas);
        std::hint::black_box(plan);
    }
    Ok(())
}

fn execute_asset_preparation_workload(scale: u8, images: &mut Assets<Image>) -> Result<(), String> {
    for reference in benchmark_asset_references(scale) {
        let image = crate::asset_loading::load_image_from_data(images, reference)?;
        let _ = images.remove(image.id());
    }
    Ok(())
}

fn benchmark_surface_residency_shift_positions(
    anchor: GlobalSpatialPosition,
    map_width: u16,
) -> Option<Vec<GlobalSpatialPosition>> {
    let map_half_width_mm = i64::from(map_width)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
        .checked_div(2)?;
    let east_map_edge_mm = anchor.x_mm.checked_add(map_half_width_mm)?;

    (-2_i64..=5)
        .map(|shift| {
            let offset_mm = shift.checked_mul(SPATIAL_CHUNK_EDGE_MM)?;
            let x_mm = east_map_edge_mm.checked_add(offset_mm)?;
            Some(GlobalSpatialPosition::from_millimetres(
                x_mm,
                anchor.y_mm,
                anchor.z_mm,
            ))
        })
        .collect()
}

fn benchmark_surface_residency_max_window_center(
    anchor: GlobalSpatialPosition,
    map_width: u16,
    map_height: u16,
    active_radius: u8,
) -> Option<GlobalSpatialPosition> {
    let map_half_width_mm = i64::from(map_width)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
        .checked_div(2)?;
    let map_half_height_mm = i64::from(map_height)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
        .checked_div(2)?;
    let outside_margin_mm = i64::from(active_radius)
        .checked_add(1)?
        .checked_mul(SPATIAL_CHUNK_EDGE_MM)?;

    Some(GlobalSpatialPosition::from_millimetres(
        anchor
            .x_mm
            .checked_add(map_half_width_mm)?
            .checked_add(outside_margin_mm)?,
        anchor.y_mm,
        anchor
            .z_mm
            .checked_add(map_half_height_mm)?
            .checked_add(outside_margin_mm)?,
    ))
}

fn benchmark_spatial_dimensions(scale: u8) -> (u16, u16) {
    match scale {
        1 => (64, 48),
        2 => (80, 56),
        _ => (96, 64),
    }
}

fn record_benchmark_sample(run: &mut BenchmarkRun, workload_ns: u64, frame_ns: u64) -> bool {
    if run.complete {
        return false;
    }
    if run.warmups_remaining > 0 {
        run.warmups_remaining -= 1;
        return false;
    }

    if run.workload != BenchmarkWorkload::SpatialSceneRendering
        || run.workload_samples_ns.is_empty()
    {
        run.workload_samples_ns.push(workload_ns);
    }
    if frame_ns > 0 {
        run.frame_samples_ns.push(frame_ns);
    }
    run.completed_samples += 1;

    let plan = run.stages[run.stage_index];
    if run.completed_samples < plan.measured_samples {
        return false;
    }

    let Some(cpu) = summarize_samples(&run.workload_samples_ns) else {
        return false;
    };
    let frame = summarize_samples(&run.frame_samples_ns);
    let memory = match (
        run.memory_baseline_bytes,
        run.memory_peak_bytes,
        run.memory_final_bytes,
    ) {
        (Some(baseline_bytes), Some(peak_bytes), Some(final_bytes)) => {
            Some(BenchmarkMemoryMetrics {
                baseline_bytes,
                peak_bytes,
                final_bytes,
            })
        }
        _ => None,
    };
    run.results.push(BenchmarkStageResult {
        scale: plan.scale,
        cpu,
        frame,
        memory,
    });

    if run.stage_index + 1 < run.stages.len() {
        run.stage_index += 1;
        run.warmups_remaining = run.stages[run.stage_index].warmup_samples;
        run.completed_samples = 0;
        run.workload_samples_ns.clear();
        run.frame_samples_ns.clear();
        run.memory_baseline_bytes = None;
        run.memory_peak_bytes = None;
        run.memory_final_bytes = None;
        false
    } else {
        run.complete = true;
        true
    }
}

fn benchmark_scale_label(workload: BenchmarkWorkload, scale: u8) -> String {
    match workload {
        BenchmarkWorkload::CharacterComposition => {
            let layers = match scale {
                1 => 6,
                2 => 9,
                _ => 12,
            };
            format!("{layers} layers, 192x384 RGBA atlas")
        }
        BenchmarkWorkload::LocalMapGeneration => {
            let (width, height) = match scale {
                1 => (64, 48),
                2 => (96, 64),
                _ => (128, 96),
            };
            format!("{width}x{height} tiles")
        }
        BenchmarkWorkload::SurfaceChunkReconstruction => {
            let count = usize::from(scale.saturating_mul(2)).pow(2);
            format!("{count} chunks, 17x17 one-metre vertices each")
        }
        BenchmarkWorkload::SurfaceChunkResidency => {
            if scale >= 3 {
                "81 resident baseline, 289 maximum active, 8 chunk-boundary shifts".to_string()
            } else {
                format!(
                    "81 resident chunks, 49 active, 8 chunk-boundary shifts on {scale}x map scale"
                )
            }
        }
        BenchmarkWorkload::WorldGraphGeneration => {
            let (regions, locations) = match scale {
                1 => (3, 12),
                2 => (6, 24),
                _ => (12, 48),
            };
            format!("{regions} regions, {locations} locations")
        }
        BenchmarkWorkload::SpatialSceneRendering => {
            let (width, height) = benchmark_spatial_dimensions(scale);
            format!("{width}x{height} generated map, texture-backed scene")
        }
        BenchmarkWorkload::AssetPreparation => {
            let count = match scale {
                1 => 3,
                2 => 6,
                _ => 9,
            };
            format!("{count} spatial PNG assets")
        }
    }
}

fn format_benchmark_metrics(metrics: BenchmarkMetrics) -> String {
    let millis = |nanoseconds: u64| nanoseconds as f64 / 1_000_000.0;
    format!(
        "CPU ms (min / avg / median / p95 / max): {:.3} / {:.3} / {:.3} / {:.3} / {:.3}",
        millis(metrics.minimum_ns),
        millis(metrics.average_ns),
        millis(metrics.median_ns),
        millis(metrics.p95_ns),
        millis(metrics.maximum_ns),
    )
}

fn advance_benchmark(
    mut state: ResMut<DeveloperToolsState>,
    mut spatial: ResMut<SpatialExplorationState>,
    navigation: Res<NavigationState>,
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut spatial_camera: Query<&mut Transform, With<bevy_spatial::SpatialWorldCamera>>,
) {
    if navigation.current_screen != Some(ScreenId::BenchmarkLab) {
        return;
    }
    let Some(mut run) = state.benchmark_lab.run.take() else {
        return;
    };
    if run.complete {
        state.benchmark_lab.run = Some(run);
        return;
    }

    let seed = 0x5445_5553_4245_4E43_u64.wrapping_add(run.iteration);
    run.iteration = run.iteration.wrapping_add(1);
    let scale = run.stages[run.stage_index].scale;
    let started = Instant::now();
    if let Some(memory_bytes) = crate::benchmark_platform::process_resident_bytes() {
        run.memory_baseline_bytes.get_or_insert(memory_bytes);
        run.memory_peak_bytes = Some(
            run.memory_peak_bytes
                .unwrap_or(memory_bytes)
                .max(memory_bytes),
        );
    }
    let outcome = if run.workload == BenchmarkWorkload::SpatialSceneRendering {
        if run.scene_setup_ns.is_none() {
            let (width, height) = benchmark_spatial_dimensions(scale);
            let map = generate_local_map_with_layout(
                seed,
                format!("benchmark.spatial.{seed}"),
                LocalMapConfig { width, height },
                None,
            );
            bevy_spatial::start_benchmark_scene(&mut spatial, map);
            if state.benchmark_lab.original_camera_scale.is_none() {
                if let Some(mut camera) = spatial_camera.iter_mut().next() {
                    state.benchmark_lab.original_camera_scale = Some(camera.scale);
                    let span = f32::from(bevy_spatial::SURFACE_CHUNK_ACTIVE_TILE_SPAN);
                    let (view_width, view_height) = windows
                        .iter()
                        .next()
                        .map(|window| {
                            (
                                window.resolution.physical_width().max(1) as f32,
                                window.resolution.physical_height().max(1) as f32,
                            )
                        })
                        .unwrap_or((1280.0, 720.0));
                    let zoom = (span * 24.0 / view_width).min(span * 12.0 / view_height) * 0.95;
                    camera.scale = Vec3::splat(zoom.max(0.1));
                }
            }
            run.scene_setup_ns =
                Some(started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        }
        Ok(())
    } else if run.workload == BenchmarkWorkload::AssetPreparation {
        execute_asset_preparation_workload(scale, &mut images)
    } else if run.workload == BenchmarkWorkload::SurfaceChunkResidency {
        execute_benchmark_workload_with_peak_memory(
            run.workload,
            scale,
            seed,
            &mut run.memory_peak_bytes,
        )
    } else {
        execute_benchmark_workload(run.workload, scale, seed)
    };
    let workload_ns = if run.workload == BenchmarkWorkload::SpatialSceneRendering {
        run.scene_setup_ns.unwrap_or(0)
    } else {
        started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
    };
    let frame_ns = time.delta().as_nanos().min(u128::from(u64::MAX)) as u64;
    if let Some(memory_bytes) = crate::benchmark_platform::process_resident_bytes() {
        run.memory_baseline_bytes.get_or_insert(memory_bytes);
        run.memory_peak_bytes = Some(
            run.memory_peak_bytes
                .unwrap_or(memory_bytes)
                .max(memory_bytes),
        );
        run.memory_final_bytes = Some(memory_bytes);
    }

    match outcome {
        Ok(()) => {
            let previous_results = run.results.len();
            let finished = record_benchmark_sample(&mut run, workload_ns, frame_ns);
            if run.results.len() > previous_results {
                run.scene_setup_ns = None;
            }
            if finished {
                if run.workload == BenchmarkWorkload::SpatialSceneRendering {
                    bevy_spatial::stop_benchmark_scene(&mut spatial);
                }
                let elapsed_ms = run.started_at.elapsed().as_secs_f64() * 1_000.0;
                let report = format!(
                    "Benchmark complete: {} / {} in {:.1} ms.",
                    run.workload.label(),
                    run.profile.label(),
                    elapsed_ms
                );
                bevy::log::info!("{report}");
                state.benchmark_lab.message = Some(report);
            } else {
                state.benchmark_lab.message = Some(if run.warmups_remaining > 0 {
                    format!(
                        "Warm-up: {} sample(s) remaining in stage {}/{}.",
                        run.warmups_remaining,
                        run.stage_index + 1,
                        run.stages.len()
                    )
                } else {
                    let plan = run.stages[run.stage_index];
                    format!(
                        "Measuring stage {}/{}: sample {}/{}.",
                        run.stage_index + 1,
                        run.stages.len(),
                        run.completed_samples,
                        plan.measured_samples
                    )
                });
            }
            state.benchmark_lab.run = Some(run);
            if finished {
                state.dirty = true;
            }
        }
        Err(error) => {
            bevy_spatial::stop_benchmark_scene(&mut spatial);
            state.benchmark_lab.message = Some(format!("Benchmark failed: {error}"));
            state.dirty = true;
        }
    }
}

fn cleanup_benchmark_scene(
    mut state: ResMut<DeveloperToolsState>,
    mut spatial: ResMut<SpatialExplorationState>,
    navigation: Res<NavigationState>,
    mut spatial_camera: Query<&mut Transform, With<bevy_spatial::SpatialWorldCamera>>,
) {
    let keep_scene = navigation.current_screen == Some(ScreenId::BenchmarkLab)
        && state.benchmark_lab.run.as_ref().is_some_and(|run| {
            run.workload == BenchmarkWorkload::SpatialSceneRendering && !run.complete
        });
    if keep_scene {
        return;
    }

    bevy_spatial::stop_benchmark_scene(&mut spatial);
    if let Some(original_scale) = state.benchmark_lab.original_camera_scale.take() {
        if let Some(mut camera) = spatial_camera.iter_mut().next() {
            camera.scale = original_scale;
        }
    }
    if navigation.current_screen != Some(ScreenId::BenchmarkLab)
        && state
            .benchmark_lab
            .run
            .as_ref()
            .is_some_and(|run| !run.complete)
    {
        state.benchmark_lab.run = None;
        state.benchmark_lab.message =
            Some("Benchmark stopped because the Benchmark Lab was left.".into());
    }
}

fn render_benchmark_lab(
    commands: &mut Commands,
    navigation: &NavigationState,
    state: &DeveloperToolsState,
) {
    let root = bevy_presentation::spawn_screen(commands, "BENCHMARK LAB");
    let panel = bevy_presentation::spawn_panel(commands, root);
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        "Controlled workloads and rendered-scene measurements. No campaign state or save is modified.",
    );

    bevy_presentation::spawn_label(
        commands,
        panel,
        format!("Workload: {}", state.benchmark_lab.workload.label()),
    );
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        state.benchmark_lab.workload.description(),
    );
    bevy_presentation::spawn_label(
        commands,
        panel,
        format!("Profile: {}", state.benchmark_lab.profile.label()),
    );
    let base_warmups = match state.benchmark_lab.profile {
        BenchmarkProfile::Standard => 3,
        BenchmarkProfile::Stress | BenchmarkProfile::Scaling => 2,
    };
    let scene_settle = if state.benchmark_lab.workload == BenchmarkWorkload::SpatialSceneRendering {
        1
    } else {
        0
    };
    let warmups = base_warmups + scene_settle;
    let profile_description = match state.benchmark_lab.profile {
        BenchmarkProfile::Standard => {
            format!("{warmups} warm-up samples, then 24 measured samples.")
        }
        BenchmarkProfile::Stress => {
            format!("{warmups} warm-up samples, then 12 measured samples at the largest workload.")
        }
        BenchmarkProfile::Scaling => {
            format!("Three workload sizes; each gets {warmups} warm-up and 12 measured samples.")
        }
    };
    bevy_presentation::spawn_muted_label(commands, panel, profile_description);

    if let Some(run) = state.benchmark_lab.run.as_ref() {
        if run.complete {
            bevy_presentation::spawn_label(commands, panel, "RESULTS");
            for (index, result) in run.results.iter().enumerate() {
                bevy_presentation::spawn_muted_label(
                    commands,
                    panel,
                    format!(
                        "Stage {} — {}",
                        index + 1,
                        benchmark_scale_label(run.workload, result.scale)
                    ),
                );
                bevy_presentation::spawn_muted_label(
                    commands,
                    panel,
                    if run.workload == BenchmarkWorkload::SpatialSceneRendering {
                        format!("Map preparation CPU: {:.3} ms (one sample; frame timings measure the production spatial renderer).", result.cpu.average_ns as f64 / 1_000_000.0)
                    } else {
                        format!(
                            "{} ({} samples)",
                            format_benchmark_metrics(result.cpu),
                            result.cpu.samples
                        )
                    },
                );
                if let Some(frame) = result.frame {
                    let average_fps = if frame.average_ns == 0 {
                        0.0
                    } else {
                        1_000_000_000.0 / frame.average_ns as f64
                    };
                    let slowest_sample_fps = if frame.maximum_ns == 0 {
                        0.0
                    } else {
                        1_000_000_000.0 / frame.maximum_ns as f64
                    };
                    bevy_presentation::spawn_muted_label(
                        commands,
                        panel,
                        format!(
                            "Observed frame: avg {:.2} ms ({:.1} FPS), p95 {:.2} ms, slowest sample {:.1} FPS.",
                            frame.average_ns as f64 / 1_000_000.0,
                            average_fps,
                            frame.p95_ns as f64 / 1_000_000.0,
                            slowest_sample_fps
                        ),
                    );
                }
            }
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                format!(
                    "Target: {} / {} / {}.",
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    if cfg!(debug_assertions) {
                        "debug build"
                    } else {
                        "release build"
                    }
                ),
            );
            for result in &run.results {
                if let Some(memory) = result.memory {
                    let mib = |bytes: u64| bytes as f64 / 1_048_576.0;
                    let change = memory.final_bytes as i128 - memory.baseline_bytes as i128;
                    bevy_presentation::spawn_muted_label(
                        commands,
                        panel,
                        format!(
                            "Process RSS: start {:.1} MiB, peak sampled {:.1} MiB, end {:.1} MiB, change {:+.1} MiB.",
                            mib(memory.baseline_bytes), mib(memory.peak_bytes), mib(memory.final_bytes),
                            change as f64 / 1_048_576.0
                        ),
                    );
                }
            }
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                format!(
                    "Process RSS sampling: {}.",
                    if cfg!(any(target_os = "linux", target_os = "android")) {
                        "available via procfs"
                    } else {
                        "unavailable on this target"
                    }
                ),
            );
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                "GPU execution timing: unavailable; the active renderer does not expose timestamp-query results to Benchmark Lab.",
            );
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                "GPU memory: unavailable; wgpu exposes no portable per-process VRAM counter.",
            );
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                "Allocator statistics: unavailable; the system allocator is intentionally not replaced or globally instrumented.",
            );
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                "Frame pacing is sampled while the scene is rendered, but includes the Benchmark Lab UI and other active systems; it is not GPU-only timing.",
            );
        } else {
            bevy_presentation::spawn_label(
                commands,
                panel,
                format!("Benchmark in progress: {}.", run.workload.label()),
            );
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                "Samples are collected while this screen remains static to minimize measurement overhead. Results appear when the run completes.",
            );
        }
    } else {
        bevy_presentation::spawn_muted_label(
            commands,
            panel,
            "Select a workload and profile, then start a benchmark.",
        );
    }

    if let Some(message) = state.benchmark_lab.message.as_deref() {
        bevy_presentation::spawn_muted_label(commands, panel, message);
    }

    for (index, (icon, label)) in BENCHMARK_ACTIONS.iter().enumerate() {
        let dynamic_label = if index == 2
            && state
                .benchmark_lab
                .run
                .as_ref()
                .is_some_and(|run| !run.complete)
        {
            "Stop benchmark"
        } else {
            *label
        };
        let button =
            bevy_presentation::spawn_action_button(commands, panel, index, *icon, dynamic_label);
        if navigation.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn render_world_lab(
    commands: &mut Commands,
    navigation: &NavigationState,
    state: &DeveloperToolsState,
    spatial: &SpatialExplorationState,
) {
    let root = bevy_presentation::spawn_screen(commands, "WORLD LAB");
    bevy_presentation::spawn_muted_label(
        commands,
        root,
        "Disposable spatial sandbox. Nothing here is written to campaign worlds or saves.",
    );

    let workspace = commands.spawn(lab_workspace_node()).id();
    commands.entity(root).add_child(workspace);
    let preview_panel = spawn_world_lab_panel(commands, workspace);
    let controls = spawn_world_lab_panel(commands, workspace);

    let (width, height) =
        WORLD_LAB_SIZES[state.world_lab.size_index.min(WORLD_LAB_SIZES.len() - 1)];
    bevy_presentation::spawn_label(commands, controls, "GENERATION SETTINGS");
    bevy_presentation::spawn_muted_label(
        commands,
        controls,
        format!("World seed: {}", state.world_lab.seed),
    );
    if let Some(scenario) = state.world_lab_scenario.as_ref() {
        if let Some(location) = scenario.world.locations.get(state.world_lab.location_index) {
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                format!(
                    "World location {}/{}: {} (ID {})",
                    state.world_lab.location_index + 1,
                    scenario.world.locations.len(),
                    location.name,
                    location.id
                ),
            );
        }
    }
    bevy_presentation::spawn_muted_label(
        commands,
        controls,
        format!("Map dimensions: {width} x {height}"),
    );
    bevy_presentation::spawn_muted_label(
        commands,
        controls,
        format!(
            "Spatial layout: {}",
            if state.world_lab.shrine_layout {
                "Old Shrine chamber"
            } else {
                "Procedural"
            }
        ),
    );

    let map = bevy_spatial::sandbox_map(spatial);
    let map_is_current =
        state.world_lab_generated_options == Some(state.world_lab) && map.is_some();
    spawn_world_lab_map_preview(
        commands,
        preview_panel,
        "MAP PREVIEW",
        "Legend: @ entry | ? discovery | E passage | N NPC | C remains | P prop | # wall | . floor | : ash | % rubble",
        map.map(world_lab_map_preview),
        "Choose Generate Map to create a reproducible spatial layout.",
    );
    if let Some(map) = map {
        bevy_presentation::spawn_muted_label(
            commands,
            preview_panel,
            format!(
                "Seed {} | {} tiles | {} walls | {} props | {} discoveries | {} passages | {} actor placements",
                map.seed,
                usize::from(map.width) * usize::from(map.height),
                map.terrain.iter().filter(|terrain| **terrain == Terrain::Wall).count(),
                map.props.len(),
                map.points_of_interest.len(),
                map.exits.len(),
                map.interactables.len()
            ),
        );
        if !map_is_current {
            bevy_presentation::spawn_muted_label(
                commands,
                preview_panel,
                "Previous generated map. Update it with Generate Map after changing settings.",
            );
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                "The preview does not match the current settings. Generate a map before play-testing.",
            );
        }
    } else {
        bevy_presentation::spawn_muted_label(commands, controls, "No map generated yet.");
    }
    if let Some(status) = state.world_lab_status.as_deref() {
        bevy_presentation::spawn_muted_label(commands, controls, status);
    }

    for (index, (icon, label)) in WORLD_LAB_ACTIONS.iter().enumerate() {
        let button =
            bevy_presentation::spawn_action_button(commands, controls, index, *icon, *label);
        if navigation.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn render_world_lab_editor(
    commands: &mut Commands,
    navigation: &NavigationState,
    state: &DeveloperToolsState,
    spatial: &SpatialExplorationState,
) {
    let root = bevy_presentation::spawn_screen(commands, "WORLD LAB | MAP EDITOR");
    bevy_presentation::spawn_muted_label(
        commands,
        root,
        "Changes affect only this temporary map. Edit terrain, props, discoveries, passages to connected world locations, and placements for real sandbox NPCs/remains.",
    );

    let workspace = commands.spawn(lab_workspace_node()).id();
    commands.entity(root).add_child(workspace);
    let preview_panel = spawn_world_lab_panel(commands, workspace);
    let controls = spawn_world_lab_panel(commands, workspace);

    if let Some(map) = bevy_spatial::sandbox_map(spatial) {
        let cursor = world_lab_cursor(state, map);
        bevy_presentation::spawn_label(commands, controls, "SELECTED CELL");
        bevy_presentation::spawn_muted_label(
            commands,
            controls,
            world_lab_cell_details(map, cursor),
        );
        bevy_presentation::spawn_muted_label(
            commands,
            controls,
            format!(
                "Editor tool: {}",
                world_lab_editor_tool_name(state.world_lab_editor_tool)
            ),
        );
        match state.world_lab_editor_tool {
            WorldLabEditorTool::Prop => {
                let prop_kind = state.world_lab_prop_kind.unwrap_or(SpatialPropKind::Pillar);
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!("Prop type: {}", world_lab_prop_name(prop_kind)),
                );
            }
            WorldLabEditorTool::Passage => {
                if let Some((destination_id, destination_name)) =
                    selected_world_lab_destination(state)
                {
                    bevy_presentation::spawn_muted_label(
                        commands,
                        controls,
                        format!("Selected destination: {destination_name} (world location {destination_id})"),
                    );
                } else {
                    bevy_presentation::spawn_muted_label(
                        commands,
                        controls,
                        "No unconnected destination is available. Remove an existing passage to make that route available again.",
                    );
                }
            }
            WorldLabEditorTool::Actor => {
                if let Some(actor) = selected_world_lab_actor(state) {
                    bevy_presentation::spawn_muted_label(
                        commands,
                        controls,
                        format!(
                            "Selected world actor: {} (entity {})",
                            actor.label, actor.entity_id
                        ),
                    );
                } else {
                    bevy_presentation::spawn_muted_label(
                        commands,
                        controls,
                        "No NPC or searchable remains are available at this location.",
                    );
                }
            }
            WorldLabEditorTool::PointOfInterest => {}
            WorldLabEditorTool::Room => {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!("Selected room group: {}", state.world_lab_room_index + 1),
                );
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    "Place assigns the selected walkable cell. Remove clears its membership.",
                );
            }
            WorldLabEditorTool::Door => {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!("New door state: {:?}", state.world_lab_door_state),
                );
                bevy_presentation::spawn_muted_label(commands, controls, "Place creates a door on an available east/south boundary between different rooms.");
            }
        }
        if let Some(held_id) = state.world_lab_held_prop.as_deref() {
            if let Some(prop) = map.props.iter().find(|prop| prop.id == held_id) {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!(
                        "Moving {} from ({}, {}). Move the cursor, then choose Pick up / drop selected object.",
                        world_lab_prop_name(prop.kind), prop.position.x, prop.position.y
                    ),
                );
            }
        }
        if let Some(held_id) = state.world_lab_held_point_of_interest.as_deref() {
            if let Some(point) = map
                .points_of_interest
                .iter()
                .find(|point| point.id == held_id)
            {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!(
                        "Moving {} from ({}, {}). Move the cursor, then choose Pick up / drop selected object.",
                        point.title, point.position.x, point.position.y
                    ),
                );
            }
        }
        if let Some(held_id) = state.world_lab_held_passage.as_deref() {
            if let Some(exit) = map.exits.iter().find(|exit| exit.id == held_id) {
                bevy_presentation::spawn_muted_label(
                    commands,
                    controls,
                    format!(
                        "Moving passage to location {} from ({}, {}). Choose another edge cell and drop it.",
                        exit.target_location_id, exit.position.x, exit.position.y
                    ),
                );
            }
        }
        if let Some((entity_id, kind)) = state.world_lab_held_actor {
            let label = state
                .world_lab_scenario
                .as_ref()
                .and_then(|scenario| {
                    scenario
                        .actors
                        .iter()
                        .find(|actor| actor.entity_id == entity_id)
                })
                .map(|actor| actor.label.as_str())
                .unwrap_or(match kind {
                    SpatialEntityKind::Npc => "NPC",
                    SpatialEntityKind::Corpse => "searchable remains",
                });
            bevy_presentation::spawn_muted_label(
                commands,
                controls,
                format!("Moving {label} (entity {entity_id}). Choose a free cell and drop it."),
            );
        }
        let preview = world_lab_map_preview_with_all_holds(
            map,
            Some(cursor),
            state.world_lab_held_prop.as_deref(),
            state.world_lab_held_point_of_interest.as_deref(),
            state.world_lab_held_passage.as_deref(),
            state.world_lab_held_actor.map(|(entity_id, _)| entity_id),
        );
        spawn_world_lab_map_preview(
            commands,
            preview_panel,
            "EDIT PREVIEW",
            "Legend: X cursor | H prop | Q discovery | D passage | A actor | @ entry | ? discovery | E passage | N NPC | C remains | P prop | # wall | . floor | : ash | % rubble",
            Some(preview),
            "Generate a map first.",
        );
    } else {
        spawn_world_lab_map_preview(
            commands,
            preview_panel,
            "EDIT PREVIEW",
            "",
            None,
            "Generate a map first.",
        );
        bevy_presentation::spawn_muted_label(commands, controls, "No temporary map is available.");
    }
    if let Some(status) = state.world_lab_status.as_deref() {
        bevy_presentation::spawn_muted_label(commands, controls, status);
    }
    for (index, (icon, label)) in WORLD_LAB_EDITOR_ACTIONS.iter().enumerate() {
        let button =
            bevy_presentation::spawn_action_button(commands, controls, index, *icon, *label);
        if navigation.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn render_world_lab_fixtures(
    commands: &mut Commands,
    navigation: &NavigationState,
    state: &DeveloperToolsState,
) {
    let root = bevy_presentation::spawn_screen(commands, "WORLD LAB | FIXTURES");
    bevy_presentation::spawn_muted_label(
        commands,
        root,
        "Reusable spatial maps are stored separately from campaign saves. Import validates a fixture before it replaces the temporary sandbox.",
    );

    let workspace = commands.spawn(lab_workspace_node()).id();
    commands.entity(root).add_child(workspace);
    let preview_panel = spawn_world_lab_panel(commands, workspace);
    let controls = spawn_world_lab_panel(commands, workspace);

    let selected_fixture = state.world_lab_fixtures.get(navigation.selected);
    spawn_world_lab_map_preview(
        commands,
        preview_panel,
        "FIXTURE PREVIEW",
        "Legend: @ entry | ? discovery | E passage | N NPC | C remains | P prop | # wall | . floor | : ash | % rubble",
        selected_fixture
            .and_then(|fixture| fixture.map.as_ref())
            .map(world_lab_map_preview),
        "Select a valid fixture to preview its map.",
    );
    if let Some(fixture) = selected_fixture {
        bevy_presentation::spawn_label(commands, preview_panel, &fixture.name);
        bevy_presentation::spawn_muted_label(commands, preview_panel, &fixture.details);
        if let Some(error) = fixture.error.as_deref() {
            bevy_presentation::spawn_muted_label(commands, preview_panel, error);
        }
    } else if state.world_lab_fixtures.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            preview_panel,
            "No fixtures are available yet. Save a generated map or import a .json fixture.",
        );
    }

    if state.world_lab_fixtures.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            controls,
            "No fixtures found. Save the current map or import a .json fixture.",
        );
    }
    for (index, fixture) in state.world_lab_fixtures.iter().enumerate() {
        let button = bevy_presentation::spawn_action_button_with_detail(
            commands,
            controls,
            index,
            if fixture.error.is_some() {
                "cancel"
            } else {
                "folder"
            },
            &fixture.name,
            &fixture.details,
        );
        if navigation.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }

    let import_index = state.world_lab_fixtures.len();
    let import = bevy_presentation::spawn_action_button(
        commands,
        controls,
        import_index,
        "folder",
        "Import fixture",
    );
    if navigation.selected == import_index {
        commands
            .entity(import)
            .insert(bevy_presentation::UiSelected);
    }
    let refresh_index = import_index + 1;
    let refresh = bevy_presentation::spawn_action_button(
        commands,
        controls,
        refresh_index,
        "continue",
        "Refresh fixture list",
    );
    if navigation.selected == refresh_index {
        commands
            .entity(refresh)
            .insert(bevy_presentation::UiSelected);
    }
    let back_index = refresh_index + 1;
    let back = bevy_presentation::spawn_action_button(
        commands,
        controls,
        back_index,
        "back",
        "Back to World Lab",
    );
    if navigation.selected == back_index {
        commands.entity(back).insert(bevy_presentation::UiSelected);
    }
    if let Some(status) = state.world_lab_status.as_deref() {
        bevy_presentation::spawn_muted_label(commands, controls, status);
    }
}

fn developer_tools_screen_requires_render(
    rendered_screen: Option<ScreenId>,
    active_screen: ScreenId,
    dirty: bool,
) -> bool {
    rendered_screen != Some(active_screen) || dirty
}

#[allow(clippy::too_many_arguments)]
fn render_if_active(
    mut commands: Commands,
    navigation: Res<NavigationState>,
    mut state: ResMut<DeveloperToolsState>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<PortraitImageCache>,
    spatial: Res<SpatialExplorationState>,
    roots: Query<Entity, With<BevyScreenRoot>>,
    character_lab_roots: Query<Entity, With<CharacterLabRoot>>,
    character_lab_workspaces: Query<Entity, With<CharacterLabWorkspace>>,
    character_lab_viewers: Query<Entity, With<CharacterLabViewerHost>>,
    character_lab_controls: Query<Entity, With<CharacterLabControlsHost>>,
    children: Query<&Children>,
) {
    let Some(screen) = navigation
        .current_screen
        .filter(|screen| is_developer_tool_screen(*screen))
    else {
        state.rendered_screen = None;
        return;
    };
    if !developer_tools_screen_requires_render(state.rendered_screen, screen, state.dirty) {
        return;
    }

    if screen == ScreenId::CharacterLab && state.rendered_screen == Some(screen) {
        if let (Some(root), Some(workspace), Some(viewer), Some(controls)) = (
            character_lab_roots.iter().next(),
            character_lab_workspaces.iter().next(),
            character_lab_viewers.iter().next(),
            character_lab_controls.iter().next(),
        ) {
            render_character_lab(
                &mut commands,
                &navigation,
                &state,
                &mut images,
                &mut cache,
                Some((root, workspace, viewer, controls)),
                &children,
            );
            state.dirty = false;
            return;
        }
    }

    for root in &roots {
        commands.entity(root).despawn();
    }
    match screen {
        ScreenId::DeveloperTools => render_hub(&mut commands, &navigation),
        ScreenId::CharacterLab => render_character_lab(
            &mut commands,
            &navigation,
            &state,
            &mut images,
            &mut cache,
            None,
            &children,
        ),
        ScreenId::WorldLab => render_world_lab(&mut commands, &navigation, &state, &spatial),
        ScreenId::WorldLabEditor => {
            render_world_lab_editor(&mut commands, &navigation, &state, &spatial)
        }
        ScreenId::WorldLabFixtures => render_world_lab_fixtures(&mut commands, &navigation, &state),
        ScreenId::BenchmarkLab => render_benchmark_lab(&mut commands, &navigation, &state),
        _ => {}
    }
    state.rendered_screen = Some(screen);
    state.dirty = false;
}

#[cfg(test)]
#[path = "../tests/unit/bevy_dev_tools.rs"]
mod tests;
