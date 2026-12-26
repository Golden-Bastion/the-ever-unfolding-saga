//! Production Rapier collision and movement for Irondahl spatial exploration.
//!
//! Physics runs in a bounded local frame. Global signed-millimetre positions remain
//! authoritative; the 2D sprite renderer consumes the resolved gameplay position.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use bevy_rapier3d::control::{
    CharacterAutostep, KinematicCharacterController, KinematicCharacterControllerOutput,
};
use bevy_rapier3d::dynamics::TransformInterpolation;
use bevy_rapier3d::geometry::{CompoundFlags, TriMeshFlags};
pub(super) use bevy_rapier3d::plugin::PhysicsSet;
use bevy_rapier3d::plugin::TimestepMode;
use bevy_rapier3d::prelude::{
    CharacterLength, Collider, NoUserData, RapierPhysicsPlugin, RigidBody,
};

use crate::spatial::{DoorState, GridPosition, Terrain};
use crate::spatial_chunks::{
    GlobalSpatialPosition, LocalSpatialPosition, SpatialOrigin, SPATIAL_CHUNK_EDGE_MM,
};
use crate::spatial_streaming::{SURFACE_CHUNK_INTERVALS, SURFACE_CHUNK_VERTICES_PER_EDGE};

use super::*;

const PHYSICS_WINDOW_RADIUS: i64 = 1;
const PHYSICS_WINDOW_HALF_MM: i64 = SPATIAL_CHUNK_EDGE_MM * 3 / 2;
const PHYSICS_CAPSULE_RADIUS_M: f32 = 0.35;
const PHYSICS_CAPSULE_HALF_SEGMENT_M: f32 = 0.45;
const PHYSICS_CAPSULE_CENTER_MM: i64 = 800;
const PHYSICS_GRAVITY_MPS2: f32 = 18.0;
const PHYSICS_MAX_FRAME_DELTA_SECONDS: f32 = 0.20;
const PHYSICS_MAX_SLOPE_ANGLE: f32 = 35.0_f32.to_radians();
const PHYSICS_MIN_SLIDE_ANGLE: f32 = 30.0_f32.to_radians();
const PHYSICS_GROUND_SNAP_M: f32 = 0.18;
const PHYSICS_SKIN_M: f32 = 0.01;
const PHYSICS_OBSTACLE_HEIGHT_MM: i64 = 2_200;
const PHYSICS_OBSTACLE_HALF_HEIGHT_MM: i64 = PHYSICS_OBSTACLE_HEIGHT_MM / 2;
const PHYSICS_DOOR_THICKNESS_MM: i64 = 120;
const PHYSICS_INDOOR_TILE_MM: i64 = 1_000;

#[derive(Component)]
pub(super) struct SpatialPhysicsCharacter;

#[derive(Component)]
pub(super) struct SpatialPhysicsCollider;

#[derive(Resource, Default)]
pub(super) struct SpatialPhysicsInput {
    pub(super) direction: Vec2,
    pub(super) strength: f32,
}

#[derive(Resource, Default)]
pub(super) struct SpatialPhysicsRuntime {
    player: Option<Entity>,
    colliders: Vec<Entity>,
    origin: Option<SpatialOrigin>,
    space_key: Option<String>,
    outdoor: bool,
    chunk: Option<SurfaceChunkCoordinate>,
    collider_signature: Option<u64>,
    vertical_velocity: f32,
    tile_size_m: f32,
    ready: bool,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<SpatialPhysicsInput>()
        .init_resource::<SpatialPhysicsRuntime>()
        .insert_resource(TimestepMode::Interpolated {
            dt: 1.0 / 60.0,
            time_scale: 1.0,
            substeps: 1,
        })
        .add_plugins(
            RapierPhysicsPlugin::<NoUserData>::default()
                .with_length_unit(1.0)
                .in_schedule(Update),
        );
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn prepare_physics_world(
    mut commands: Commands,
    lifecycle: Res<LifecycleState>,
    navigation: Res<NavigationState>,
    interaction_state: Res<crate::bevy_interactions::BevyInteractionState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    mut state: ResMut<SpatialExplorationState>,
    mut physics: ResMut<SpatialPhysicsRuntime>,
    mut input: ResMut<SpatialPhysicsInput>,
    mut player_transforms: Query<&mut Transform, With<SpatialPhysicsCharacter>>,
    collider_entities: Query<(), With<SpatialPhysicsCollider>>,
) {
    input.direction = Vec2::ZERO;
    input.strength = 0.0;
    if physics
        .player
        .is_some_and(|entity| player_transforms.get_mut(entity).is_err())
    {
        physics.player = None;
    }
    if physics
        .colliders
        .iter()
        .any(|entity| collider_entities.get(*entity).is_err())
    {
        for entity in physics.colliders.drain(..) {
            if collider_entities.get(entity).is_ok() {
                commands.entity(entity).despawn();
            }
        }
        physics.collider_signature = None;
    }

    let scene_active = navigation.current_screen == Some(ScreenId::SpatialExploration)
        && (state.sandbox_mode || lifecycle.phase == LifecyclePhase::Complete)
        && !crate::bevy_interactions::spatial_overlay_open(&interaction_state)
        && !runtime_state.is_paused()
        && state.route_transit.is_none()
        && state.shaft_transit.is_none()
        && state
            .session
            .as_ref()
            .is_some_and(|session| state.maps.contains_key(&session.area_id));
    if !scene_active {
        clear_physics_world(&mut commands, &mut physics);
        return;
    }

    let Some((location_id, area_id)) = state
        .session
        .as_ref()
        .map(|session| (session.location_id.clone(), session.area_id.clone()))
    else {
        clear_physics_world(&mut commands, &mut physics);
        return;
    };
    let connector_traversal = state.connector_traversal.clone();
    let outdoor = state.surface.is_some() && !state.sandbox_mode && connector_traversal.is_none();
    let local_origin = state.local_spatial_origin;
    let tile_size_m = if connector_traversal.is_some() {
        1.0
    } else {
        local_origin
            .map(|origin| origin.tile_size_mm as f32 / 1_000.0)
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or_else(|| physics_tile_size(outdoor))
    };

    let mut global_player = None;
    let mut center_chunk = None;
    let origin = if connector_traversal.is_some() {
        let Some(global) = state.physics_global_position else {
            physics.ready = false;
            warn!("Rapier connector physics is waiting for a calibrated player position");
            return;
        };
        let chunk = SurfaceChunkCoordinate::from_global_position(global);
        let Some(origin) = super::connector_spatial_origin(global) else {
            physics.ready = false;
            return;
        };
        global_player = Some(global);
        center_chunk = Some(chunk);
        origin
    } else if outdoor {
        let global = if let Some(global) = state.physics_global_position {
            Some(global)
        } else {
            let local_position = state.position;
            let global = {
                let SpatialExplorationState {
                    surface,
                    surface_sampler,
                    ..
                } = &mut *state;
                match (surface.as_ref(), surface_sampler.as_mut()) {
                    (Some(surface), Some(sampler)) => {
                        global_surface_position_at_local_position_unbounded(
                            surface,
                            sampler,
                            local_position,
                        )
                    }
                    _ => None,
                }
            };
            global
        };
        let Some(global) = global else {
            physics.ready = false;
            warn!("Rapier outdoor physics is waiting for a calibrated player position");
            return;
        };
        let chunk = SurfaceChunkCoordinate::from_global_position(global);
        let Some((chunk_x_mm, chunk_z_mm)) = chunk.origin_xz_mm() else {
            physics.ready = false;
            return;
        };
        let Some(origin_x_mm) = chunk_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2) else {
            physics.ready = false;
            return;
        };
        let Some(origin_z_mm) = chunk_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM / 2) else {
            physics.ready = false;
            return;
        };
        global_player = Some(global);
        center_chunk = Some(chunk);
        // Sea level is a fixed vertical datum. Following player elevation here
        // would rebase the entire physics world on every uphill/downhill movement.
        SpatialOrigin::new(GlobalSpatialPosition::from_millimetres(
            origin_x_mm,
            0,
            origin_z_mm,
        ))
    } else {
        local_origin
            .map(|origin| SpatialOrigin::new(origin.global_position))
            .unwrap_or_else(|| SpatialOrigin::new(GlobalSpatialPosition::ORIGIN))
    };

    let area_key = area_id.as_str();
    let space_key = if let Some(traversal) = connector_traversal.as_ref() {
        format!(
            "{}:{}:connector:{}:{}",
            location_id, area_key, traversal.connection_id, traversal.reverse
        )
    } else {
        format!(
            "{}:{}:{}:{}",
            location_id,
            area_key,
            if outdoor { "outdoor" } else { "local" },
            if state.sandbox_mode {
                "sandbox"
            } else {
                "campaign"
            }
        )
    };
    let space_changed = physics.space_key.as_deref() != Some(space_key.as_str());
    let origin_changed = physics.origin != Some(origin);
    let chunk_changed = physics.chunk != center_chunk;
    let mut player_position =
        global_player.and_then(|global| local_player_position(origin, global));
    if !outdoor && connector_traversal.is_none() {
        player_position = if let Some(local_origin) = local_origin {
            super::global_position_from_local_area(local_origin, state.position)
                .and_then(|global| local_player_position(origin, global))
        } else {
            Some(Vec3::new(
                (state.position.x + 0.5) * tile_size_m,
                PHYSICS_CAPSULE_CENTER_MM as f32 / 1_000.0,
                (state.position.y + 0.5) * tile_size_m,
            ))
        };
    }

    if !space_changed && origin_changed {
        // Preserve the already-authoritative signed-millimetre position. Never
        // round-trip through the previous frame's f32 Transform when rebasing.
        if let (Some(position), Some(entity)) = (player_position, physics.player) {
            if let Ok(mut transform) = player_transforms.get_mut(entity) {
                transform.translation = position;
            }
        }
    } else if space_changed {
        if let (Some(position), Some(entity)) = (player_position, physics.player) {
            if let Ok(mut transform) = player_transforms.get_mut(entity) {
                transform.translation = position;
            }
        }
        physics.vertical_velocity = 0.0;
    }

    let (modifications, modification_revision) = lifecycle
        .session
        .as_ref()
        .map(|session| {
            (
                session.state.world.surface_vertex_modifications(),
                session.state.world.surface_vertex_modification_revision(),
            )
        })
        .unwrap_or((&[][..], 0));

    let signature = {
        let Some(map) = state.maps.get(&area_id) else {
            physics.ready = false;
            return;
        };
        let mut resident_maps = state
            .maps
            .iter()
            .filter(|(id, _)| *id != &area_id)
            .filter_map(|(id, map)| {
                state
                    .area_surfaces
                    .get(id)
                    .map(|surface| (map.clone(), surface.clone()))
            })
            .collect::<Vec<_>>();
        resident_maps.sort_by(|(left, _), (right, _)| left.location_id.cmp(&right.location_id));
        if let Some(traversal) = connector_traversal.as_ref() {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            traversal.connection_id.hash(&mut hasher);
            traversal.reverse.hash(&mut hasher);
            traversal.path.hash(&mut hasher);
            center_chunk.hash(&mut hasher);
            modification_revision.hash(&mut hasher);
            hasher.finish()
        } else {
            collision_signature(
                map,
                outdoor,
                center_chunk,
                state.surface.as_ref(),
                &resident_maps,
                modification_revision,
            )
        }
    };
    let rebuild_collider = physics.collider_signature != Some(signature)
        || origin_changed
        || space_changed
        || chunk_changed
        || physics.colliders.is_empty();
    if rebuild_collider {
        let Some(map) = state.maps.get(&area_id).cloned() else {
            physics.ready = false;
            return;
        };
        let mut resident_maps = state
            .maps
            .iter()
            .filter(|(id, _)| *id != &area_id)
            .filter_map(|(id, map)| {
                state
                    .area_surfaces
                    .get(id)
                    .map(|surface| (map.clone(), surface.clone()))
            })
            .collect::<Vec<_>>();
        resident_maps.sort_by(|(left, _), (right, _)| left.location_id.cmp(&right.location_id));
        let collider = if let Some(traversal) = connector_traversal.as_ref() {
            global_player
                .and_then(|global| build_connector_collider(&traversal.path, global, origin))
        } else if outdoor {
            match (state.surface.clone(), center_chunk) {
                (Some(surface), Some(chunk)) => build_outdoor_collider(
                    &mut state,
                    &map,
                    &surface,
                    chunk,
                    origin,
                    OutdoorColliderContext {
                        resident_maps: &resident_maps,
                        modifications,
                        fallback_ground_y_mm: global_player
                            .map(|position| position.y_mm)
                            .unwrap_or_default(),
                    },
                ),
                _ => None,
            }
        } else {
            build_indoor_collider(&map, local_origin)
        };
        let Some(colliders) = collider else {
            physics.ready = false;
            warn!("Rapier could not construct collision geometry for the active spatial area");
            return;
        };
        for entity in physics.colliders.drain(..) {
            commands.entity(entity).despawn();
        }
        for (index, collider) in colliders.into_iter().enumerate() {
            let entity = commands
                .spawn((
                    SpatialPhysicsCollider,
                    Name::new(if index == 0 {
                        "Irondahl spatial terrain collider"
                    } else {
                        "Irondahl spatial obstacle compound"
                    }),
                    RigidBody::Fixed,
                    collider,
                    Transform::default(),
                ))
                .id();
            physics.colliders.push(entity);
        }
        physics.collider_signature = Some(signature);
    }

    if physics.player.is_none() {
        let Some(position) = player_position else {
            physics.ready = false;
            return;
        };
        let entity = commands
            .spawn((
                SpatialPhysicsCharacter,
                Name::new("Irondahl spatial character controller"),
                RigidBody::KinematicPositionBased,
                TransformInterpolation::default(),
                Collider::capsule_y(PHYSICS_CAPSULE_HALF_SEGMENT_M, PHYSICS_CAPSULE_RADIUS_M),
                KinematicCharacterController {
                    up: Vec3::Y,
                    offset: CharacterLength::Absolute(PHYSICS_SKIN_M),
                    slide: true,
                    autostep: Some(CharacterAutostep {
                        max_height: CharacterLength::Absolute(0.35),
                        min_width: CharacterLength::Absolute(0.25),
                        include_dynamic_bodies: false,
                    }),
                    max_slope_climb_angle: PHYSICS_MAX_SLOPE_ANGLE,
                    min_slope_slide_angle: PHYSICS_MIN_SLIDE_ANGLE,
                    snap_to_ground: Some(CharacterLength::Absolute(PHYSICS_GROUND_SNAP_M)),
                    apply_impulse_to_dynamic_bodies: false,
                    ..default()
                },
                Transform::from_translation(position),
            ))
            .id();
        physics.player = Some(entity);
    } else if space_changed {
        if let (Some(position), Some(entity)) = (player_position, physics.player) {
            if let Ok(mut transform) = player_transforms.get_mut(entity) {
                transform.translation = position;
            }
        }
    }

    physics.origin = Some(origin);
    physics.space_key = Some(space_key);
    physics.outdoor = outdoor;
    physics.tile_size_m = tile_size_m;
    physics.chunk = center_chunk;
    physics.ready = physics.player.is_some() && !physics.colliders.is_empty();
}

pub(super) fn apply_character_input(
    time: Res<Time>,
    input: Res<SpatialPhysicsInput>,
    state: Res<SpatialExplorationState>,
    mut physics: ResMut<SpatialPhysicsRuntime>,
    mut characters: Query<
        (
            &mut KinematicCharacterController,
            Option<&KinematicCharacterControllerOutput>,
        ),
        With<SpatialPhysicsCharacter>,
    >,
) {
    if !physics.ready {
        if let Ok((mut controller, _)) = characters.single_mut() {
            controller.translation = Some(Vec3::ZERO);
        }
        return;
    }
    let Ok((mut controller, output)) = characters.single_mut() else {
        physics.ready = false;
        return;
    };
    let frame_delta = time.delta_secs();
    let delta = if frame_delta.is_finite() {
        frame_delta.clamp(0.0, PHYSICS_MAX_FRAME_DELTA_SECONDS)
    } else {
        0.0
    };
    let grounded = output.is_some_and(|output| output.grounded);
    if grounded && physics.vertical_velocity < 0.0 {
        physics.vertical_velocity = 0.0;
    } else {
        physics.vertical_velocity -= PHYSICS_GRAVITY_MPS2 * delta;
    }

    let mut world_direction = screen_direction_to_world(input.direction);
    if let Some(traversal) = state.connector_traversal.as_ref() {
        world_direction = state
            .physics_global_position
            .and_then(|global| {
                crate::spatial_connectors::project_onto_path(global, &traversal.path)
            })
            .map(|projection| {
                let tangent = Vec2::new(projection.tangent_x as f32, projection.tangent_z as f32);
                tangent * world_direction.dot(tangent)
            })
            .unwrap_or(Vec2::ZERO);
    }
    let tile_size = physics.tile_size_m;
    let horizontal = world_direction * PLAYER_SPEED * input.strength * delta * tile_size;
    controller.translation = Some(Vec3::new(
        horizontal.x,
        physics.vertical_velocity * delta,
        horizontal.y,
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn commit_character_position(
    mut state: ResMut<SpatialExplorationState>,
    mut lifecycle: ResMut<LifecycleState>,
    physics: Res<SpatialPhysicsRuntime>,
    input: Res<SpatialPhysicsInput>,
    character: Query<&Transform, With<SpatialPhysicsCharacter>>,
    mut audio_events: ResMut<crate::bevy_audio_events::AudioEventQueue>,
    mut navigation: ResMut<NavigationState>,
    runtime_state: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    interaction_state: Res<crate::bevy_interactions::BevyInteractionState>,
) {
    if navigation.current_screen != Some(ScreenId::SpatialExploration)
        || runtime_state.is_paused()
        || state.route_transit.is_some()
        || state.shaft_transit.is_some()
        || crate::bevy_interactions::spatial_overlay_open(&interaction_state)
        || !physics.ready
    {
        return;
    }
    let Ok(transform) = character.single() else {
        return;
    };
    let Some(origin) = physics.origin else {
        return;
    };
    if state.connector_traversal.is_some() {
        let Some(global) = global_position_from_transform(origin, transform.translation) else {
            return;
        };
        super::commit_spatial_connector_position(
            &mut state,
            &mut lifecycle,
            global,
            input.direction,
            input.strength,
        );
        return;
    }

    let previous = state.position;
    let previous_global = state.physics_global_position;
    let previous_area_id = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone());
    let mut next = if physics.outdoor {
        let Some(global) = global_position_from_transform(origin, transform.translation) else {
            return;
        };
        let Some(surface) = state.surface.as_ref() else {
            return;
        };
        let Some((map_x_mm, map_z_mm)) = surface.unbounded_map_offset_mm_at_global_position(global)
        else {
            return;
        };
        state.physics_global_position = Some(global);
        Vec2::new(
            map_x_mm as f32 / LOCAL_SURFACE_TILE_SIZE_MM as f32,
            map_z_mm as f32 / LOCAL_SURFACE_TILE_SIZE_MM as f32,
        )
    } else if let Some(local_origin) = state.local_spatial_origin {
        let Some(mut global) = global_position_from_transform(origin, transform.translation) else {
            return;
        };
        // Interior and cave movement is constrained to the authored floor plane.
        // Preserve its exact global datum instead of persisting contact-skin drift.
        global.y_mm = local_origin.global_position.y_mm;
        let tile_size_m = local_origin.tile_size_mm as f32 / 1_000.0;
        if !tile_size_m.is_finite() || tile_size_m <= 0.0 {
            return;
        }
        state.physics_global_position = Some(global);
        Vec2::new(
            local_origin.local_position.x + transform.translation.x / tile_size_m,
            local_origin.local_position.y + transform.translation.z / tile_size_m,
        )
    } else {
        state.physics_global_position = None;
        Vec2::new(
            transform.translation.x / physics.tile_size_m - 0.5,
            transform.translation.z / physics.tile_size_m - 0.5,
        )
    };
    if !next.is_finite() {
        return;
    }
    if physics.outdoor {
        if let (Some(global), Some(game)) = (
            state.physics_global_position,
            lifecycle.session.as_ref().map(|session| &session.state),
        ) {
            if super::transition_to_resident_area(&mut state, game, global) {
                next = state.position;
            } else if let Some(area_id) = state
                .session
                .as_ref()
                .map(|session| session.area_id.clone())
            {
                state.position_valid_for_area = state
                    .maps
                    .get(&area_id)
                    .is_some_and(|map| super::local_position_is_inside_map(next, map));
            }
        }
    }
    let Some(area_id) = state
        .session
        .as_ref()
        .map(|session| session.area_id.clone())
    else {
        return;
    };

    let global_player_position = state.physics_global_position;
    let (footstep_surface, map_width, map_height) = {
        let SpatialExplorationState {
            maps,
            surface,
            surface_sampler,
            biome,
            geology,
            ..
        } = &mut *state;
        let Some(map) = maps.get(&area_id) else {
            return;
        };
        let footstep_surface = if let (Some(surface), Some(sampler)) =
            (surface.as_ref(), surface_sampler.as_mut())
        {
            footstep_surface_for_outdoor_position(
                map,
                surface,
                sampler,
                *biome,
                geology.is_some(),
                next,
                global_player_position,
            )
        } else {
            footstep_surface_for_position(map, surface.as_ref(), *biome, geology.is_some(), next)
        };
        (footstep_surface, map.width, map.height)
    };

    let travelled = if physics.outdoor {
        previous_global
            .zip(state.physics_global_position)
            .map(|(before, after)| {
                let delta = Vec2::new(
                    ((i128::from(after.x_mm) - i128::from(before.x_mm)) as f64
                        / LOCAL_SURFACE_TILE_SIZE_MM as f64) as f32,
                    ((i128::from(after.z_mm) - i128::from(before.z_mm)) as f64
                        / LOCAL_SURFACE_TILE_SIZE_MM as f64) as f32,
                );
                projected_screen_delta(delta).length()
            })
            .unwrap_or_else(|| projected_screen_delta(next - previous).length())
    } else {
        projected_screen_delta(next - previous).length()
    };
    let moving = if physics.outdoor {
        previous_global
            .zip(state.physics_global_position)
            .is_some_and(|(before, after)| before.x_mm != after.x_mm || before.z_mm != after.z_mm)
    } else {
        next.distance_squared(previous) > 0.000_001
    };
    state
        .player_animation
        .set_motion(input.direction.x, input.direction.y, moving, input.strength);
    if travelled.is_finite() && travelled > 0.000_001 {
        state.footstep_distance_remainder += travelled;
        let seed_base = lifecycle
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
        let mut emitted = 0;
        while state.footstep_distance_remainder >= FOOTSTEP_STRIDE_DISTANCE_PX && emitted < 3 {
            state.footstep_distance_remainder -= FOOTSTEP_STRIDE_DISTANCE_PX;
            state.footstep_sequence = state.footstep_sequence.wrapping_add(1);
            let seed = seed_base ^ state.footstep_sequence.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            audio_events.footstep(footstep_surface, seed);
            emitted += 1;
        }
    }

    state.position = next;
    if let Some(session) = state.session.as_mut() {
        session.position = GridPosition {
            x: next
                .x
                .floor()
                .clamp(0.0, f32::from(map_width.saturating_sub(1))) as u16,
            y: next
                .y
                .floor()
                .clamp(0.0, f32::from(map_height.saturating_sub(1))) as u16,
        };
    }
    let revealed = map_mark_discovered(&mut state, next);
    if !revealed.is_empty() {
        state.message = Some(format!(
            "You notice something nearby: {}.",
            revealed.join(", ")
        ));
        state.dirty = true;
    }
    if !state.sandbox_mode {
        sync_spatial_to_game(&mut state, &mut lifecycle);

        // Local area connections and cave thresholds are physical crossings,
        // unlike world-route exits, which remain deliberate travel choices.
        let current_area_id = state
            .session
            .as_ref()
            .map(|session| session.area_id.clone());
        if previous_area_id == current_area_id {
            let previous_tile = crate::spatial::GridPosition {
                x: previous.x.floor().max(0.0) as u16,
                y: previous.y.floor().max(0.0) as u16,
            };
            let current_tile = crate::spatial::GridPosition {
                x: state.position.x.floor().max(0.0) as u16,
                y: state.position.y.floor().max(0.0) as u16,
            };
            let automatic_exit = if previous_tile != current_tile {
                current_area_id.as_deref().and_then(|area_id| {
                    let map = state.maps.get(area_id)?;
                    if !super::local_position_is_inside_map(state.position, map) {
                        return None;
                    }
                    map.exits
                        .iter()
                        .find(|exit| {
                            let spatial_area_connection =
                                exit.id.starts_with("spatial-area-connection.");
                            let cave_threshold = exit.cave_target.as_ref().is_some_and(|target| {
                                matches!(
                                    target.kind,
                                    crate::geography::caves::CaveConnectionKind::SurfaceEntrance
                                        | crate::geography::caves::CaveConnectionKind::HorizontalPassage
                                )
                            });
                            let pending_frontier =
                                exit.frontier.is_some() && exit.target_location_id == 0;
                            exit.position == current_tile
                                && (spatial_area_connection || cave_threshold || pending_frontier)
                        })
                        .map(|exit| (exit.id.clone(), exit.target_location_id))
                })
            } else {
                None
            };
            if let Some((exit_id, target_location_id)) = automatic_exit {
                super::use_map_exit(
                    &mut state,
                    &mut lifecycle,
                    &mut navigation,
                    &exit_id,
                    target_location_id,
                );
            }
        }
    }
}

fn clear_physics_world(commands: &mut Commands, physics: &mut SpatialPhysicsRuntime) {
    if let Some(entity) = physics.player.take() {
        commands.entity(entity).despawn();
    }
    for entity in physics.colliders.drain(..) {
        commands.entity(entity).despawn();
    }
    *physics = SpatialPhysicsRuntime::default();
}

fn local_player_position(origin: SpatialOrigin, global: GlobalSpatialPosition) -> Option<Vec3> {
    let local = origin.to_local(global)?;
    let [x, y, z] = local.to_world_units_f32()?;
    Some(Vec3::new(
        x,
        y + PHYSICS_CAPSULE_CENTER_MM as f32 / 1_000.0,
        z,
    ))
}

fn global_position_from_transform(
    origin: SpatialOrigin,
    translation: Vec3,
) -> Option<GlobalSpatialPosition> {
    let local = LocalSpatialPosition::from_millimetres(
        world_units_to_mm(translation.x)?,
        world_units_to_mm(translation.y)?.checked_sub(PHYSICS_CAPSULE_CENTER_MM)?,
        world_units_to_mm(translation.z)?,
    );
    origin.to_global(local)
}

fn world_units_to_mm(value: f32) -> Option<i64> {
    if !value.is_finite() {
        return None;
    }
    let millimetres = (f64::from(value) * 1_000.0).round();
    if millimetres < i64::MIN as f64 || millimetres > i64::MAX as f64 {
        return None;
    }
    Some(millimetres as i64)
}

fn physics_tile_size(outdoor: bool) -> f32 {
    if outdoor {
        LOCAL_SURFACE_TILE_SIZE_MM as f32 / 1_000.0
    } else {
        PHYSICS_INDOOR_TILE_MM as f32 / 1_000.0
    }
}

fn collision_signature(
    map: &LocalMap,
    outdoor: bool,
    chunk: Option<SurfaceChunkCoordinate>,
    surface: Option<&LocalSurfaceMap>,
    resident_maps: &[(LocalMap, LocalSurfaceMap)],
    modification_revision: u64,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    map.location_id.hash(&mut hasher);
    map.width.hash(&mut hasher);
    map.height.hash(&mut hasher);
    for terrain in &map.terrain {
        std::mem::discriminant(terrain).hash(&mut hasher);
    }
    for prop in &map.props {
        prop.id.hash(&mut hasher);
        std::mem::discriminant(&prop.kind).hash(&mut hasher);
        prop.position.hash(&mut hasher);
    }
    for door in &map.doors {
        door.id.hash(&mut hasher);
        door.edge.hash(&mut hasher);
        std::mem::discriminant(&door.state).hash(&mut hasher);
    }
    for encounter in &map.encounters {
        if encounter.status == SpatialEncounterStatus::Active {
            encounter.id.hash(&mut hasher);
            encounter.position.hash(&mut hasher);
        }
    }
    for (resident_map, resident_surface) in resident_maps {
        resident_map.location_id.hash(&mut hasher);
        resident_map.width.hash(&mut hasher);
        resident_map.height.hash(&mut hasher);
        for terrain in &resident_map.terrain {
            std::mem::discriminant(terrain).hash(&mut hasher);
        }
        for prop in &resident_map.props {
            prop.id.hash(&mut hasher);
            std::mem::discriminant(&prop.kind).hash(&mut hasher);
            prop.position.hash(&mut hasher);
        }
        for door in &resident_map.doors {
            door.id.hash(&mut hasher);
            door.edge.hash(&mut hasher);
            std::mem::discriminant(&door.state).hash(&mut hasher);
        }
        for encounter in &resident_map.encounters {
            if encounter.status == SpatialEncounterStatus::Active {
                encounter.id.hash(&mut hasher);
                encounter.position.hash(&mut hasher);
            }
        }
        resident_surface.anchor().hash(&mut hasher);
    }
    outdoor.hash(&mut hasher);
    chunk.hash(&mut hasher);
    modification_revision.hash(&mut hasher);
    if let Some(surface) = surface {
        surface.world_seed().hash(&mut hasher);
        surface.ruleset_version().hash(&mut hasher);
        surface.anchor().hash(&mut hasher);
    }
    hasher.finish()
}

fn build_connector_collider(
    path: &[GlobalSpatialPosition],
    center: GlobalSpatialPosition,
    origin: SpatialOrigin,
) -> Option<Vec<Collider>> {
    let segments = crate::spatial_connectors::nearby_path_segments(
        path,
        center,
        crate::spatial_connectors::DEFAULT_CONNECTOR_RESIDENCY_RADIUS_MM,
        2_000,
    );
    if segments.is_empty() {
        return None;
    }
    let mut builder = PhysicsMeshBuilder::default();
    for (start, end) in segments {
        let dx = (i128::from(end.x_mm) - i128::from(start.x_mm)) as f64;
        let dz = (i128::from(end.z_mm) - i128::from(start.z_mm)) as f64;
        let horizontal = dx.hypot(dz);
        if !horizontal.is_finite() || horizontal < 1.0 {
            continue;
        }
        let normal_x = (-dz / horizontal
            * crate::spatial_connectors::DEFAULT_CORRIDOR_HALF_WIDTH_MM as f64)
            .round() as i64;
        let normal_z = (dx / horizontal
            * crate::spatial_connectors::DEFAULT_CORRIDOR_HALF_WIDTH_MM as f64)
            .round() as i64;
        let local_start = origin.to_local(start)?;
        let local_end = origin.to_local(end)?;
        let left_start = [
            local_start.x_mm.checked_add(normal_x)?,
            local_start.y_mm.checked_sub(20)?,
            local_start.z_mm.checked_add(normal_z)?,
        ];
        let right_start = [
            local_start.x_mm.checked_sub(normal_x)?,
            local_start.y_mm.checked_sub(20)?,
            local_start.z_mm.checked_sub(normal_z)?,
        ];
        let left_end = [
            local_end.x_mm.checked_add(normal_x)?,
            local_end.y_mm.checked_sub(20)?,
            local_end.z_mm.checked_add(normal_z)?,
        ];
        let right_end = [
            local_end.x_mm.checked_sub(normal_x)?,
            local_end.y_mm.checked_sub(20)?,
            local_end.z_mm.checked_sub(normal_z)?,
        ];
        builder.quad(left_start, left_end, right_end, right_start)?;
        let wall_height = crate::spatial_connectors::CORRIDOR_WALL_HEIGHT_MM;
        let left_start_top = [
            left_start[0],
            left_start[1].checked_add(wall_height)?,
            left_start[2],
        ];
        let left_end_top = [
            left_end[0],
            left_end[1].checked_add(wall_height)?,
            left_end[2],
        ];
        let right_start_top = [
            right_start[0],
            right_start[1].checked_add(wall_height)?,
            right_start[2],
        ];
        let right_end_top = [
            right_end[0],
            right_end[1].checked_add(wall_height)?,
            right_end[2],
        ];
        builder.quad(left_start, left_start_top, left_end_top, left_end)?;
        builder.quad(right_start, right_end, right_end_top, right_start_top)?;
    }
    builder.finish()
}

#[derive(Default)]
struct PhysicsMeshBuilder {
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    indices: BTreeMap<(i64, i64, i64), u32>,
    obstacles: Vec<([i64; 3], [i64; 3])>,
}

impl PhysicsMeshBuilder {
    fn vertex(&mut self, point_mm: [i64; 3]) -> Option<u32> {
        if let Some(index) = self.indices.get(&(point_mm[0], point_mm[1], point_mm[2])) {
            return Some(*index);
        }
        let local = LocalSpatialPosition::from_millimetres(point_mm[0], point_mm[1], point_mm[2]);
        let [x, y, z] = local.to_world_units_f32()?;
        let index = u32::try_from(self.vertices.len()).ok()?;
        self.vertices.push(Vec3::new(x, y, z));
        self.indices
            .insert((point_mm[0], point_mm[1], point_mm[2]), index);
        Some(index)
    }

    fn triangle(&mut self, a: [i64; 3], b: [i64; 3], c: [i64; 3]) -> Option<()> {
        let a = self.vertex(a)?;
        let b = self.vertex(b)?;
        let c = self.vertex(c)?;
        if a != b && b != c && c != a {
            self.triangles.push([a, b, c]);
        }
        Some(())
    }

    fn quad(&mut self, a: [i64; 3], b: [i64; 3], c: [i64; 3], d: [i64; 3]) -> Option<()> {
        self.triangle(a, b, c)?;
        self.triangle(a, c, d)
    }

    fn box_centered(&mut self, center: [i64; 3], half: [i64; 3]) -> Option<()> {
        center[0].checked_sub(half[0])?;
        center[0].checked_add(half[0])?;
        center[1].checked_sub(half[1])?.checked_sub(20)?;
        center[1].checked_add(half[1])?;
        center[2].checked_sub(half[2])?;
        center[2].checked_add(half[2])?;

        // Embed the lower face into the terrain slightly to prevent a numerical
        // gap while keeping this obstacle as a primitive, not mesh triangles.
        let mut collider_center = center;
        collider_center[1] = collider_center[1].checked_sub(10)?;
        let mut collider_half = half;
        collider_half[1] = collider_half[1].checked_add(10)?;
        self.obstacles.push((collider_center, collider_half));
        Some(())
    }

    fn finish(self) -> Option<Vec<Collider>> {
        let mut colliders = Vec::with_capacity(2);
        if !self.triangles.is_empty() {
            colliders.push(
                Collider::trimesh_with_flags(
                    self.vertices,
                    self.triangles,
                    TriMeshFlags::FIX_INTERNAL_EDGES,
                )
                .ok()?,
            );
        }

        if !self.obstacles.is_empty() {
            let mut parts = Vec::with_capacity(self.obstacles.len());
            for (center_mm, half_mm) in self.obstacles {
                let center = LocalSpatialPosition::from_millimetres(
                    center_mm[0],
                    center_mm[1],
                    center_mm[2],
                )
                .to_world_units_f32()?;
                let half =
                    LocalSpatialPosition::from_millimetres(half_mm[0], half_mm[1], half_mm[2])
                        .to_world_units_f32()?;
                parts.push((
                    Vec3::from_array(center),
                    Quat::IDENTITY,
                    Collider::cuboid(half[0], half[1], half[2]),
                ));
            }
            colliders.push(Collider::compound_with_flags(
                parts,
                CompoundFlags::FIX_INTERNAL_EDGES,
                None,
            ));
        }

        (!colliders.is_empty()).then_some(colliders)
    }
}

struct OutdoorColliderContext<'a> {
    resident_maps: &'a [(LocalMap, LocalSurfaceMap)],
    modifications: &'a [SurfaceVertexModification],
    fallback_ground_y_mm: i64,
}

fn build_outdoor_collider(
    state: &mut SpatialExplorationState,
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    center: SurfaceChunkCoordinate,
    origin: SpatialOrigin,
    context: OutdoorColliderContext<'_>,
) -> Option<Vec<Collider>> {
    let OutdoorColliderContext {
        resident_maps,
        modifications,
        fallback_ground_y_mm,
    } = context;
    let (center_x, center_z) = center.origin_xz_mm()?;
    let start_x = center_x.checked_sub(SPATIAL_CHUNK_EDGE_MM)?;
    let start_z = center_z.checked_sub(SPATIAL_CHUNK_EDGE_MM)?;
    let grid_vertices = usize::from(SURFACE_CHUNK_INTERVALS) * 3 + 1;
    let mut samples = vec![None; grid_vertices * grid_vertices];

    for dz in -PHYSICS_WINDOW_RADIUS..=PHYSICS_WINDOW_RADIUS {
        for dx in -PHYSICS_WINDOW_RADIUS..=PHYSICS_WINDOW_RADIUS {
            let coordinate = SurfaceChunkCoordinate {
                x: center.x.checked_add(dx)?,
                z: center.z.checked_add(dz)?,
            };
            let geometry = state.surface_sampler.as_mut().and_then(|sampler| {
                SurfaceHeightfieldChunk::from_global_surface_sampler_with_modifications(
                    sampler,
                    coordinate,
                    modifications,
                )
            })?;
            let offset_x = usize::try_from(dx + PHYSICS_WINDOW_RADIUS).ok()?
                * usize::from(SURFACE_CHUNK_INTERVALS);
            let offset_z = usize::try_from(dz + PHYSICS_WINDOW_RADIUS).ok()?
                * usize::from(SURFACE_CHUNK_INTERVALS);
            for row in 0..=usize::from(SURFACE_CHUNK_INTERVALS) {
                for column in 0..=usize::from(SURFACE_CHUNK_INTERVALS) {
                    let source = row * usize::from(SURFACE_CHUNK_VERTICES_PER_EDGE) + column;
                    let target = (offset_z + row) * grid_vertices + offset_x + column;
                    samples[target] = geometry.vertices.get(source).copied();
                }
            }
        }
    }

    let mut builder = PhysicsMeshBuilder::default();
    let mut land_cells = vec![false; (grid_vertices - 1) * (grid_vertices - 1)];
    let cell_index = |x: usize, z: usize| z * (grid_vertices - 1) + x;

    for z in 0..grid_vertices - 1 {
        for x in 0..grid_vertices - 1 {
            let indices = [
                z * grid_vertices + x,
                (z + 1) * grid_vertices + x,
                (z + 1) * grid_vertices + x + 1,
                z * grid_vertices + x + 1,
            ];
            let vertices = indices.map(|index| samples[index]);
            let [Some(v00), Some(v01), Some(v11), Some(v10)] = vertices else {
                continue;
            };
            let Some(y00) = v00.elevation_mm else {
                continue;
            };
            let Some(y01) = v01.elevation_mm else {
                continue;
            };
            let Some(y11) = v11.elevation_mm else {
                continue;
            };
            let Some(y10) = v10.elevation_mm else {
                continue;
            };
            if [v00, v01, v11, v10]
                .iter()
                .any(|vertex| vertex.water != SurfaceWaterFeature::Land)
            {
                continue;
            }
            land_cells[cell_index(x, z)] = true;
            let x0 = start_x.checked_add(x as i64 * 1_000)?;
            let x1 = x0.checked_add(1_000)?;
            let z0 = start_z.checked_add(z as i64 * 1_000)?;
            let z1 = z0.checked_add(1_000)?;
            let local = |x: i64, y: i64, z: i64| -> Option<[i64; 3]> {
                let offset = origin.to_local(GlobalSpatialPosition::from_millimetres(x, y, z))?;
                Some([offset.x_mm, offset.y_mm, offset.z_mm])
            };
            // Counter-clockwise winding when viewed from above.
            builder.quad(
                local(x0, y00, z0)?,
                local(x0, y01, z1)?,
                local(x1, y11, z1)?,
                local(x1, y10, z0)?,
            )?;
        }
    }

    // Land edges adjacent to water/unknown samples receive low-profile vertical
    // barriers. The streaming-window boundary stays open for seamless rolling.
    for z in 0..grid_vertices - 1 {
        for x in 0..grid_vertices - 1 {
            if !land_cells[cell_index(x, z)] {
                continue;
            }
            let Some(v00) = samples[z * grid_vertices + x] else {
                continue;
            };
            let Some(v10) = samples[z * grid_vertices + x + 1] else {
                continue;
            };
            let Some(v01) = samples[(z + 1) * grid_vertices + x] else {
                continue;
            };
            let Some(v11) = samples[(z + 1) * grid_vertices + x + 1] else {
                continue;
            };
            let x0 = start_x + x as i64 * 1_000;
            let x1 = x0 + 1_000;
            let z0 = start_z + z as i64 * 1_000;
            let z1 = z0 + 1_000;
            let boundaries = [
                (
                    x > 0 && !land_cells[cell_index(x - 1, z)],
                    x0,
                    z0 + 500,
                    true,
                    v00.elevation_mm,
                    v01.elevation_mm,
                ),
                (
                    x + 1 < grid_vertices - 1 && !land_cells[cell_index(x + 1, z)],
                    x1,
                    z0 + 500,
                    true,
                    v10.elevation_mm,
                    v11.elevation_mm,
                ),
                (
                    z > 0 && !land_cells[cell_index(x, z - 1)],
                    x0 + 500,
                    z0,
                    false,
                    v00.elevation_mm,
                    v10.elevation_mm,
                ),
                (
                    z + 1 < grid_vertices - 1 && !land_cells[cell_index(x, z + 1)],
                    x0 + 500,
                    z1,
                    false,
                    v01.elevation_mm,
                    v11.elevation_mm,
                ),
            ];
            for (blocked, global_x, global_z, vertical_x, first_y, second_y) in boundaries {
                let authored_crossing = authored_water_crossing(surface, map, global_x, global_z)
                    || resident_maps
                        .iter()
                        .any(|(resident_map, resident_surface)| {
                            authored_water_crossing(
                                resident_surface,
                                resident_map,
                                global_x,
                                global_z,
                            )
                        });
                if !blocked || authored_crossing {
                    continue;
                }
                let Some(ground_y) = first_y.zip(second_y).map(|(a, b)| (a + b) / 2) else {
                    continue;
                };
                let global = GlobalSpatialPosition::from_millimetres(
                    global_x,
                    ground_y + PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                    global_z,
                );
                let Some(local) = origin.to_local(global) else {
                    continue;
                };
                let half = if vertical_x {
                    [60, PHYSICS_OBSTACLE_HALF_HEIGHT_MM, 500]
                } else {
                    [500, PHYSICS_OBSTACLE_HALF_HEIGHT_MM, 60]
                };
                let _ = builder.box_centered([local.x_mm, local.y_mm, local.z_mm], half);
            }
        }
    }

    add_outdoor_map_obstacles(
        &mut builder,
        map,
        surface,
        state,
        origin,
        fallback_ground_y_mm,
    );
    for (resident_map, resident_surface) in resident_maps {
        add_outdoor_map_obstacles(
            &mut builder,
            resident_map,
            resident_surface,
            state,
            origin,
            fallback_ground_y_mm,
        );
    }
    builder.finish()
}

fn authored_water_crossing(
    surface: &LocalSurfaceMap,
    map: &LocalMap,
    global_x_mm: i64,
    global_z_mm: i64,
) -> bool {
    let Some((map_x_mm, map_z_mm)) = surface.unbounded_map_offset_mm_at_global_position(
        GlobalSpatialPosition::from_millimetres(global_x_mm, 0, global_z_mm),
    ) else {
        return false;
    };
    if map_x_mm < 0 || map_z_mm < 0 {
        return false;
    }
    let Some(x) = u16::try_from(map_x_mm.div_euclid(LOCAL_SURFACE_TILE_SIZE_MM)).ok() else {
        return false;
    };
    let Some(y) = u16::try_from(map_z_mm.div_euclid(LOCAL_SURFACE_TILE_SIZE_MM)).ok() else {
        return false;
    };
    matches!(
        map.terrain_at(GridPosition { x, y }),
        Some(Terrain::Ford | Terrain::Bridge)
    )
}

fn add_outdoor_map_obstacles(
    builder: &mut PhysicsMeshBuilder,
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    state: &mut SpatialExplorationState,
    origin: SpatialOrigin,
    fallback_ground_y_mm: i64,
) {
    for y in 0..map.height {
        for x in 0..map.width {
            let position = GridPosition { x, y };
            if matches!(
                map.terrain_at(position),
                Some(Terrain::Wall | Terrain::Water)
            ) {
                add_outdoor_tile_box(
                    builder,
                    surface,
                    state,
                    origin,
                    position,
                    [2_000, 2_000],
                    fallback_ground_y_mm,
                );
            }
        }
    }
    for prop in &map.props {
        add_outdoor_prop_box(
            builder,
            surface,
            state,
            origin,
            prop.position,
            i64::from(prop.kind.footprint_width()),
            fallback_ground_y_mm,
        );
    }
    for encounter in &map.encounters {
        if encounter.status == SpatialEncounterStatus::Active {
            add_outdoor_tile_box(
                builder,
                surface,
                state,
                origin,
                encounter.position,
                [2_000, 2_000],
                fallback_ground_y_mm,
            );
        }
    }
    for door in &map.doors {
        if door.state == DoorState::Open {
            continue;
        }
        let Some(a) = outdoor_tile_center(surface, door.edge.a) else {
            continue;
        };
        let Some(b) = outdoor_tile_center(surface, door.edge.b) else {
            continue;
        };
        let global_x = (a.0 + b.0) / 2;
        let global_z = (a.1 + b.1) / 2;
        if !within_physics_window(origin, global_x, global_z) {
            continue;
        }
        let ground =
            sample_ground_height(state, global_x, global_z).unwrap_or(fallback_ground_y_mm);
        let Some(local) = origin.to_local(GlobalSpatialPosition::from_millimetres(
            global_x,
            ground + PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
            global_z,
        )) else {
            continue;
        };
        let half = if door.edge.a.x != door.edge.b.x {
            [
                PHYSICS_DOOR_THICKNESS_MM / 2,
                PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                2_000,
            ]
        } else {
            [
                2_000,
                PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                PHYSICS_DOOR_THICKNESS_MM / 2,
            ]
        };
        let _ = builder.box_centered([local.x_mm, local.y_mm, local.z_mm], half);
    }
    add_outdoor_crossing_platforms(builder, map, surface, state, origin, fallback_ground_y_mm);
}

fn add_outdoor_crossing_platforms(
    builder: &mut PhysicsMeshBuilder,
    map: &LocalMap,
    surface: &LocalSurfaceMap,
    state: &mut SpatialExplorationState,
    origin: SpatialOrigin,
    fallback_ground_y_mm: i64,
) {
    let tile_size = LOCAL_SURFACE_TILE_SIZE_MM;
    for y in 0..map.height {
        for x in 0..map.width {
            let tile = GridPosition { x, y };
            if !matches!(map.terrain_at(tile), Some(Terrain::Ford | Terrain::Bridge)) {
                continue;
            }
            let x0 = i64::from(x) * tile_size;
            let z0 = i64::from(y) * tile_size;
            let offsets = [
                (x0, z0),
                (x0, z0 + tile_size),
                (x0 + tile_size, z0 + tile_size),
                (x0 + tile_size, z0),
            ];
            let mut corners = Vec::with_capacity(4);
            for (offset_x, offset_z) in offsets {
                let Some((global_x, global_z)) = surface
                    .unbounded_global_horizontal_position_at_map_offset_mm(offset_x, offset_z)
                else {
                    corners.clear();
                    break;
                };
                if !within_physics_window(origin, global_x, global_z) {
                    corners.clear();
                    break;
                }
                let elevation = state
                    .surface_sampler
                    .as_mut()
                    .and_then(|sampler| sampler.sample_at_global_position(global_x, global_z))
                    .and_then(|sample| sample.height_above_sea_level_mm())
                    .unwrap_or(fallback_ground_y_mm);
                let Some(local) = origin.to_local(GlobalSpatialPosition::from_millimetres(
                    global_x, elevation, global_z,
                )) else {
                    corners.clear();
                    break;
                };
                corners.push([local.x_mm, local.y_mm, local.z_mm]);
            }
            if corners.len() == 4 {
                let _ = builder.quad(corners[0], corners[1], corners[2], corners[3]);
            }
        }
    }
}

fn add_outdoor_tile_box(
    builder: &mut PhysicsMeshBuilder,
    surface: &LocalSurfaceMap,
    state: &mut SpatialExplorationState,
    origin: SpatialOrigin,
    tile: GridPosition,
    half_extents_xz_mm: [i64; 2],
    fallback_ground_y_mm: i64,
) {
    let Some((global_x, global_z)) = outdoor_tile_center(surface, tile) else {
        return;
    };
    if !within_physics_window(origin, global_x, global_z) {
        return;
    }
    let ground = sample_ground_height(state, global_x, global_z).unwrap_or(fallback_ground_y_mm);
    let Some(local) = origin.to_local(GlobalSpatialPosition::from_millimetres(
        global_x,
        ground + PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
        global_z,
    )) else {
        return;
    };
    let _ = builder.box_centered(
        [local.x_mm, local.y_mm, local.z_mm],
        [
            half_extents_xz_mm[0],
            PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
            half_extents_xz_mm[1],
        ],
    );
}

fn add_outdoor_prop_box(
    builder: &mut PhysicsMeshBuilder,
    surface: &LocalSurfaceMap,
    state: &mut SpatialExplorationState,
    origin: SpatialOrigin,
    tile: GridPosition,
    width_tiles: i64,
    fallback_ground_y_mm: i64,
) {
    let Some((anchor_x, anchor_z)) = outdoor_tile_center(surface, tile) else {
        return;
    };
    let global_x = anchor_x + (width_tiles - 1) * LOCAL_SURFACE_TILE_SIZE_MM / 2;
    let global_z = anchor_z;
    if !within_physics_window(origin, global_x, global_z) {
        return;
    }
    let ground = sample_ground_height(state, global_x, global_z).unwrap_or(fallback_ground_y_mm);
    let Some(local) = origin.to_local(GlobalSpatialPosition::from_millimetres(
        global_x,
        ground + PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
        global_z,
    )) else {
        return;
    };
    let _ = builder.box_centered(
        [local.x_mm, local.y_mm, local.z_mm],
        [
            width_tiles * LOCAL_SURFACE_TILE_SIZE_MM / 2,
            PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
            LOCAL_SURFACE_TILE_SIZE_MM / 2,
        ],
    );
}

fn outdoor_tile_center(surface: &LocalSurfaceMap, tile: GridPosition) -> Option<(i64, i64)> {
    let offset_x = i64::from(tile.x)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
        .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
    let offset_z = i64::from(tile.y)
        .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
        .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
    surface.unbounded_global_horizontal_position_at_map_offset_mm(offset_x, offset_z)
}

fn sample_ground_height(
    state: &mut SpatialExplorationState,
    global_x_mm: i64,
    global_z_mm: i64,
) -> Option<i64> {
    state
        .surface_sampler
        .as_mut()?
        .sample_at_global_position(global_x_mm, global_z_mm)?
        .height_above_sea_level_mm()
}

fn within_physics_window(origin: SpatialOrigin, global_x_mm: i64, global_z_mm: i64) -> bool {
    global_x_mm.abs_diff(origin.global_position().x_mm) <= PHYSICS_WINDOW_HALF_MM as u64
        && global_z_mm.abs_diff(origin.global_position().z_mm) <= PHYSICS_WINDOW_HALF_MM as u64
}

fn build_indoor_collider(
    map: &LocalMap,
    local_origin: Option<super::LocalSpatialAreaOrigin>,
) -> Option<Vec<Collider>> {
    let mut builder = PhysicsMeshBuilder::default();
    let tile_size_mm = local_origin
        .map(|origin| i64::from(origin.tile_size_mm))
        .filter(|size| *size > 0)
        .unwrap_or(PHYSICS_INDOOR_TILE_MM);
    let reference_x = local_origin.map_or(0.5, |origin| origin.local_position.x);
    let reference_z = local_origin.map_or(0.5, |origin| origin.local_position.y);
    let left_x = local_tile_edge_mm(0, reference_x, tile_size_mm)?;
    let right_x = local_tile_edge_mm(map.width, reference_x, tile_size_mm)?;
    let top_z = local_tile_edge_mm(0, reference_z, tile_size_mm)?;
    let bottom_z = local_tile_edge_mm(map.height, reference_z, tile_size_mm)?;

    for y in 0..map.height {
        for x in 0..map.width {
            let tile = GridPosition { x, y };
            let terrain = map.terrain_at(tile)?;
            let x0 = local_tile_edge_mm(x, reference_x, tile_size_mm)?;
            let x1 = x0.checked_add(tile_size_mm)?;
            let z0 = local_tile_edge_mm(y, reference_z, tile_size_mm)?;
            let z1 = z0.checked_add(tile_size_mm)?;
            if terrain.is_walkable() {
                // One welded triangulated floor follows the saved walkable topology.
                // Local Y=0 is the area's calibrated global floor datum; cave areas
                // obtain that datum from the versioned cave-elevation model.
                let _ = builder.quad([x0, 0, z0], [x0, 0, z1], [x1, 0, z1], [x1, 0, z0]);
            } else {
                let _ = builder.box_centered(
                    [
                        x0 + tile_size_mm / 2,
                        PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                        z0 + tile_size_mm / 2,
                    ],
                    [
                        tile_size_mm / 2,
                        PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                        tile_size_mm / 2,
                    ],
                );
            }
        }
    }

    // Exits remain interaction-driven in the transitional local-map model.
    // Perimeter panels share the same calibrated local frame as the floor mesh.
    for x in 0..map.width {
        let center_x = local_tile_edge_mm(x, reference_x, tile_size_mm)? + tile_size_mm / 2;
        for edge_z in [top_z, bottom_z] {
            let _ = builder.box_centered(
                [center_x, PHYSICS_OBSTACLE_HALF_HEIGHT_MM, edge_z],
                [
                    tile_size_mm / 2,
                    PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                    PHYSICS_DOOR_THICKNESS_MM / 2,
                ],
            );
        }
    }
    for y in 0..map.height {
        let center_z = local_tile_edge_mm(y, reference_z, tile_size_mm)? + tile_size_mm / 2;
        for edge_x in [left_x, right_x] {
            let _ = builder.box_centered(
                [edge_x, PHYSICS_OBSTACLE_HALF_HEIGHT_MM, center_z],
                [
                    PHYSICS_DOOR_THICKNESS_MM / 2,
                    PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                    tile_size_mm / 2,
                ],
            );
        }
    }

    for prop in &map.props {
        let width_tiles = i64::from(prop.kind.footprint_width());
        let prop_x = local_tile_edge_mm(prop.position.x, reference_x, tile_size_mm)?;
        let prop_z = local_tile_edge_mm(prop.position.y, reference_z, tile_size_mm)?;
        let center_x = prop_x.checked_add(width_tiles.checked_mul(tile_size_mm)? / 2)?;
        let center_z = prop_z.checked_add(tile_size_mm / 2)?;
        let _ = builder.box_centered(
            [center_x, PHYSICS_OBSTACLE_HALF_HEIGHT_MM, center_z],
            [
                width_tiles.checked_mul(tile_size_mm)? / 2,
                PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                tile_size_mm / 2,
            ],
        );
    }

    for encounter in &map.encounters {
        if encounter.status == SpatialEncounterStatus::Active {
            let x = local_tile_edge_mm(encounter.position.x, reference_x, tile_size_mm)?;
            let z = local_tile_edge_mm(encounter.position.y, reference_z, tile_size_mm)?;
            let _ = builder.box_centered(
                [
                    x + tile_size_mm / 2,
                    PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                    z + tile_size_mm / 2,
                ],
                [
                    tile_size_mm / 2,
                    PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                    tile_size_mm / 2,
                ],
            );
        }
    }

    for door in &map.doors {
        if door.state == DoorState::Open {
            continue;
        }
        let a_x = local_tile_edge_mm(door.edge.a.x, reference_x, tile_size_mm)? + tile_size_mm / 2;
        let a_z = local_tile_edge_mm(door.edge.a.y, reference_z, tile_size_mm)? + tile_size_mm / 2;
        let b_x = local_tile_edge_mm(door.edge.b.x, reference_x, tile_size_mm)? + tile_size_mm / 2;
        let b_z = local_tile_edge_mm(door.edge.b.y, reference_z, tile_size_mm)? + tile_size_mm / 2;
        let half = if door.edge.a.x != door.edge.b.x {
            [
                PHYSICS_DOOR_THICKNESS_MM / 2,
                PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                tile_size_mm / 2,
            ]
        } else {
            [
                tile_size_mm / 2,
                PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                PHYSICS_DOOR_THICKNESS_MM / 2,
            ]
        };
        let _ = builder.box_centered(
            [
                (a_x + b_x) / 2,
                PHYSICS_OBSTACLE_HALF_HEIGHT_MM,
                (a_z + b_z) / 2,
            ],
            half,
        );
    }
    builder.finish()
}

fn local_tile_edge_mm(tile: u16, reference_center: f32, tile_size_mm: i64) -> Option<i64> {
    let offset_tiles = f64::from(tile) - (f64::from(reference_center) - 0.5);
    let offset_mm = offset_tiles * tile_size_mm as f64;
    if !offset_mm.is_finite() || offset_mm < i64::MIN as f64 || offset_mm > i64::MAX as f64 {
        return None;
    }
    Some(offset_mm.round() as i64)
}
