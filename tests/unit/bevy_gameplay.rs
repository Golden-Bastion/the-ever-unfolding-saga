use super::*;

#[test]
fn gameplay_runtime_pause_entry_and_exit_update_runtime_state() {
    let mut gameplay = GameplayMenuState::default();
    let mut runtime = GameplayRuntimeState::default();
    let mut navigation = NavigationState::default();

    open_pause(&mut gameplay, &mut runtime, &mut navigation);
    assert_eq!(gameplay.screen, GameplayMenuScreen::Pause);
    assert!(runtime.is_paused());

    close_pause(&mut gameplay, &mut runtime, &mut navigation);
    assert_eq!(gameplay.screen, GameplayMenuScreen::Closed);
    assert!(!runtime.is_paused());
}

#[test]
fn spatial_pause_menu_keeps_spatial_exploration_as_its_parent() {
    let mut gameplay = GameplayMenuState::default();
    let mut runtime = GameplayRuntimeState::default();
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::SpatialExploration),
        ..default()
    };
    open_pause(&mut gameplay, &mut runtime, &mut navigation);
    assert_eq!(gameplay.screen, GameplayMenuScreen::Pause);
    assert!(runtime.is_paused());
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert!(accepts_gameplay_input(
        navigation.current_screen,
        gameplay.screen
    ));
}

#[test]
fn closing_spatial_pause_menu_restores_the_spatial_screen_and_resumes_play() {
    let mut gameplay = GameplayMenuState::default();
    let mut runtime = GameplayRuntimeState::default();
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::SpatialExploration),
        ..default()
    };
    open_pause(&mut gameplay, &mut runtime, &mut navigation);
    close_pause(&mut gameplay, &mut runtime, &mut navigation);
    assert_eq!(gameplay.screen, GameplayMenuScreen::Closed);
    assert!(!runtime.is_paused());
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
}

#[test]
fn gameplay_input_accepts_only_spatial_navigation_overlays() {
    assert!(accepts_gameplay_input(
        Some(ScreenId::SpatialExploration),
        GameplayMenuScreen::Pause
    ));
    assert!(accepts_gameplay_input(
        Some(ScreenId::SpatialExploration),
        GameplayMenuScreen::WorldMap
    ));
    assert!(!accepts_gameplay_input(
        Some(ScreenId::SpatialExploration),
        GameplayMenuScreen::Closed
    ));
    assert!(!accepts_gameplay_input(
        Some(ScreenId::Character),
        GameplayMenuScreen::Pause
    ));
}

#[test]
fn pause_action_count_matches_load_visibility_and_safe_meditation() {
    assert_eq!(pause_actions_from(false, false).len(), 6);
    assert_eq!(pause_actions_from(true, false).len(), 7);
    assert_eq!(pause_actions_from(true, true).len(), 8);
}

#[test]
fn pause_action_order_keeps_options_before_quit() {
    assert!(matches!(
        pause_actions_from(false, false).as_slice(),
        [
            PauseAction::Resume,
            PauseAction::Map,
            PauseAction::Character,
            PauseAction::NewGame,
            PauseAction::Options,
            PauseAction::Quit
        ]
    ));
}

#[test]
fn spatial_pause_menu_keeps_map_and_safe_meditation_before_character_actions() {
    assert!(matches!(
        pause_actions_from(true, true).as_slice(),
        [
            PauseAction::Resume,
            PauseAction::Map,
            PauseAction::Meditate,
            PauseAction::Character,
            PauseAction::NewGame,
            PauseAction::LoadGame,
            PauseAction::Options,
            PauseAction::Quit
        ]
    ));
}

#[test]
fn meditation_is_hidden_when_unsafe() {
    assert!(!pause_actions_from(true, false).contains(&PauseAction::Meditate));
}

