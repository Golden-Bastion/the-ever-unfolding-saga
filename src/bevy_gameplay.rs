//! Bevy presentation and interaction for the spatial pause menu and World Map.
//!
//! The former Gameplay dashboard has been retired. This adapter now owns only
//! navigation overlays hosted by the active spatial exploration scene.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::bevy_lifecycle::{LifecyclePhase, LifecycleState};
use crate::bevy_presentation::{self, GameplayInputQueue, NavigationState, ScreenId};
use crate::bevy_spatial::SpatialExplorationState;
use crate::bevy_world_geography_map::{self, WorldGeographyMapTextureCache};
use crate::game::{actions, world_map};
use crate::input::InputEvent;
use crate::presentation::WorldMapView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GameplayMenuScreen {
    Closed,
    WorldMap,
    Pause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PauseAction {
    Resume,
    Map,
    Meditate,
    Character,
    NewGame,
    LoadGame,
    Options,
    Quit,
}

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GameplayRuntimeState {
    paused: bool,
}

/// Root for the pause and World Map overlays. It intentionally is not a
/// BevyScreenRoot: spatial scene refreshes and other screen transitions must
/// not implicitly destroy this independently-owned presentation tree.
#[derive(Component)]
struct GameplayMenuOverlayRoot;

#[derive(SystemParam)]
struct GameplayMenuOverlayAssets<'w> {
    images: ResMut<'w, Assets<Image>>,
    geography_map_cache: ResMut<'w, WorldGeographyMapTextureCache>,
    spatial_state: Res<'w, SpatialExplorationState>,
}

#[derive(Resource, Default)]
struct GameplayMenuOverlayPresentation {
    screen: Option<GameplayMenuScreen>,
}

impl GameplayRuntimeState {
    pub(crate) fn is_paused(self) -> bool {
        self.paused
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct GameplayMenuChoice {
    screen: GameplayMenuScreen,
    index: usize,
}

#[derive(Resource)]
pub(crate) struct GameplayMenuState {
    pub(crate) screen: GameplayMenuScreen,
    pub(crate) pause_selected: usize,
}

impl Default for GameplayMenuState {
    fn default() -> Self {
        Self {
            screen: GameplayMenuScreen::Closed,
            pause_selected: 0,
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<GameplayMenuState>()
        .init_resource::<GameplayRuntimeState>()
        .init_resource::<GameplayMenuOverlayPresentation>()
        .add_systems(
            Update,
            (
                gameplay_input,
                sync_gameplay_menu_selection,
                sync_gameplay_menu_overlay,
            )
                .chain(),
        );
}

fn accepts_gameplay_input(
    current_screen: Option<ScreenId>,
    menu_screen: GameplayMenuScreen,
) -> bool {
    current_screen == Some(ScreenId::SpatialExploration)
        && matches!(
            menu_screen,
            GameplayMenuScreen::Pause | GameplayMenuScreen::WorldMap
        )
}

fn gameplay_input(
    mut lifecycle: ResMut<LifecycleState>,
    mut gameplay: ResMut<GameplayMenuState>,
    mut runtime_state: ResMut<GameplayRuntimeState>,
    mut navigation_state: ResMut<NavigationState>,
    mut spatial_state: ResMut<crate::bevy_spatial::SpatialExplorationState>,
    mut input_queue: ResMut<GameplayInputQueue>,
) {
    if lifecycle.phase != LifecyclePhase::Complete
        || lifecycle.session.is_none()
        || !accepts_gameplay_input(navigation_state.current_screen, gameplay.screen)
    {
        return;
    }
    if input_queue.0.is_empty() {
        return;
    }

    let events = std::mem::take(&mut input_queue.0);
    for event in events {
        match event {
            InputEvent::Up => move_selection(&mut gameplay, &mut navigation_state, -1, &lifecycle),
            InputEvent::Down => move_selection(&mut gameplay, &mut navigation_state, 1, &lifecycle),
            InputEvent::Home => {
                if gameplay.screen == GameplayMenuScreen::Pause {
                    gameplay.pause_selected = 0;
                }
                navigation_state.selected = 0;
            }
            InputEvent::SetSelection(index) => {
                set_selection(&mut gameplay, &mut navigation_state, index, &lifecycle);
            }
            InputEvent::End => {
                move_selection_to_end(&mut gameplay, &mut navigation_state, &lifecycle)
            }
            InputEvent::Cancel | InputEvent::Backspace => match gameplay.screen {
                GameplayMenuScreen::WorldMap => {
                    gameplay.screen = GameplayMenuScreen::Pause;
                    navigation_state.selected = gameplay.pause_selected;
                    spatial_state.request_presentation_refresh();
                }
                GameplayMenuScreen::Pause => {
                    close_pause(&mut gameplay, &mut runtime_state, &mut navigation_state);
                    spatial_state.request_presentation_refresh();
                }
                GameplayMenuScreen::Closed => {}
            },
            InputEvent::Confirm => {
                activate_selection(
                    &mut lifecycle,
                    &mut gameplay,
                    &mut runtime_state,
                    &mut navigation_state,
                    &mut spatial_state,
                );
            }
            _ => {}
        }
    }
}

fn selection_count(gameplay: &GameplayMenuState, lifecycle: &LifecycleState) -> usize {
    if lifecycle.session.is_none() {
        return 0;
    }
    match gameplay.screen {
        GameplayMenuScreen::Closed => 0,
        GameplayMenuScreen::WorldMap => 1,
        GameplayMenuScreen::Pause => pause_action_count(meditation_is_available(lifecycle)),
    }
}

fn set_selection(
    gameplay: &mut GameplayMenuState,
    navigation_state: &mut NavigationState,
    selected: usize,
    lifecycle: &LifecycleState,
) {
    let count = selection_count(gameplay, lifecycle);
    if count == 0 {
        return;
    }
    let selected = selected.min(count - 1);
    if gameplay.screen == GameplayMenuScreen::Pause {
        gameplay.pause_selected = selected;
    } else if gameplay.screen != GameplayMenuScreen::WorldMap {
        return;
    }
    navigation_state.selected = if gameplay.screen == GameplayMenuScreen::WorldMap {
        0
    } else {
        selected
    };
}

fn move_selection(
    gameplay: &mut GameplayMenuState,
    navigation_state: &mut NavigationState,
    direction: isize,
    lifecycle: &LifecycleState,
) {
    let count = selection_count(gameplay, lifecycle);
    if count == 0 {
        return;
    }
    let selected = if gameplay.screen == GameplayMenuScreen::Pause {
        gameplay.pause_selected
    } else {
        0
    };
    set_selection(
        gameplay,
        navigation_state,
        (selected as isize + direction).rem_euclid(count as isize) as usize,
        lifecycle,
    );
}

fn move_selection_to_end(
    gameplay: &mut GameplayMenuState,
    navigation_state: &mut NavigationState,
    lifecycle: &LifecycleState,
) {
    let count = selection_count(gameplay, lifecycle);
    if count > 0 {
        set_selection(gameplay, navigation_state, count - 1, lifecycle);
    }
}

pub(crate) fn open_pause(
    gameplay: &mut GameplayMenuState,
    runtime_state: &mut GameplayRuntimeState,
    navigation_state: &mut NavigationState,
) {
    gameplay.screen = GameplayMenuScreen::Pause;
    gameplay.pause_selected = 0;
    runtime_state.set_paused(true);
    navigation_state.selected = 0;
}

fn close_pause(
    gameplay: &mut GameplayMenuState,
    runtime_state: &mut GameplayRuntimeState,
    navigation_state: &mut NavigationState,
) {
    gameplay.screen = GameplayMenuScreen::Closed;
    runtime_state.set_paused(false);
    navigation_state.current_screen = Some(ScreenId::SpatialExploration);
    navigation_state.selected = 0;
}

fn sync_gameplay_menu_selection(
    navigation_state: Res<NavigationState>,
    gameplay: Res<GameplayMenuState>,
    mut commands: Commands,
    buttons: Query<(
        Entity,
        &GameplayMenuChoice,
        Option<&bevy_presentation::UiSelected>,
    )>,
) {
    if !matches!(
        navigation_state.current_screen,
        Some(ScreenId::SpatialExploration)
    ) {
        return;
    }
    let selected_index = match gameplay.screen {
        GameplayMenuScreen::Pause => gameplay.pause_selected,
        GameplayMenuScreen::WorldMap => 0,
        GameplayMenuScreen::Closed => return,
    };
    for (entity, choice, selected) in &buttons {
        let should_select = choice.screen == gameplay.screen && choice.index == selected_index;
        if should_select != selected.is_some() {
            if should_select {
                commands
                    .entity(entity)
                    .insert(bevy_presentation::UiSelected);
            } else {
                commands
                    .entity(entity)
                    .remove::<bevy_presentation::UiSelected>();
            }
        }
    }
}

/// Keep gameplay navigation overlays outside the spatial scene's rebuild
/// boundary. The spatial renderer may replace its complete world/UI tree when
/// streamed geometry changes; that must not recreate the map viewport, lose
/// its live canvas transform, or interrupt a pause-menu gesture.
fn sync_gameplay_menu_overlay(
    mut commands: Commands,
    lifecycle: Res<LifecycleState>,
    navigation: Res<NavigationState>,
    gameplay: Res<GameplayMenuState>,
    mut presentation: ResMut<GameplayMenuOverlayPresentation>,
    mut assets: GameplayMenuOverlayAssets,
    mut roots: Query<(Entity, &mut Visibility), With<GameplayMenuOverlayRoot>>,
) {
    let has_active_session = lifecycle.phase == LifecyclePhase::Complete
        && lifecycle.session.is_some()
        && gameplay.screen != GameplayMenuScreen::Closed;

    if !has_active_session {
        for (entity, _) in &mut roots {
            commands.entity(entity).despawn();
        }
        *presentation = GameplayMenuOverlayPresentation::default();
        return;
    }

    if navigation.current_screen != Some(ScreenId::SpatialExploration) {
        for (_, mut visibility) in &mut roots {
            *visibility = Visibility::Hidden;
        }
        return;
    }

    let root_exists = !roots.is_empty();
    if root_exists && presentation.screen == Some(gameplay.screen) {
        for (_, mut visibility) in &mut roots {
            *visibility = Visibility::Inherited;
        }
        return;
    }

    for (entity, _) in &mut roots {
        commands.entity(entity).despawn();
    }

    let root = commands
        .spawn((
            GameplayMenuOverlayRoot,
            bevy::picking::Pickable::IGNORE,
            GlobalZIndex(20),
            Visibility::Inherited,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                min_width: px(0),
                min_height: px(0),
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .id();

    let Some(game_session) = lifecycle.session.as_ref() else {
        return;
    };

    match gameplay.screen {
        GameplayMenuScreen::Pause => {
            let meditation_available =
                actions::build_meditation_view(&game_session.state).safe_to_meditate;
            render_spatial_pause_overlay(
                &mut commands,
                root,
                gameplay.pause_selected,
                meditation_available,
            );
        }
        GameplayMenuScreen::WorldMap => {
            let view = world_map::build_view_with_player_position(
                &game_session.state,
                assets.spatial_state.current_global_surface_position_mm(),
            );
            render_spatial_world_map_overlay(
                &mut commands,
                root,
                &view,
                &mut assets.images,
                &mut assets.geography_map_cache,
            );
        }
        GameplayMenuScreen::Closed => {}
    }

    presentation.screen = Some(gameplay.screen);
}

fn meditation_is_available(lifecycle: &LifecycleState) -> bool {
    lifecycle
        .session
        .as_ref()
        .is_some_and(|session| actions::build_meditation_view(&session.state).safe_to_meditate)
}

fn pause_action_count(meditation_available: bool) -> usize {
    pause_actions_from(
        crate::bevy_lifecycle::load_screen_available(),
        meditation_available,
    )
    .len()
}

fn pause_actions(meditation_available: bool) -> Vec<PauseAction> {
    pause_actions_from(
        crate::bevy_lifecycle::load_screen_available(),
        meditation_available,
    )
}

fn pause_actions_from(has_load: bool, meditation_available: bool) -> Vec<PauseAction> {
    let mut actions = vec![PauseAction::Resume, PauseAction::Map];
    if meditation_available {
        actions.push(PauseAction::Meditate);
    }
    actions.extend([PauseAction::Character, PauseAction::NewGame]);
    if has_load {
        actions.push(PauseAction::LoadGame);
    }
    actions.push(PauseAction::Options);
    actions.push(PauseAction::Quit);
    actions
}

fn open_dedicated_screen(navigation_state: &mut NavigationState, screen: ScreenId) {
    navigation_state.open_screen(screen);
}

fn activate_selection(
    lifecycle: &mut LifecycleState,
    gameplay: &mut GameplayMenuState,
    runtime_state: &mut GameplayRuntimeState,
    navigation_state: &mut NavigationState,
    spatial_state: &mut crate::bevy_spatial::SpatialExplorationState,
) {
    match gameplay.screen {
        GameplayMenuScreen::Pause => {
            let actions = pause_actions(meditation_is_available(lifecycle));
            let Some(action) = actions.get(gameplay.pause_selected).copied() else {
                gameplay.pause_selected = 0;
                navigation_state.selected = 0;
                return;
            };

            match action {
                PauseAction::Meditate => {
                    open_dedicated_screen(navigation_state, ScreenId::Meditation);
                }
                PauseAction::Map => {
                    gameplay.screen = GameplayMenuScreen::WorldMap;
                    navigation_state.selected = 0;
                    spatial_state.request_presentation_refresh();
                }
                PauseAction::Resume => {
                    close_pause(gameplay, runtime_state, navigation_state);
                    spatial_state.request_presentation_refresh();
                }
                PauseAction::Character => {
                    open_dedicated_screen(navigation_state, ScreenId::Character);
                }
                PauseAction::NewGame => {
                    gameplay.screen = GameplayMenuScreen::Closed;
                    gameplay.pause_selected = 0;
                    runtime_state.set_paused(false);
                    lifecycle.start_new_game(navigation_state);
                }
                PauseAction::LoadGame => {
                    if lifecycle.start_load_game(navigation_state) {
                        gameplay.screen = GameplayMenuScreen::Closed;
                        gameplay.pause_selected = 0;
                        runtime_state.set_paused(false);
                    }
                }
                PauseAction::Options => {
                    open_dedicated_screen(navigation_state, ScreenId::Options);
                }
                PauseAction::Quit => {
                    lifecycle.start_quit_confirmation(
                        navigation_state,
                        Some(ScreenId::SpatialExploration),
                    );
                }
            }
        }
        GameplayMenuScreen::WorldMap => {
            gameplay.screen = GameplayMenuScreen::Pause;
            navigation_state.selected = gameplay.pause_selected;
            spatial_state.request_presentation_refresh();
        }
        GameplayMenuScreen::Closed => {}
    }
}

pub(crate) fn render_spatial_pause_overlay(
    commands: &mut Commands,
    parent: Entity,
    selected: usize,
    meditation_available: bool,
) {
    let actions = pause_actions(meditation_available);
    render_pause(commands, parent, &actions, selected);
}

fn render_pause(commands: &mut Commands, parent: Entity, actions: &[PauseAction], selected: usize) {
    let overlay = bevy_presentation::spawn_overlay(commands, parent);
    commands
        .entity(overlay)
        .insert(BackgroundColor(bevy_presentation::THEME_OVERLAY));

    let surface = commands
        .spawn((
            bevy_presentation::UiSurface,
            bevy_presentation::TouchScrollablePanel,
            Node {
                width: percent(60),
                min_width: px(280),
                max_width: px(620),
                max_height: percent(90),
                min_height: px(0),
                padding: UiRect::all(bevy_presentation::responsive_surface_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: bevy_presentation::responsive_compact_gap(),
                overflow: Overflow::scroll(),
                scrollbar_width: bevy_presentation::UI_GOTHIC_SCROLLBAR_TRACK_WIDTH_PX,
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
        ))
        .id();
    commands.entity(overlay).add_child(surface);

    bevy_presentation::spawn_label(commands, surface, "PAUSED");
    bevy_presentation::spawn_muted_label(
        commands,
        surface,
        "The chronicle waits. Resume your journey or choose another action.",
    );
    bevy_presentation::spawn_gothic_divider(
        commands,
        surface,
        bevy_presentation::GothicDividerStyle::Plain,
    );

    let action_stack = bevy_presentation::spawn_full_width_action_button_group(commands, surface);

    for (index, action) in actions.iter().enumerate() {
        let (icon, label) = pause_action_visuals(*action);
        let button =
            bevy_presentation::spawn_action_button(commands, action_stack, index, icon, label);
        commands.entity(button).insert(GameplayMenuChoice {
            screen: GameplayMenuScreen::Pause,
            index,
        });
        #[cfg(target_os = "android")]
        commands
            .entity(button)
            .insert(bevy_presentation::UiManualActivation);
        if index == selected {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn pause_action_visuals(action: PauseAction) -> (&'static str, &'static str) {
    match action {
        PauseAction::Resume => ("resume", "Resume"),
        PauseAction::Map => ("travel", "Map"),
        PauseAction::Meditate => ("meditate", "Meditate"),
        PauseAction::Character => ("character", "Character"),
        PauseAction::NewGame => ("new-game", "New Game"),
        PauseAction::LoadGame => ("load-game", "Load Game"),
        PauseAction::Options => ("options", "Options"),
        PauseAction::Quit => ("quit", "Quit"),
    }
}

pub(crate) fn render_spatial_world_map_overlay(
    commands: &mut Commands,
    parent: Entity,
    view: &WorldMapView,
    images: &mut Assets<Image>,
    texture_cache: &mut WorldGeographyMapTextureCache,
) {
    let overlay = bevy_presentation::spawn_overlay(commands, parent);
    let surface = commands
        .spawn((
            bevy_presentation::UiSurface,
            Node {
                width: percent(98),
                min_width: px(280),
                height: percent(98),
                min_height: px(0),
                padding: UiRect::all(bevy_presentation::responsive_surface_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: bevy_presentation::responsive_compact_gap(),
                overflow: Overflow::clip(),
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
        ))
        .id();
    commands.entity(overlay).add_child(surface);
    render_world_map_content(commands, surface, view, images, texture_cache);
}

fn render_world_map_content(
    commands: &mut Commands,
    panel: Entity,
    view: &WorldMapView,
    images: &mut Assets<Image>,
    texture_cache: &mut WorldGeographyMapTextureCache,
) {
    let header = commands
        .spawn(Node {
            width: percent(100),
            min_width: px(0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            column_gap: bevy_presentation::responsive_compact_gap(),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            flex_shrink: 0.0,
            ..default()
        })
        .id();
    commands.entity(panel).add_child(header);

    let title = commands
        .spawn((
            Text::new("WORLD MAP"),
            Node {
                min_width: px(0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                ..default()
            },
            bevy_presentation::TextContent,
            TextFont::from_font_size(24.0),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(header).add_child(title);

    let close_button = bevy_presentation::spawn_compact_action_button(commands, header, 0, "Close");
    commands.entity(close_button).insert(GameplayMenuChoice {
        screen: GameplayMenuScreen::WorldMap,
        index: 0,
    });
    bevy_presentation::spawn_gothic_divider(
        commands,
        panel,
        bevy_presentation::GothicDividerStyle::Plain,
    );

    if let Some(current) = &view.current_location {
        bevy_presentation::spawn_muted_label(
            commands,
            panel,
            format!(
                "YOU ARE HERE  |  {}  ·  {}",
                current.name, current.region_name
            ),
        );
    } else {
        bevy_presentation::spawn_muted_label(
            commands,
            panel,
            "Your current location could not be resolved.",
        );
    }

    if view.surface_regions.is_empty() || view.geography_seed.is_none() {
        bevy_presentation::spawn_muted_label(
            commands,
            panel,
            "Cartography is not available for this area yet.",
        );
    } else {
        bevy_world_geography_map::render_world_geography_map(
            commands,
            panel,
            view,
            images,
            texture_cache,
        );
    }
}

#[cfg(test)]
#[path = "../tests/unit/bevy_gameplay.rs"]
mod tests;
