//! State-driven audio integration. Verdandi owns music, effects, ambience,
//! procedural generation, mixing, and playback; Irondahl maps game state to controls.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use verdandi::prelude::{
    realistic::{
        EnvironmentalAmbienceConfig, EnvironmentalAmbienceGenerator, EnvironmentalAmbienceProfile,
        WindConfig, WindGenerator,
    },
    AudioBus, AudioClip, AudioController, LoopKey, MusicConfig, MusicPace, MusicPreset,
    MusicStinger, ProceduralGenerator, ProceduralMusicPlugin, SoundCategory,
};

#[cfg(any(target_os = "android", test))]
use verdandi::prelude::{MusicShared, SoundController};

use crate::audio_settings::AudioSettings;
use crate::bevy_combat::CombatState;
use crate::bevy_lifecycle::{LifecyclePhase, LifecycleState};
use crate::bevy_presentation::{NavigationState, ScreenId};
use crate::bevy_spatial::SpatialExplorationState;
use crate::game::combat::CombatResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MusicContext {
    Title,
    Exploration,
    Settlement,
    Danger,
    Combat,
}

impl MusicContext {
    fn arrangement(self) -> (MusicPreset, MusicPace, f32) {
        match self {
            Self::Title => (MusicPreset::MythicAmbient, MusicPace::Standard, 0.22),
            Self::Exploration => (MusicPreset::MythicAmbient, MusicPace::Standard, 0.48),
            Self::Settlement => (MusicPreset::ClassicalAmbient, MusicPace::Standard, 0.32),
            Self::Danger => (MusicPreset::HeavyMetal, MusicPace::Fast, 0.78),
            Self::Combat => (MusicPreset::LegendaryMetal, MusicPace::Fast, 1.0),
        }
    }
}

#[derive(Resource)]
struct AudioRuntimeState {
    context: Option<MusicContext>,
    seed: Option<u64>,
    last_combat_result: Option<CombatResult>,
}

impl Default for AudioRuntimeState {
    fn default() -> Self {
        Self {
            context: Some(MusicContext::Title),
            seed: Some(1),
            last_combat_result: None,
        }
    }
}

struct RetiredAmbienceClip {
    _clip: Arc<AudioClip>,
    remaining_seconds: f32,
}

#[derive(Resource, Default)]
struct WindAmbienceRuntime {
    active_seed: Option<u64>,
    prepared_seed: Option<u64>,
    clip: Option<Arc<AudioClip>>,
    retired_clips: Vec<RetiredAmbienceClip>,
}

#[derive(Resource, Default)]
struct EnvironmentalAmbienceRuntime {
    active: Option<(EnvironmentalAmbienceProfile, u64)>,
    prepared: Option<(EnvironmentalAmbienceProfile, u64)>,
    clip: Option<Arc<AudioClip>>,
    retired_clips: Vec<RetiredAmbienceClip>,
    profile_check_elapsed_seconds: f32,
    has_checked_profile: bool,
}

const WIND_LOOP_KEY: LoopKey = LoopKey(0x5445_5553_5749_4E44);
const AREA_AMBIENCE_LOOP_KEY: LoopKey = LoopKey(0x5445_5553_414D_4249);
const OUTPUT_SAMPLE_RATE: u32 = 44_100;
const WIND_LOOP_SECONDS: usize = 10;
const WIND_CROSSFADE_FRAMES: usize = OUTPUT_SAMPLE_RATE as usize / 2;

/// Stop every Verdandi output immediately before the Bevy app exits.
///
/// Android finishes its Activity asynchronously, so silence the audio callback first
/// rather than leaving the endless music source audible during lifecycle teardown.
#[cfg(target_os = "android")]
pub(crate) fn silence_for_shutdown(controller: &AudioController) {
    silence_audio_output(controller.shared(), controller.sounds());
}

#[cfg(any(target_os = "android", test))]
fn silence_audio_output(shared: &MusicShared, sounds: &SoundController) {
    shared.pause();
    shared.set_muted(true);
    sounds.set_category_muted(SoundCategory::Effects, true);
    sounds.set_category_muted(SoundCategory::Ambience, true);
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins(ProceduralMusicPlugin::new(MusicConfig {
        auto_intensity: false,
        intensity: 0.22,
        ..default()
    }))
    .init_resource::<AudioRuntimeState>()
    .init_resource::<WindAmbienceRuntime>()
    .init_resource::<EnvironmentalAmbienceRuntime>()
    .add_systems(
        Update,
        (
            sync_music_context,
            apply_audio_buses,
            sync_outdoor_wind_ambience,
            sync_environmental_ambience,
        )
            .chain(),
    );
}

fn sync_music_context(
    lifecycle: Res<LifecycleState>,
    combat: Res<CombatState>,
    controller: Res<AudioController>,
    mut runtime: ResMut<AudioRuntimeState>,
) {
    match combat.result_outcome() {
        Some(outcome) if runtime.last_combat_result != Some(outcome) => {
            let stinger = match outcome {
                CombatResult::Victory => MusicStinger::Victory,
                CombatResult::Defeat => MusicStinger::Defeat,
                CombatResult::Fled => MusicStinger::Retreat,
            };
            controller.play_stinger(stinger);
            runtime.last_combat_result = Some(outcome);
        }
        None => runtime.last_combat_result = None,
        _ => {}
    }

    let (context, seed) = resolve_context(&lifecycle, &combat);
    if runtime.seed != Some(seed) {
        controller.set_seed(seed);
        runtime.seed = Some(seed);
    }
    if runtime.context == Some(context) {
        return;
    }

    let previous = runtime.context;
    let (preset, pace, intensity) = context.arrangement();
    controller.set_auto_intensity(false);
    controller.set_intensity(intensity);
    controller.set_preset_immediate(preset, pace);
    if context == MusicContext::Combat && previous != Some(MusicContext::Combat) {
        controller.play_stinger(MusicStinger::CombatStart);
    }
    runtime.context = Some(context);
}

fn apply_audio_buses(settings: Res<AudioSettings>, controller: Res<AudioController>) {
    if !settings.is_changed() {
        return;
    }

    controller.set_bus_volume(AudioBus::Music, settings.music_gain());
    controller.set_bus_volume(AudioBus::Effects, settings.sfx_gain());
    controller.set_bus_volume(AudioBus::Ambience, settings.ambience_gain());
}

fn sync_outdoor_wind_ambience(
    time: Res<Time>,
    navigation: Res<NavigationState>,
    gameplay: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    spatial: Res<SpatialExplorationState>,
    lifecycle: Res<LifecycleState>,
    controller: Res<AudioController>,
    mut runtime: ResMut<WindAmbienceRuntime>,
) {
    let delta = time.delta_secs().max(0.0);
    for retired in &mut runtime.retired_clips {
        retired.remaining_seconds -= delta;
    }
    runtime
        .retired_clips
        .retain(|retired| retired.remaining_seconds > 0.0);

    let should_play = navigation.current_screen == Some(ScreenId::SpatialExploration)
        && !gameplay.is_paused()
        && spatial.outdoor_ambience_active();
    if !should_play {
        if runtime.active_seed.is_some() {
            match controller.stop_loop(WIND_LOOP_KEY, Duration::from_millis(1_500)) {
                Ok(()) => runtime.active_seed = None,
                Err(error) => debug!("Verdandi could not stop outdoor ambience yet: {error:?}"),
            }
        }
        return;
    }

    let Some(session) = lifecycle.session.as_ref() else {
        if runtime.active_seed.is_some() {
            match controller.stop_loop(WIND_LOOP_KEY, Duration::from_millis(1_500)) {
                Ok(()) => runtime.active_seed = None,
                Err(error) => debug!("Verdandi could not stop outdoor ambience yet: {error:?}"),
            }
        }
        return;
    };
    let seed = session
        .state
        .world
        .generation
        .map(|generation| generation.seed)
        .or(session.state.world.geography_seed)
        .unwrap_or(session.state.rng_state);
    if runtime.active_seed == Some(seed) {
        return;
    }

    if runtime.prepared_seed != Some(seed) {
        let Some(clip) = create_wind_loop(seed) else {
            warn!("Could not prepare realistic outdoor wind ambience");
            return;
        };
        if let Some(previous) = runtime.clip.replace(clip) {
            runtime.retired_clips.push(RetiredAmbienceClip {
                _clip: previous,
                remaining_seconds: 2.5,
            });
        }
        runtime.prepared_seed = Some(seed);
    }
    let Some(clip) = runtime.clip.clone() else {
        return;
    };
    match controller.play_loop(
        WIND_LOOP_KEY,
        clip,
        SoundCategory::Ambience,
        0.24,
        Duration::from_millis(1_800),
    ) {
        Ok(()) => runtime.active_seed = Some(seed),
        Err(error) => debug!("Verdandi rejected outdoor ambience: {error:?}"),
    }
}

fn sync_environmental_ambience(
    time: Res<Time>,
    navigation: Res<NavigationState>,
    gameplay: Res<crate::bevy_gameplay::GameplayRuntimeState>,
    spatial: Res<SpatialExplorationState>,
    lifecycle: Res<LifecycleState>,
    controller: Res<AudioController>,
    mut runtime: ResMut<EnvironmentalAmbienceRuntime>,
) {
    let delta = time.delta_secs().max(0.0);
    for retired in &mut runtime.retired_clips {
        retired.remaining_seconds -= delta;
    }
    runtime
        .retired_clips
        .retain(|retired| retired.remaining_seconds > 0.0);

    let Some(session) = lifecycle.session.as_ref() else {
        stop_environmental_ambience(&controller, &mut runtime);
        runtime.has_checked_profile = false;
        return;
    };
    let should_play =
        navigation.current_screen == Some(ScreenId::SpatialExploration) && !gameplay.is_paused();
    if !should_play {
        stop_environmental_ambience(&controller, &mut runtime);
        runtime.has_checked_profile = false;
        return;
    }

    runtime.profile_check_elapsed_seconds += delta;
    if runtime.has_checked_profile && runtime.profile_check_elapsed_seconds < 0.5 {
        return;
    }
    runtime.profile_check_elapsed_seconds = 0.0;
    runtime.has_checked_profile = true;

    let Some(profile) = spatial.environmental_ambience_profile(&session.state) else {
        stop_environmental_ambience(&controller, &mut runtime);
        return;
    };

    let seed = session
        .state
        .world
        .generation
        .map(|generation| generation.seed)
        .or(session.state.world.geography_seed)
        .unwrap_or(session.state.rng_state);
    let identity = (profile, seed);
    if runtime.active == Some(identity) {
        return;
    }

    if runtime.prepared != Some(identity) {
        let Some(clip) = create_environmental_ambience_loop(profile, ambience_seed(seed, profile))
        else {
            warn!("Could not prepare realistic area ambience");
            return;
        };
        if let Some(previous) = runtime.clip.replace(clip) {
            runtime.retired_clips.push(RetiredAmbienceClip {
                _clip: previous,
                remaining_seconds: 2.5,
            });
        }
        runtime.prepared = Some(identity);
    }
    let Some(clip) = runtime.clip.clone() else {
        return;
    };
    match controller.play_loop(
        AREA_AMBIENCE_LOOP_KEY,
        clip,
        SoundCategory::Ambience,
        0.14,
        Duration::from_millis(1_800),
    ) {
        Ok(()) => runtime.active = Some(identity),
        Err(error) => debug!("Verdandi rejected area ambience: {error:?}"),
    }
}

fn stop_environmental_ambience(
    controller: &AudioController,
    runtime: &mut EnvironmentalAmbienceRuntime,
) {
    if runtime.active.is_some() {
        match controller.stop_loop(AREA_AMBIENCE_LOOP_KEY, Duration::from_millis(1_500)) {
            Ok(()) => runtime.active = None,
            Err(error) => debug!("Verdandi could not stop area ambience yet: {error:?}"),
        }
    }
}

fn ambience_seed(seed: u64, profile: EnvironmentalAmbienceProfile) -> u64 {
    let profile_seed = match profile {
        EnvironmentalAmbienceProfile::Stream => 0x5354_5245_414D,
        EnvironmentalAmbienceProfile::River => 0x0052_4956_4552,
        EnvironmentalAmbienceProfile::Waterfall => 0x5741_5445_5246_414C,
        EnvironmentalAmbienceProfile::Shoreline => 0x5348_4F52_454C_494E,
        EnvironmentalAmbienceProfile::Hearth => 0x4845_4152_5448,
        EnvironmentalAmbienceProfile::Campfire => 0x4341_4D50_4649_5245,
        EnvironmentalAmbienceProfile::Cave => 0x4341_5645,
        EnvironmentalAmbienceProfile::Woodland => 0x574F_4F44_4C41_4E44,
        EnvironmentalAmbienceProfile::Meadow => 0x4D45_4144_4F57,
        EnvironmentalAmbienceProfile::Settlement => 0x5345_5454_4C45,
    };
    seed ^ profile_seed
}

fn create_environmental_ambience_loop(
    profile: EnvironmentalAmbienceProfile,
    seed: u64,
) -> Option<Arc<AudioClip>> {
    let config = EnvironmentalAmbienceConfig {
        sample_rate: OUTPUT_SAMPLE_RATE,
        profile,
        intensity: 0.42,
        activity: 0.30,
        brightness: 0.38,
    };
    let mut generator = EnvironmentalAmbienceGenerator::new(config, seed).ok()?;
    let mut source = vec![0.0_f32; WIND_LOOP_SECONDS * OUTPUT_SAMPLE_RATE as usize * 2];
    generator.render(&mut source).ok()?;
    let samples = crossfade_loop(&source, WIND_CROSSFADE_FRAMES)?;
    AudioClip::from_samples(OUTPUT_SAMPLE_RATE, 2, samples)
        .ok()
        .map(Arc::new)
}

fn create_wind_loop(seed: u64) -> Option<Arc<AudioClip>> {
    let config = WindConfig {
        sample_rate: OUTPUT_SAMPLE_RATE,
        intensity: 0.28,
        brightness: 0.32,
    };
    let mut generator = WindGenerator::new(config, seed).ok()?;
    let mut source = vec![0.0_f32; WIND_LOOP_SECONDS * OUTPUT_SAMPLE_RATE as usize * 2];
    generator.render(&mut source).ok()?;
    let samples = crossfade_loop(&source, WIND_CROSSFADE_FRAMES)?;
    AudioClip::from_samples(OUTPUT_SAMPLE_RATE, 2, samples)
        .ok()
        .map(Arc::new)
}

fn crossfade_loop(source: &[f32], fade_frames: usize) -> Option<Vec<f32>> {
    if !source.len().is_multiple_of(2) || fade_frames < 2 {
        return None;
    }
    let frame_count = source.len() / 2;
    if frame_count <= fade_frames * 2 {
        return None;
    }

    let mut output = Vec::with_capacity((frame_count - fade_frames) * 2);
    output.extend_from_slice(&source[fade_frames * 2..(frame_count - fade_frames) * 2]);
    for frame in 0..fade_frames {
        let blend = frame as f32 / (fade_frames - 1) as f32;
        let tail = (frame_count - fade_frames + frame) * 2;
        let head = frame * 2;
        for channel in 0..2 {
            output.push(source[tail + channel] * (1.0 - blend) + source[head + channel] * blend);
        }
    }
    Some(output)
}

fn resolve_context(lifecycle: &LifecycleState, combat: &CombatState) -> (MusicContext, u64) {
    let Some(session) = lifecycle.session.as_ref() else {
        return (MusicContext::Title, 1);
    };
    if !matches!(
        lifecycle.phase,
        LifecyclePhase::Complete | LifecyclePhase::QuitConfirm
    ) {
        return (MusicContext::Title, 1);
    }

    let game = &session.state;
    let seed = game
        .world
        .generation
        .map(|generation| generation.seed)
        .or(game.world.geography_seed)
        .unwrap_or(game.rng_state);
    let context = if combat.is_presenting() {
        MusicContext::Combat
    } else if game.threat.active
        || game
            .world
            .location_by_id(game.character.location_id)
            .is_some_and(|location| location.dangerous)
    {
        MusicContext::Danger
    } else if game
        .world
        .location_by_id(game.character.location_id)
        .is_some_and(|location| is_settlement_layout(location.spatial_layout.as_deref()))
    {
        MusicContext::Settlement
    } else {
        MusicContext::Exploration
    };
    (context, seed)
}

fn is_settlement_layout(layout: Option<&str>) -> bool {
    matches!(
        layout,
        Some("settlement" | "village" | "town" | "city" | "hollow_market_square")
    )
}

#[cfg(test)]
#[path = "../tests/unit/bevy_audio_manager.rs"]
mod tests;
