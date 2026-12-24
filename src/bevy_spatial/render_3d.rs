//! Native three-dimensional presentation for the streamed spatial world.
//!
//! The camera preserves the existing three-quarter screen projection while
//! terrain and imported character scenes are rendered as real 3D geometry.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::camera::{visibility::RenderLayers, ScalingMode};
use bevy::ecs::system::SystemParam;
use bevy::gltf::Gltf;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::prelude::*;

use crate::spatial_chunks::{GlobalSpatialPosition, SpatialOrigin};
use crate::spatial_streaming::{SurfaceChunkCoordinate, SurfaceHeightfieldChunk};

use super::{Biome, NavigationState, ScreenId, SpatialExplorationState, SurfaceWaterFeature};

const PIXELS_PER_METRE: f32 = 8.485_281;
const TERRAIN_HEIGHT_VISUAL_SCALE: f32 = 0.010_887_8;
const CAMERA_DISTANCE: f32 = 128.0;
const PLAYER_MODEL_REFERENCE: &str = "spatial/models/characters/player.glb";
// The processed Meshy candidate measures 1.900226 m from its ground pivot.
// Match the legacy player's 24 px presentation height during the mixed-renderer
// transition; this is visual calibration only and does not change physics.
const PLAYER_MODEL_SOURCE_HEIGHT_METRES: f32 = 1.900_226;
const PLAYER_MODEL_TARGET_HEIGHT_PX: f32 = super::PLAYER_SPRITE_HEIGHT;
const PLAYER_MODEL_VISUAL_SCALE: f32 =
    PLAYER_MODEL_TARGET_HEIGHT_PX / (PLAYER_MODEL_SOURCE_HEIGHT_METRES * PIXELS_PER_METRE);

#[derive(Component)]
pub(crate) struct SpatialWorldCamera3d;

#[derive(Resource)]
struct SurfaceMaterials {
    land: Handle<StandardMaterial>,
    water: Handle<StandardMaterial>,
    backdrop: Handle<StandardMaterial>,
}

#[derive(Clone, Copy)]
struct ChunkEntities {
    backdrop: Entity,
    land: Option<Entity>,
    water: Option<Entity>,
    modification_signature: u64,
}

#[derive(Resource, Default)]
struct SurfaceSceneCache {
    key: Option<super::SurfaceTerrainMeshCacheKey>,
    chunks: HashMap<SurfaceChunkCoordinate, ChunkEntities>,
}

#[derive(Resource, Default)]
struct PlayerModelAssets {
    gltf: Option<Handle<Gltf>>,
    scene: Option<Handle<WorldAsset>>,
    animation_graph: Option<Handle<AnimationGraph>>,
    idle_node: Option<AnimationNodeIndex>,
    walk_node: Option<AnimationNodeIndex>,
    checked: bool,
}

#[derive(Resource, Default)]
struct PlayerModelInstance {
    root: Option<Entity>,
}

#[derive(Component)]
struct PlayerModelRoot;

#[derive(Component)]
struct PlayerModelAnimationBinding {
    idle_node: AnimationNodeIndex,
    walk_node: AnimationNodeIndex,
    walking: bool,
}

#[derive(SystemParam)]
struct PlayerModelSyncResources<'w> {
    navigation: Res<'w, NavigationState>,
    state: Res<'w, SpatialExplorationState>,
    assets: Res<'w, PlayerModelAssets>,
    asset_server: Res<'w, AssetServer>,
    runtime_state: Res<'w, crate::bevy_gameplay::GameplayRuntimeState>,
}

#[derive(SystemParam)]
struct PlayerModelSyncQueries<'w, 's> {
    player_sprites:
        Query<'w, 's, (Entity, &'static Transform, &'static Sprite), With<super::SpatialPlayer>>,
    children: Query<'w, 's, &'static Children>,
    model_animations: Query<
        'w,
        's,
        (
            Entity,
            &'static mut AnimationPlayer,
            Option<&'static mut AnimationTransitions>,
            Option<&'static mut PlayerModelAnimationBinding>,
        ),
    >,
}

pub(crate) fn spawn_camera(commands: &mut Commands) {
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.025, 0.032, 0.038)),
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 720.0 / PIXELS_PER_METRE,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(
            CAMERA_DISTANCE * 0.612_372_4,
            CAMERA_DISTANCE * 0.5,
            CAMERA_DISTANCE * 0.612_372_4,
        )
        .looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::layer(1),
        SpatialWorldCamera3d,
    ));

    // Real-time shadow maps remain opt-in. Older mobile GPUs can exhaust their
    // graphics memory when large shadow atlases are allocated.
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.9, -0.55, 0.0)),
        RenderLayers::layer(1),
    ));
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<SurfaceSceneCache>()
        .init_resource::<PlayerModelInstance>()
        .add_systems(Startup, setup_assets)
        .add_systems(Update, prepare_player_model)
        .add_systems(Update, sync_camera.after(super::update_spatial_world))
        .add_systems(
            Update,
            (render_surface_chunks, sync_player_model)
                .chain()
                .after(super::render_spatial_screen),
        );
}

fn setup_assets(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(SurfaceMaterials {
        land: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.94,
            metallic: 0.0,
            ..default()
        }),
        water: materials.add(StandardMaterial {
            base_color: Color::srgb(0.10, 0.19, 0.24),
            perceptual_roughness: 0.32,
            metallic: 0.02,
            ..default()
        }),
        backdrop: materials.add(StandardMaterial {
            base_color: Color::srgb(0.075, 0.088, 0.075),
            perceptual_roughness: 1.0,
            metallic: 0.0,
            ..default()
        }),
    });

    let gltf = match crate::asset_loading::stage_gltf_for_asset_server(PLAYER_MODEL_REFERENCE) {
        Ok(Some(path)) => Some(asset_server.load(format!("mod_assets://{path}"))),
        Ok(None) => None,
        Err(error) => {
            warn!("{error}");
            None
        }
    };
    commands.insert_resource(PlayerModelAssets { gltf, ..default() });
}

fn prepare_player_model(
    mut assets: ResMut<PlayerModelAssets>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if assets.checked {
        return;
    }
    let Some(gltf_handle) = assets.gltf.as_ref() else {
        assets.checked = true;
        return;
    };
    let Some(gltf) = gltfs.get(gltf_handle) else {
        return;
    };
    assets.checked = true;

    let Some(idle) = gltf.named_animations.get("Idle").cloned() else {
        warn!("Player GLB is missing the required named 'Idle' animation; keeping the existing player visual");
        return;
    };
    let Some(walk) = gltf.named_animations.get("Walk").cloned() else {
        warn!("Player GLB is missing the required named 'Walk' animation; keeping the existing player visual");
        return;
    };
    let Some(scene) = gltf
        .default_scene
        .clone()
        .or_else(|| gltf.scenes.first().cloned())
    else {
        warn!("Player GLB contains no scene; keeping the existing player visual");
        return;
    };

    let (graph, nodes) = AnimationGraph::from_clips([idle, walk]);
    if nodes.len() < 2 {
        warn!("Player GLB did not produce both required animation graph nodes");
        return;
    }
    assets.scene = Some(scene);
    assets.animation_graph = Some(graphs.add(graph));
    assets.idle_node = Some(nodes[0]);
    assets.walk_node = Some(nodes[1]);
}

type SpatialCameraSourceQuery<'w, 's> = Query<
    'w,
    's,
    (&'static Camera, &'static Transform),
    (
        With<super::SpatialWorldCamera>,
        Without<SpatialWorldCamera3d>,
    ),
>;

type SpatialCameraTargetQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Camera,
        &'static mut Transform,
        &'static mut Projection,
    ),
    (
        With<SpatialWorldCamera3d>,
        Without<super::SpatialWorldCamera>,
    ),
>;

fn sync_camera(
    state: Res<SpatialExplorationState>,
    navigation: Res<NavigationState>,
    // These cameras share Camera and Transform components, so make their
    // entity sets explicitly disjoint for Bevy's runtime query validation.
    source: SpatialCameraSourceQuery,
    mut target: SpatialCameraTargetQuery,
) {
    let Ok((source_camera, source_transform)) = source.single() else {
        return;
    };
    let Ok((mut target_camera, mut target_transform, mut projection)) = target.single_mut() else {
        return;
    };
    target_camera.viewport = source_camera.viewport.clone();
    target_camera.is_active = navigation.current_screen == Some(ScreenId::SpatialExploration)
        || (state.benchmark_mode && navigation.current_screen == Some(ScreenId::BenchmarkLab));

    let viewport_height = source_camera
        .logical_viewport_size()
        .map(|size| size.y)
        .filter(|height| height.is_finite() && *height > 0.0)
        .unwrap_or(720.0);
    let camera_scale = source_transform
        .scale
        .x
        .abs()
        .max(source_transform.scale.y.abs())
        .clamp(0.01, 100.0);

    if let Projection::Orthographic(orthographic) = &mut *projection {
        orthographic.scaling_mode = ScalingMode::FixedVertical {
            viewport_height: viewport_height / PIXELS_PER_METRE,
        };
        orthographic.scale = camera_scale;
    }

    // Invert the legacy 2D ground projection. This keeps its follow position,
    // zoom and screen framing continuous while the world itself becomes 3D.
    let screen_x = source_transform.translation.x;
    let screen_y = source_transform.translation.y;
    let focus = state
        .physics_global_position
        .zip(state.presentation_origin)
        .and_then(|(global, origin)| {
            let local = origin.to_local(global)?.to_world_units_f32()?;
            let player_screen = super::project_global_surface_position(global, origin)?;
            let camera_delta_x = (screen_x - player_screen.x) / 6.0;
            let camera_delta_y = -(screen_y - player_screen.y) / 3.0;
            Some(Vec3::new(
                local[0] + (camera_delta_x + camera_delta_y) * 0.5,
                local[1] * TERRAIN_HEIGHT_VISUAL_SCALE,
                local[2] + (camera_delta_y - camera_delta_x) * 0.5,
            ))
        })
        .unwrap_or_else(|| {
            let diagonal_x = screen_x / 6.0;
            let diagonal_y = -screen_y / 3.0;
            Vec3::new(
                (diagonal_x + diagonal_y) * 0.5,
                0.0,
                (diagonal_y - diagonal_x) * 0.5,
            )
        });
    let camera_direction = Vec3::new(0.612_372_4, 0.5, 0.612_372_4);
    *target_transform = Transform::from_translation(focus + camera_direction * CAMERA_DISTANCE)
        .looking_at(focus, Vec3::Y);

    // No spatial origin means the renderer is outside a live spatial session.
    if state.presentation_origin.is_none() {
        target_transform.translation = Vec3::new(
            CAMERA_DISTANCE * 0.612_372_4,
            CAMERA_DISTANCE * 0.5,
            CAMERA_DISTANCE * 0.612_372_4,
        );
        target_transform.rotation = Transform::from_translation(target_transform.translation)
            .looking_at(Vec3::ZERO, Vec3::Y)
            .rotation;
    }
}

fn render_surface_chunks(
    mut commands: Commands,
    navigation: Res<NavigationState>,
    state: Res<SpatialExplorationState>,
    materials: Res<SurfaceMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cache: ResMut<SurfaceSceneCache>,
) {
    let active_screen = navigation.current_screen == Some(ScreenId::SpatialExploration)
        || (state.benchmark_mode && navigation.current_screen == Some(ScreenId::BenchmarkLab));
    let Some(origin) = state.presentation_origin else {
        clear_chunk_entities(&mut commands, &mut cache);
        cache.key = None;
        return;
    };
    let Some(surface) = state.surface.as_ref() else {
        clear_chunk_entities(&mut commands, &mut cache);
        cache.key = None;
        return;
    };
    if !active_screen || state.surface_chunk_residency.geometry_count() == 0 {
        clear_chunk_entities(&mut commands, &mut cache);
        cache.key = None;
        return;
    }

    let key = super::SurfaceTerrainMeshCacheKey::new(surface);
    if cache.key != Some(key) {
        clear_chunk_entities(&mut commands, &mut cache);
        cache.key = Some(key);
    }

    let active = state
        .surface_chunk_residency
        .active_coordinates()
        .collect::<HashSet<_>>();
    let stale = cache
        .chunks
        .keys()
        .copied()
        .filter(|coordinate| !active.contains(coordinate))
        .collect::<Vec<_>>();
    for coordinate in stale {
        if let Some(entities) = cache.chunks.remove(&coordinate) {
            despawn_chunk(&mut commands, entities);
        }
    }

    for coordinate in active.iter().copied() {
        let Some(resident) = state.surface_chunk_residency.chunk(coordinate) else {
            continue;
        };
        let signature = resident.modification_signature;
        let needs_rebuild = cache
            .chunks
            .get(&coordinate)
            .is_none_or(|entities| entities.modification_signature != signature);
        if needs_rebuild {
            if let Some(previous) = cache.chunks.remove(&coordinate) {
                despawn_chunk(&mut commands, previous);
            }
            let geometry = resident.geometry.as_ref();
            let backdrop_mesh = backdrop_mesh();
            let backdrop = commands
                .spawn((
                    Mesh3d(meshes.add(backdrop_mesh)),
                    MeshMaterial3d(materials.backdrop.clone()),
                    RenderLayers::layer(1),
                ))
                .id();
            let land = geometry.and_then(surface_land_mesh).map(|mesh| {
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(materials.land.clone()),
                        RenderLayers::layer(1),
                    ))
                    .id()
            });
            let water = geometry.and_then(surface_water_mesh).map(|mesh| {
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(materials.water.clone()),
                        RenderLayers::layer(1),
                    ))
                    .id()
            });
            cache.chunks.insert(
                coordinate,
                ChunkEntities {
                    backdrop,
                    land,
                    water,
                    modification_signature: signature,
                },
            );
        }

        if let Some(entities) = cache.chunks.get(&coordinate).copied() {
            if let Some(translation) = chunk_translation(coordinate, origin) {
                let transform = Transform::from_translation(translation);
                commands.entity(entities.backdrop).insert(transform);
                if let Some(entity) = entities.land {
                    commands.entity(entity).insert(transform);
                }
                if let Some(entity) = entities.water {
                    commands.entity(entity).insert(transform);
                }
            }
        }
    }
}

fn clear_chunk_entities(commands: &mut Commands, cache: &mut SurfaceSceneCache) {
    for entities in cache.chunks.drain().map(|(_, entities)| entities) {
        despawn_chunk(commands, entities);
    }
}

fn despawn_chunk(commands: &mut Commands, entities: ChunkEntities) {
    commands.entity(entities.backdrop).despawn();
    if let Some(entity) = entities.land {
        commands.entity(entity).despawn();
    }
    if let Some(entity) = entities.water {
        commands.entity(entity).despawn();
    }
}

fn chunk_translation(coordinate: SurfaceChunkCoordinate, origin: SpatialOrigin) -> Option<Vec3> {
    let (x_mm, z_mm) = coordinate.origin_xz_mm()?;
    let global_origin = origin.global_position();
    let local = origin.to_local(GlobalSpatialPosition::from_millimetres(
        x_mm,
        global_origin.y_mm,
        z_mm,
    ))?;
    Some(Vec3::new(
        local.x_mm as f32 / 1_000.0,
        -(global_origin.y_mm as f32 / 1_000.0) * TERRAIN_HEIGHT_VISUAL_SCALE,
        local.z_mm as f32 / 1_000.0,
    ))
}

fn backdrop_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [0.0, -0.2, 0.0],
            [16.0, -0.2, 0.0],
            [0.0, -0.2, 16.0],
            [16.0, -0.2, 16.0],
        ],
    );
    mesh.insert_indices(Indices::U16(vec![0, 2, 1, 1, 2, 3]));
    mesh.compute_normals();
    mesh
}

fn surface_land_mesh(chunk: &SurfaceHeightfieldChunk) -> Option<Mesh> {
    if chunk.triangles.is_empty() {
        return None;
    }
    let positions = chunk
        .vertices
        .iter()
        .map(|vertex| {
            [
                f32::from(vertex.x_mm) / 1_000.0,
                vertex.elevation_mm.unwrap_or_default() as f32 / 1_000.0
                    * TERRAIN_HEIGHT_VISUAL_SCALE,
                f32::from(vertex.z_mm) / 1_000.0,
            ]
        })
        .collect::<Vec<_>>();
    let colors = chunk
        .vertices
        .iter()
        .map(|vertex| biome_color(vertex.biome))
        .collect::<Vec<_>>();
    let indices = chunk
        .triangles
        .iter()
        .flat_map(|triangle| triangle.iter().copied())
        .collect::<Vec<_>>();

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U16(indices));
    mesh.compute_normals();
    Some(mesh)
}

fn surface_water_mesh(chunk: &SurfaceHeightfieldChunk) -> Option<Mesh> {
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
                if water_vertices >= 2 {
                    indices.extend(
                        triangle
                            .map(|index| u16::try_from(index).ok())
                            .into_iter()
                            .collect::<Option<Vec<_>>>()?,
                    );
                }
            }
        }
    }
    if indices.is_empty() {
        return None;
    }
    let positions = chunk
        .vertices
        .iter()
        .map(|vertex| {
            [
                f32::from(vertex.x_mm) / 1_000.0,
                0.015,
                f32::from(vertex.z_mm) / 1_000.0,
            ]
        })
        .collect::<Vec<_>>();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U16(indices));
    mesh.compute_normals();
    Some(mesh)
}

fn biome_color(biome: Biome) -> [f32; 4] {
    match biome {
        Biome::Ocean => [0.12, 0.19, 0.23, 1.0],
        Biome::Coast => [0.40, 0.35, 0.26, 1.0],
        Biome::Desert => [0.48, 0.37, 0.22, 1.0],
        Biome::Grassland => [0.27, 0.35, 0.22, 1.0],
        Biome::TemperateForest => [0.19, 0.29, 0.21, 1.0],
        Biome::Taiga => [0.18, 0.27, 0.25, 1.0],
        Biome::Tundra => [0.40, 0.41, 0.37, 1.0],
        Biome::Alpine => [0.38, 0.40, 0.40, 1.0],
    }
}

fn sync_player_model(
    mut commands: Commands,
    resources: PlayerModelSyncResources,
    mut instance: ResMut<PlayerModelInstance>,
    mut queries: PlayerModelSyncQueries,
) {
    let active_screen = resources.navigation.current_screen == Some(ScreenId::SpatialExploration);
    if !active_screen {
        if let Some(root) = instance.root.take() {
            commands.entity(root).despawn();
        }
        return;
    }
    let (Some(scene), Some(graph), Some(idle_node), Some(walk_node)) = (
        resources.assets.scene.as_ref(),
        resources.assets.animation_graph.as_ref(),
        resources.assets.idle_node,
        resources.assets.walk_node,
    ) else {
        return;
    };
    let Ok((player_entity, player_transform, sprite)) = queries.player_sprites.single() else {
        if let Some(root) = instance.root {
            commands.entity(root).insert(Visibility::Hidden);
        }
        return;
    };

    let loaded = resources.asset_server.is_loaded_with_dependencies(scene);
    if instance.root.is_none() {
        let root = commands
            .spawn((
                WorldAssetRoot(scene.clone()),
                PlayerModelRoot,
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(1),
            ))
            .id();
        instance.root = Some(root);
    }
    let Some(root) = instance.root else {
        return;
    };

    if loaded {
        commands.entity(root).insert(Visibility::Visible);
        commands.entity(player_entity).insert(Visibility::Hidden);
    } else {
        commands.entity(root).insert(Visibility::Hidden);
        return;
    }

    // Use the exact projected ground-contact point already driving the
    // compatibility player sprite. Reading physics X/Z directly here can make
    // the 3D model drift relative to that presentation during update/rebase
    // boundaries. Keep vertical placement tied to authoritative world height.
    let size = sprite.custom_size.unwrap_or(Vec2::new(
        super::PLAYER_SPRITE_WIDTH,
        super::PLAYER_SPRITE_HEIGHT,
    ));
    let projected_ground = Vec2::new(
        player_transform.translation.x - resources.state.connector_presentation_offset.x,
        player_transform.translation.y
            - size.y * 0.5
            - resources.state.connector_presentation_offset.y,
    );
    let diagonal_x = projected_ground.x / 6.0;
    let diagonal_y = -projected_ground.y / 3.0;
    let ground_x = (diagonal_x + diagonal_y) * 0.5;
    let ground_z = (diagonal_y - diagonal_x) * 0.5;
    let elevation = resources
        .state
        .physics_global_position
        .zip(resources.state.presentation_origin)
        .and_then(|(global, origin)| origin.to_local(global))
        .and_then(|position| position.to_world_units_f32())
        .map(|position| position[1] * TERRAIN_HEIGHT_VISUAL_SCALE)
        .unwrap_or(0.0);
    let position = Vec3::new(ground_x, elevation, ground_z);
    commands.entity(root).insert(Transform {
        translation: position,
        rotation: Quat::from_rotation_y(resources.state.player_animation.facing_yaw_radians()),
        scale: Vec3::splat(PLAYER_MODEL_VISUAL_SCALE),
    });

    let mut model_entities = HashSet::from([root]);
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        if let Ok(children) = queries.children.get(parent) {
            for child in children.iter() {
                if model_entities.insert(child) {
                    // RenderLayers is not inherited by GLB scene descendants.
                    // Put every model node on the dedicated 3D world layer.
                    commands.entity(child).insert(RenderLayers::layer(1));
                    pending.push(child);
                }
            }
        }
    }

    let walking = resources.state.player_animation.is_moving()
        && !resources.runtime_state.is_paused()
        && resources.state.route_transit.is_none();
    for (entity, mut player, transitions, binding) in &mut queries.model_animations {
        if !model_entities.contains(&entity) {
            continue;
        }
        if let Some(mut binding) = binding {
            if binding.walking != walking {
                let node = if walking {
                    binding.walk_node
                } else {
                    binding.idle_node
                };
                if let Some(mut transitions) = transitions {
                    transitions
                        .play(&mut player, node, Duration::from_millis(180))
                        .repeat();
                } else {
                    let mut transitions = AnimationTransitions::new();
                    transitions
                        .play(&mut player, node, Duration::from_millis(180))
                        .repeat();
                    commands.entity(entity).insert(transitions);
                }
                binding.walking = walking;
            }
        } else {
            let mut transitions = AnimationTransitions::new();
            transitions
                .play(&mut player, idle_node, Duration::ZERO)
                .repeat();
            commands.entity(entity).insert((
                AnimationGraphHandle(graph.clone()),
                transitions,
                PlayerModelAnimationBinding {
                    idle_node,
                    walk_node,
                    walking: false,
                },
            ));
        }
    }
}
