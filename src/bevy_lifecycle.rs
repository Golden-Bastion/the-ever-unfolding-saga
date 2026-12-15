//! Bevy lifecycle flow: start, load, character creation, quit, and death.
//!
//! This module owns only frontend orchestration. Game creation, loading,
//! validation, inheritance, and save-path rules remain in the existing model,
//! persistence, and game modules.

use crate::bevy_interactions::{self, PortraitImageCache, PortraitSlotControl};
use crate::bevy_presentation::{
    self, BevyScreenRoot, LifecycleTextField, NavigationState, ScreenId, SemanticInputQueue,
};
use crate::content::CharacterPartContent;
use crate::game::validate_loaded_state;
use crate::game_paths::GamePaths;
use crate::input::InputEvent;
use crate::model::{create_inherited_state, create_new_state, GameState, WorldMode};
use crate::persistence::{
    character_save_path, find_save_files, legacy_save_path, load_game_with_metadata,
};
use crate::presentation::{
    CharacterPortraitLayerView, CharacterPortraitView, DeathView, FactionView, ItemView, ScreenView,
};
#[cfg(target_os = "android")]
use bevy::app::OnAppExitSystems;
use bevy::input_focus::{FocusCause, FocusGained, InputFocus};
use bevy::prelude::*;
use bevy::text::EditableText;
#[cfg(any(target_os = "android", test))]
use bevy::text::TextEdit;
#[cfg(target_os = "android")]
use std::collections::HashSet;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(target_os = "android")]
use verdandi::prelude::AudioController;

#[cfg(target_os = "android")]
#[derive(Resource, Default)]
struct AndroidLifecycleTextSync {
    focused: Option<Entity>,
    last_sent_text: String,
}

#[derive(Component)]
struct LifecycleCreationScreen;

#[derive(Component)]
struct LifecycleCreationContent;

#[derive(Debug, Clone)]
struct SaveEntry {
    path: PathBuf,
    metadata: Option<crate::persistence::SaveMetadata>,
}

#[derive(Component, Clone, Copy)]
struct LoadScreenContent {
    root: Entity,
    rows: Entity,
    messages: Entity,
    footer: Entity,
}

#[derive(Component)]
struct LoadSaveRow {
    key: PathBuf,
    title: Entity,
    detail: Entity,
    load_button: Entity,
    load_label: Entity,
    export_button: Entity,
    export_label: Entity,
    delete_button: Entity,
    delete_label: Entity,
}

#[derive(Component)]
struct LoadEmptyState;

const SAVE_ACTIONS_PER_ENTRY: usize = 3;

fn save_load_action_index(save_index: usize) -> usize {
    save_index * SAVE_ACTIONS_PER_ENTRY
}

fn save_export_action_index(save_index: usize) -> usize {
    save_load_action_index(save_index) + 1
}

fn save_delete_action_index(save_index: usize) -> usize {
    save_load_action_index(save_index) + 2
}

fn save_import_action_index(lifecycle: &LifecycleState) -> usize {
    lifecycle.save_files.len() * SAVE_ACTIONS_PER_ENTRY
}

fn save_back_action_index(lifecycle: &LifecycleState) -> usize {
    save_import_action_index(lifecycle) + 1
}

fn delete_dialog_action_indices(lifecycle: &LifecycleState) -> (usize, usize) {
    let confirm = save_back_action_index(lifecycle) + 1;
    (confirm, confirm + 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LifecyclePhase {
    Start,
    Load,
    CreateCharacter,
    QuitConfirm,
    Death,
    Complete,
}

#[derive(Resource)]
pub(crate) struct LifecycleState {
    pub(crate) phase: LifecyclePhase,
    save_files: Vec<SaveEntry>,
    pending_delete_save: Option<PathBuf>,
    delete_return_selection: usize,
    pub(crate) selected: usize,
    pub(crate) creation_tab: usize,
    pub(crate) world_name: String,
    pub(crate) character_name: String,
    pub(crate) character_title: String,
    appearance_slots: Vec<CreationAppearanceSlot>,
    selected_appearance_slot: usize,
    pub(crate) pending_state: Option<(GameState, PathBuf)>,
    pub(crate) session: Option<GameSession>,
    pub(crate) message: Option<String>,
    quit_variant: usize,
    dirty: bool,
    #[cfg(target_os = "android")]
    last_storage_poll: f32,
    #[cfg(target_os = "android")]
    processed_imports: HashSet<PathBuf>,
}

#[derive(Debug, Clone)]
struct CreationAppearanceSlot {
    name: String,
    parts: Vec<CharacterPartContent>,
    selected_part: usize,
}

impl Default for LifecycleState {
    fn default() -> Self {
        Self {
            phase: LifecyclePhase::Start,
            save_files: Vec::new(),
            pending_delete_save: None,
            delete_return_selection: 0,
            selected: 0,
            creation_tab: 0,
            world_name: "The Ashen Crown".to_string(),
            character_name: String::new(),
            character_title: "The Oathbound".to_string(),
            appearance_slots: Vec::new(),
            selected_appearance_slot: 0,
            pending_state: None,
            session: None,
            message: None,
            quit_variant: 0,
            dirty: true,
            #[cfg(target_os = "android")]
            last_storage_poll: 0.0,
            #[cfg(target_os = "android")]
            processed_imports: HashSet::new(),
        }
    }
}

#[derive(Resource)]
pub(crate) struct GameSession {
    pub(crate) state: GameState,
    pub(crate) save_path: PathBuf,
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<LifecycleState>()
        .add_systems(Startup, initialize)
        .add_systems(
            Update,
            (
                lifecycle_input,
                refresh_storage,
                sync_character_field_values,
                render_if_dirty,
            )
                .chain(),
        )
        .add_observer(on_lifecycle_field_focus_gained);

    #[cfg(target_os = "android")]
    app.init_resource::<AndroidLifecycleTextSync>()
        .add_systems(Update, sync_android_lifecycle_text_input)
        .add_systems(
            Last,
            finish_android_activity_on_app_exit.in_set(OnAppExitSystems),
        );
}

fn initialize(mut lifecycle: ResMut<LifecycleState>) {
    lifecycle.refresh_saves();
}

#[cfg(target_os = "android")]
fn refresh_storage(
    time: Res<Time>,
    navigation: Res<NavigationState>,
    mut lifecycle: ResMut<LifecycleState>,
) {
    if navigation.current_screen != Some(ScreenId::Lifecycle)
        || lifecycle.phase != LifecyclePhase::Load
    {
        return;
    }

    let elapsed = time.elapsed_secs();
    if elapsed - lifecycle.last_storage_poll < 0.5 {
        return;
    }
    lifecycle.last_storage_poll = elapsed;

    let paths = GamePaths::get();
    let entries = match std::fs::read_dir(&paths.save_imports_dir) {
        Ok(entries) => entries,
        Err(error) => {
            lifecycle.message = Some(format!("Could not inspect imported saves: {error}"));
            lifecycle.dirty = true;
            return;
        }
    };

    let mut changed = false;
    for entry in entries.flatten() {
        let source = entry.path();
        if !source.is_file()
            || source.extension().and_then(|value| value.to_str()) != Some("save")
            || lifecycle.processed_imports.contains(&source)
        {
            continue;
        }

        lifecycle.processed_imports.insert(source.clone());
        match crate::persistence::install_imported_save(&source) {
            Ok(target) => {
                let _ = std::fs::remove_file(&source);
                lifecycle.message = Some(format!(
                    "Imported save as {}.",
                    target.file_name().unwrap_or_default().to_string_lossy()
                ));
                changed = true;
            }
            Err(error) => {
                lifecycle.message = Some(format!("Could not import save: {error}"));
                lifecycle.dirty = true;
            }
        }
    }

    if changed {
        lifecycle.refresh_save_catalog();
    }
}

#[cfg(not(target_os = "android"))]
fn refresh_storage(
    _time: Res<Time>,
    _navigation: Res<NavigationState>,
    _lifecycle: ResMut<LifecycleState>,
) {
}

fn lifecycle_input(
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    mut input_queue: ResMut<SemanticInputQueue>,
    mut input_focus: ResMut<InputFocus>,
    fields: Query<(Entity, &LifecycleTextField)>,
    #[cfg(target_os = "android")] audio_controller: Res<AudioController>,
    #[cfg(target_os = "android")] mut app_exit: MessageWriter<AppExit>,
    #[cfg(not(target_os = "android"))] mut commands: Commands,
) {
    let events = std::mem::take(&mut input_queue.0);
    for event in events {
        match event {
            InputEvent::Up => move_selection(&mut lifecycle, &mut navigation, -1),
            InputEvent::Down => move_selection(&mut lifecycle, &mut navigation, 1),
            InputEvent::Home => set_selection(&mut lifecycle, &mut navigation, 0),
            InputEvent::End => {
                let max = max_selection(&lifecycle);
                set_selection(&mut lifecycle, &mut navigation, max);
            }
            InputEvent::SetSelection(index) => {
                set_selection(&mut lifecycle, &mut navigation, index);
            }
            InputEvent::Tab if lifecycle.phase == LifecyclePhase::CreateCharacter => {
                let next_tab = (lifecycle.creation_tab + 1) % 4;
                input_focus.clear();
                select_creation_tab(&mut lifecycle, &mut navigation, next_tab);
            }
            InputEvent::SelectTab(tab)
                if lifecycle.phase == LifecyclePhase::CreateCharacter && tab < 4 =>
            {
                input_focus.clear();
                select_creation_tab(&mut lifecycle, &mut navigation, tab);
            }
            InputEvent::Cancel => handle_cancel(&mut lifecycle, &mut navigation),
            InputEvent::Confirm if lifecycle.phase == LifecyclePhase::CreateCharacter => {
                let focused_field = input_focus
                    .get()
                    .and_then(|entity| fields.get(entity).ok().map(|(_, field)| field.index));
                if should_focus_creation_field(lifecycle.selected, focused_field) {
                    if let Some((entity, _)) = fields
                        .iter()
                        .find(|(_, field)| field.index == lifecycle.selected)
                    {
                        input_focus.set(entity, FocusCause::Navigated);
                    }
                } else {
                    // A focused field's submit action advances the creation flow.
                    // Clear focus before changing the selected field or tab so
                    // the Android bridge closes the keyboard instead of retaining
                    // a stale text target.
                    input_focus.clear();
                    if let Some(exit) = activate_selection(&mut lifecycle, &mut navigation) {
                        if exit {
                            #[cfg(target_os = "android")]
                            {
                                crate::bevy_audio_manager::silence_for_shutdown(&audio_controller);
                                app_exit.write(AppExit::Success);
                            }
                            #[cfg(not(target_os = "android"))]
                            commands.write_message(AppExit::Success);
                            return;
                        }
                    }
                }
            }
            InputEvent::Confirm => {
                if let Some(exit) = activate_selection(&mut lifecycle, &mut navigation) {
                    if exit {
                        #[cfg(target_os = "android")]
                        {
                            crate::bevy_audio_manager::silence_for_shutdown(&audio_controller);
                            app_exit.write(AppExit::Success);
                        }
                        #[cfg(not(target_os = "android"))]
                        commands.write_message(AppExit::Success);
                        return;
                    }
                }
            }
            _ => {}
        }
    }

    if lifecycle.phase != LifecyclePhase::CreateCharacter
        && input_focus
            .get()
            .is_some_and(|entity| fields.get(entity).is_ok())
    {
        input_focus.clear();
    }
}

fn should_focus_creation_field(selected: usize, focused_field: Option<usize>) -> bool {
    selected < 3 && focused_field != Some(selected)
}

#[cfg(any(target_os = "android", test))]
fn replace_text_snapshot(field: &mut EditableText, text: &str) {
    // Native Android input sends the entire current value, not an insertion delta.
    // Replace the buffer directly so Parley never inserts a full snapshot at a stale cursor.
    // Bevy 0.20's clear() also queues a cursor-to-start edit; direct replacement
    // makes that edit obsolete, so replace it with the required cursor-to-end edit.
    field.clear();
    field.editor.set_text(text);
    field.pending_edits.clear();
    field.queue_edit(TextEdit::TextEnd(false));
}

#[cfg(target_os = "android")]
fn sync_android_lifecycle_text_input(
    lifecycle: Res<LifecycleState>,
    mut input_focus: ResMut<InputFocus>,
    mut sync: ResMut<AndroidLifecycleTextSync>,
    mut input_queue: ResMut<SemanticInputQueue>,
    mut fields: Query<(Entity, &mut EditableText), With<LifecycleTextField>>,
) {
    let focused = if lifecycle.phase == LifecyclePhase::CreateCharacter {
        input_focus
            .get()
            .filter(|entity| fields.get(*entity).is_ok())
    } else {
        None
    };

    if sync.focused != focused {
        sync.focused = focused;
        if let Some(entity) = focused {
            if let Ok((_, field)) = fields.get(entity) {
                sync.last_sent_text = field.value().to_string();
                bevy_presentation::android_set_text_input_target(Some(0), &sync.last_sent_text);
            }
        } else {
            sync.last_sent_text.clear();
            bevy_presentation::android_set_text_input_target(None, "");
        }
        return;
    }

    let Some(entity) = focused else {
        return;
    };
    let Ok((_, mut field)) = fields.get_mut(entity) else {
        return;
    };

    for event in bevy_presentation::android_take_text_input_events(0) {
        match event {
            bevy_presentation::AndroidTextInputEvent::Changed(text) => {
                let text = text
                    .chars()
                    .filter(|character| !character.is_control())
                    .collect::<String>();

                if field.value() != &text {
                    replace_text_snapshot(&mut field, &text);
                }
                sync.last_sent_text = text;
            }
            bevy_presentation::AndroidTextInputEvent::Submitted => {
                input_queue.0.push(InputEvent::Confirm);
            }
            bevy_presentation::AndroidTextInputEvent::Dismissed => {
                input_focus.clear();
                sync.focused = None;
                sync.last_sent_text.clear();
            }
        }
    }
}

fn sync_character_field_values(
    mut lifecycle: ResMut<LifecycleState>,
    fields: Query<(&EditableText, &LifecycleTextField), Changed<EditableText>>,
) {
    if lifecycle.phase != LifecyclePhase::CreateCharacter {
        return;
    }

    for (field, marker) in &fields {
        let value = field.value().to_string();
        match marker.index {
            0 if lifecycle.world_name != value => lifecycle.world_name = value,
            1 if lifecycle.character_name != value => lifecycle.character_name = value,
            2 if lifecycle.character_title != value => lifecycle.character_title = value,
            _ => {}
        }
    }
}

fn on_lifecycle_field_focus_gained(
    trigger: On<FocusGained>,
    fields: Query<&LifecycleTextField>,
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
) {
    if lifecycle.phase != LifecyclePhase::CreateCharacter {
        return;
    }

    let Ok(field) = fields.get(trigger.event_target()) else {
        return;
    };

    lifecycle.selected = field.index;
    lifecycle.creation_tab = creation_tab_for_field(field.index);
    navigation.current_screen = Some(ScreenId::Lifecycle);
    navigation.selected = field.index;
}

fn max_selection(lifecycle: &LifecycleState) -> usize {
    match lifecycle.phase {
        LifecyclePhase::Start => start_option_count(lifecycle).saturating_sub(1),
        LifecyclePhase::Load => {
            if lifecycle.pending_delete_save.is_some() {
                delete_dialog_action_indices(lifecycle).1
            } else {
                save_back_action_index(lifecycle)
            }
        }
        LifecyclePhase::CreateCharacter => {
            creation_selection_bounds(lifecycle.creation_tab, lifecycle.appearance_slots.len()).1
        }
        LifecyclePhase::QuitConfirm => 1,
        LifecyclePhase::Death => 2,
        LifecyclePhase::Complete => 0,
    }
}

fn min_selection(lifecycle: &LifecycleState) -> usize {
    match lifecycle.phase {
        LifecyclePhase::Load if lifecycle.pending_delete_save.is_some() => {
            delete_dialog_action_indices(lifecycle).0
        }
        LifecyclePhase::CreateCharacter => {
            creation_selection_bounds(lifecycle.creation_tab, lifecycle.appearance_slots.len()).0
        }
        _ => 0,
    }
}

fn creation_selection_bounds(tab: usize, appearance_slot_count: usize) -> (usize, usize) {
    match tab {
        0 => (0, 0),
        1 => (1, 2),
        2 => {
            let control_count = appearance_slot_count.saturating_mul(2);
            (3, 3 + control_count.saturating_sub(1))
        }
        _ => (7, 7),
    }
}

fn creation_tab_for_field(index: usize) -> usize {
    if index == 0 {
        0
    } else {
        1
    }
}

fn select_creation_tab(
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    tab: usize,
) {
    if tab >= 4 {
        return;
    }
    lifecycle.creation_tab = tab;
    lifecycle.selected = creation_selection_bounds(tab, lifecycle.appearance_slots.len()).0;
    navigation.selected = lifecycle.selected;
    lifecycle.dirty = true;
}

fn creation_appearance_slots(parts: Vec<CharacterPartContent>) -> Vec<CreationAppearanceSlot> {
    let mut grouped = BTreeMap::<String, Vec<CharacterPartContent>>::new();
    for part in parts.into_iter().filter(|part| {
        !part.id.trim().is_empty()
            && (part.selection == crate::content::CharacterPartSelection::SpatialAppearance
                || !part.asset.trim().is_empty())
            && matches!(
                part.selection,
                crate::content::CharacterPartSelection::Appearance
                    | crate::content::CharacterPartSelection::SpatialAppearance
            )
            && part.requires_tags.is_empty()
    }) {
        grouped.entry(part.slot.clone()).or_default().push(part);
    }
    let mut slots = grouped
        .into_iter()
        .map(|(name, mut parts)| {
            parts.sort_by(|left, right| left.id.cmp(&right.id));
            CreationAppearanceSlot {
                name,
                parts,
                selected_part: 0,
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

fn cycle_appearance_part(lifecycle: &mut LifecycleState, direction: isize) {
    let Some(slot) = lifecycle
        .appearance_slots
        .get_mut(lifecycle.selected_appearance_slot)
    else {
        return;
    };
    let choice_count =
        crate::character_appearance::appearance_slot_choice_count(&slot.name, slot.parts.len());
    if choice_count == 0 {
        return;
    }
    slot.selected_part =
        (slot.selected_part as isize + direction).rem_euclid(choice_count as isize) as usize;
    lifecycle.dirty = true;
}

fn apply_selected_character_appearance(lifecycle: &LifecycleState, state: &mut GameState) {
    let selected_parts = selected_appearance_part_ids(lifecycle);
    if !selected_parts.is_empty() {
        state.character.appearance_parts = selected_parts;
    }
}

fn selected_appearance_part_ids(lifecycle: &LifecycleState) -> Vec<String> {
    lifecycle
        .appearance_slots
        .iter()
        .filter_map(|slot| {
            slot.parts
                .get(slot.selected_part)
                .map(|part| part.id.clone())
                .or_else(|| {
                    (slot.selected_part == slot.parts.len()
                        && !slot.parts.is_empty()
                        && crate::character_appearance::appearance_slot_has_none_choice(&slot.name))
                    .then(|| crate::character_appearance::appearance_slot_none_id(&slot.name))
                })
        })
        .collect()
}

fn creation_appearance_portrait(lifecycle: &LifecycleState) -> CharacterPortraitView {
    let mut layers = lifecycle
        .appearance_slots
        .iter()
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

fn set_selection(
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    selected: usize,
) {
    lifecycle.selected = selected.clamp(min_selection(lifecycle), max_selection(lifecycle));
    navigation.selected = lifecycle.selected;
}

fn move_selection(
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    direction: isize,
) {
    let min = min_selection(lifecycle);
    let max = max_selection(lifecycle);
    let selected =
        (lifecycle.selected as isize + direction).clamp(min as isize, max as isize) as usize;
    set_selection(lifecycle, navigation, selected);
}

fn load_save(lifecycle: &mut LifecycleState, path: PathBuf) {
    match load_game_with_metadata(&path) {
        Ok(loaded) => {
            let state = loaded.game;
            let mut warnings = validate_loaded_state(&state);
            let active_mods = crate::mod_manager::active_mods();
            for dependency in &loaded.mod_dependencies {
                match active_mods
                    .iter()
                    .find(|item| item.manifest.id == dependency.id)
                {
                    None => warnings.push(format!(
                        "Missing mod: {} ({}) version {}.",
                        dependency.name, dependency.id, dependency.version
                    )),
                    Some(item) if !item.enabled => warnings.push(format!(
                        "Required mod is disabled: {} ({}) version {}.",
                        dependency.name, dependency.id, dependency.version
                    )),
                    Some(item) if item.manifest.version != dependency.version => {
                        warnings.push(format!(
                            "Mod version mismatch: {} ({}) save={} installed={}.",
                            dependency.name,
                            dependency.id,
                            dependency.version,
                            item.manifest.version
                        ))
                    }
                    Some(_) => {}
                }
            }

            // Preserve the exact selected path, including imported saves that
            // received a collision-safe alternate filename.
            lifecycle.pending_state = Some((state, path));
            lifecycle.message = if warnings.is_empty() {
                None
            } else {
                Some(format!(
                    "Save has warnings. Confirm to continue at your own responsibility:\n{}",
                    warnings.join("\n")
                ))
            };
            if warnings.is_empty() {
                lifecycle.finish_loading();
            } else {
                lifecycle.phase = LifecyclePhase::Complete;
                lifecycle.selected = 0;
            }
            lifecycle.dirty = true;
        }
        Err(error) => {
            lifecycle.message = Some(format!("Could not load save: {error}"));
            lifecycle.dirty = true;
        }
    }
}

fn confirm_delete_save(lifecycle: &mut LifecycleState) {
    let Some(path) = lifecycle.pending_delete_save.take() else {
        return;
    };
    let Some(index) = lifecycle
        .save_files
        .iter()
        .position(|save| save.path == path)
    else {
        lifecycle.message = Some("The selected save is no longer available.".to_string());
        lifecycle.dirty = true;
        return;
    };
    let title = save_title(&lifecycle.save_files[index]);

    match std::fs::remove_file(&path) {
        Ok(()) => {
            lifecycle.save_files.remove(index);
            lifecycle.selected = if lifecycle.save_files.is_empty() {
                save_import_action_index(lifecycle)
            } else {
                save_load_action_index(index.min(lifecycle.save_files.len() - 1))
            };
            lifecycle.message = Some(format!("Deleted save for {title}."));
        }
        Err(error) => {
            lifecycle.selected = lifecycle.delete_return_selection;
            lifecycle.message = Some(format!("Could not delete save: {error}"));
        }
    }
    lifecycle.dirty = true;
}

fn activate_selection(
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
) -> Option<bool> {
    match lifecycle.phase {
        LifecyclePhase::Start => {
            if lifecycle.selected == 0 {
                lifecycle.start_new_game(navigation);
            } else if start_has_load(lifecycle) && lifecycle.selected == 1 {
                lifecycle.start_load_game(navigation);
            } else if lifecycle.selected == start_developer_tools_index(lifecycle) {
                navigation.open_screen(ScreenId::DeveloperTools);
                return None;
            } else if lifecycle.selected == start_options_index(lifecycle) {
                navigation.open_screen(ScreenId::Options);
                return None;
            } else {
                return Some(true);
            }
        }
        LifecyclePhase::Load => {
            if lifecycle.pending_delete_save.is_some() {
                let (confirm, cancel) = delete_dialog_action_indices(lifecycle);
                if lifecycle.selected == confirm {
                    confirm_delete_save(lifecycle);
                } else if lifecycle.selected == cancel {
                    lifecycle.pending_delete_save = None;
                    lifecycle.selected = lifecycle.delete_return_selection;
                    lifecycle.message = None;
                    lifecycle.dirty = true;
                }
            } else {
                let import_index = save_import_action_index(lifecycle);
                let back_index = save_back_action_index(lifecycle);
                if lifecycle.selected == back_index {
                    lifecycle.phase = LifecyclePhase::Start;
                    lifecycle.selected = 0;
                    lifecycle.message = None;
                    lifecycle.pending_state = None;
                    navigation.return_screen = None;
                    navigation.current_screen = Some(ScreenId::Lifecycle);
                    navigation.selected = 0;
                    lifecycle.dirty = true;
                    return None;
                } else if lifecycle.selected == import_index {
                    import_save(lifecycle);
                } else {
                    let save_index = lifecycle.selected / SAVE_ACTIONS_PER_ENTRY;
                    let action = lifecycle.selected % SAVE_ACTIONS_PER_ENTRY;
                    if let Some(save) = lifecycle.save_files.get(save_index).cloned() {
                        match action {
                            0 => load_save(lifecycle, save.path),
                            1 => export_save(lifecycle, &save.path),
                            2 => {
                                lifecycle.delete_return_selection = lifecycle.selected;
                                lifecycle.pending_delete_save = Some(save.path);
                                lifecycle.message = None;
                                lifecycle.selected = delete_dialog_action_indices(lifecycle).1;
                                lifecycle.dirty = true;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        LifecyclePhase::CreateCharacter => match (lifecycle.creation_tab, lifecycle.selected) {
            (0, 0) => select_creation_tab(lifecycle, navigation, 1),
            (1, 1) => set_selection(lifecycle, navigation, 2),
            (1, 2) => select_creation_tab(lifecycle, navigation, 2),
            (2, selection)
                if (3..3 + lifecycle.appearance_slots.len().saturating_mul(2))
                    .contains(&selection) =>
            {
                let control = selection - 3;
                let slot_index = control / 2;
                lifecycle.selected_appearance_slot = slot_index;
                cycle_appearance_part(lifecycle, if control % 2 == 0 { -1 } else { 1 });
            }
            (3, 7) => lifecycle.create_character(),
            _ => {}
        },
        LifecyclePhase::QuitConfirm => {
            if lifecycle.selected == 0 {
                return Some(true);
            }
            lifecycle.cancel_quit_confirmation(navigation);
        }
        LifecyclePhase::Death => match lifecycle.selected {
            0 => {
                lifecycle.create_character();
                lifecycle.message =
                    Some("A new world begins. The old world remains behind.".to_string());
            }
            1 => lifecycle.inherit_character(),
            2 => return Some(true),
            _ => {}
        },
        LifecyclePhase::Complete => {
            if lifecycle.pending_state.is_some() {
                lifecycle.finish_loading();
            } else {
                return Some(true);
            }
        }
    }
    navigation.current_screen = Some(ScreenId::Lifecycle);
    navigation.selected = lifecycle.selected;
    None
}

#[cfg(target_os = "android")]
fn request_android_game_exit() {
    let Some(app) = bevy::android::ANDROID_APP.get().cloned() else {
        bevy::log::warn!("Could not request Android game exit: Android app handle is unavailable");
        return;
    };
    let java_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        let vm = unsafe { jni::JavaVM::from_raw(java_app.vm_as_ptr().cast()) };
        if let Err(error) = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw_activity = java_app.activity_as_ptr() as jni::sys::jobject;
            let activity = unsafe {
                env.as_cast_raw::<jni::refs::Global<jni::objects::JObject>>(&raw_activity)?
            };
            env.call_method(
                activity.as_ref(),
                jni::jni_str!("requestGameExit"),
                jni::jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        }) {
            bevy::log::warn!("Could not request Android game exit: {error}");
        }
    }));
}

#[cfg(target_os = "android")]
fn finish_android_activity_on_app_exit(mut app_exit: MessageReader<AppExit>) {
    if app_exit.read().next().is_some() {
        request_android_game_exit();
    }
}

fn handle_cancel(lifecycle: &mut LifecycleState, navigation: &mut NavigationState) {
    if lifecycle.phase == LifecyclePhase::Load && lifecycle.pending_delete_save.is_some() {
        lifecycle.pending_delete_save = None;
        lifecycle.selected = lifecycle.delete_return_selection;
        lifecycle.message = None;
        lifecycle.dirty = true;
        navigation.selected = lifecycle.selected;
        return;
    }

    match lifecycle.phase {
        LifecyclePhase::Start => lifecycle.start_quit_confirmation(navigation, None),
        LifecyclePhase::Load | LifecyclePhase::CreateCharacter => {
            lifecycle.phase = LifecyclePhase::Start;
            lifecycle.creation_tab = 0;
            lifecycle.selected = 0;
            lifecycle.pending_delete_save = None;
            lifecycle.message = None;
            navigation.return_screen = None;
            navigation.current_screen = Some(ScreenId::Lifecycle);
            navigation.selected = 0;
            lifecycle.dirty = true;
        }
        LifecyclePhase::QuitConfirm => lifecycle.cancel_quit_confirmation(navigation),
        LifecyclePhase::Death => {
            lifecycle.phase = LifecyclePhase::Start;
            lifecycle.selected = 0;
            lifecycle.message = None;
            navigation.return_screen = None;
            navigation.current_screen = Some(ScreenId::Lifecycle);
            navigation.selected = 0;
            lifecycle.dirty = true;
        }
        LifecyclePhase::Complete => {}
    }
}

fn available_save_files() -> Vec<SaveEntry> {
    let paths = GamePaths::get();
    let mut save_files = find_save_files(&paths.saves_dir).unwrap_or_default();
    let legacy = legacy_save_path(&paths.root);
    if legacy.exists() && !save_files.iter().any(|path| path == &legacy) {
        save_files.push(legacy);
    }
    save_files
        .into_iter()
        .map(|path| SaveEntry {
            metadata: crate::persistence::read_save_metadata(&path).ok(),
            path,
        })
        .collect()
}

/// The Load screen remains available without existing saves because it also
/// owns save import.
pub(crate) fn load_screen_available() -> bool {
    true
}

fn save_title(save: &SaveEntry) -> String {
    save.metadata
        .as_ref()
        .map(|metadata| metadata.character_display_name.clone())
        .unwrap_or_else(|| {
            save.path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| save.path.display().to_string())
        })
}

fn save_detail(save: &SaveEntry) -> String {
    save.metadata
        .as_ref()
        .map(|metadata| metadata.details_line())
        .unwrap_or_else(|| "Save metadata unavailable.".to_string())
}

fn import_save(lifecycle: &mut LifecycleState) {
    #[cfg(not(target_os = "android"))]
    {
        let Some(source) = rfd::FileDialog::new()
            .set_title("Import a save")
            .add_filter("The Ever-Unfolding Saga saves", &["gz", "json", "save"])
            .pick_file()
        else {
            lifecycle.message = Some("Save import cancelled.".to_string());
            lifecycle.dirty = true;
            return;
        };

        match crate::persistence::install_imported_save(&source) {
            Ok(target) => {
                lifecycle.message = Some(format!(
                    "Imported save as {}.",
                    target.file_name().unwrap_or_default().to_string_lossy()
                ));
                lifecycle.refresh_save_catalog();
            }
            Err(error) => {
                lifecycle.message = Some(format!("Could not import save: {error}"));
                lifecycle.dirty = true;
            }
        }
    }

    #[cfg(target_os = "android")]
    {
        if android_request_storage_import("saves") {
            lifecycle.message =
                Some("Choose a save file in the Android document picker.".to_string());
        } else {
            lifecycle.message = Some("The Android document picker is unavailable.".to_string());
        }
        lifecycle.dirty = true;
    }
}

fn export_save(lifecycle: &mut LifecycleState, source: &Path) {
    if let Err(error) = crate::persistence::validate_save(source) {
        lifecycle.message = Some(format!("Could not export invalid save: {error}"));
        lifecycle.dirty = true;
        return;
    }

    let file_name = source
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "ever_unfolding_saga_save.json.gz".to_string());

    #[cfg(not(target_os = "android"))]
    {
        let Some(destination) = rfd::FileDialog::new()
            .set_title("Export save")
            .set_file_name(&file_name)
            .save_file()
        else {
            lifecycle.message = Some("Save export cancelled.".to_string());
            lifecycle.dirty = true;
            return;
        };

        match crate::persistence::export_save(source, &destination) {
            Ok(()) => {
                lifecycle.message = Some(format!("Exported save to {}.", destination.display()));
            }
            Err(error) => {
                lifecycle.message = Some(format!("Could not export save: {error}"));
            }
        }
    }

    #[cfg(target_os = "android")]
    {
        if android_request_storage_export(source, &file_name, "application/gzip") {
            lifecycle.message = Some("Choose a destination for the save export.".to_string());
        } else {
            lifecycle.message = Some("The Android document picker is unavailable.".to_string());
        }
    }
    lifecycle.dirty = true;
}

#[cfg(target_os = "android")]
fn android_request_storage_import(kind: &str) -> bool {
    let Some(app) = bevy::android::ANDROID_APP.get().cloned() else {
        return false;
    };
    let kind = kind.to_owned();
    let java_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        let vm = unsafe { jni::JavaVM::from_raw(java_app.vm_as_ptr().cast()) };
        if let Err(error) = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw_activity = java_app.activity_as_ptr() as jni::sys::jobject;
            let activity = unsafe {
                env.as_cast_raw::<jni::refs::Global<jni::objects::JObject>>(&raw_activity)?
            };
            let value = env.new_string(&kind)?;
            env.call_method(
                activity.as_ref(),
                jni::jni_str!("requestStorageImport"),
                jni::jni_sig!("(Ljava/lang/String;)V"),
                &[jni::JValue::from(&value)],
            )?;
            Ok(())
        }) {
            bevy::log::warn!("Could not open Android document picker: {error}");
        }
    }));
    true
}

#[cfg(target_os = "android")]
pub(crate) fn android_request_storage_export(
    source: &Path,
    file_name: &str,
    mime_type: &str,
) -> bool {
    let Some(app) = bevy::android::ANDROID_APP.get().cloned() else {
        return false;
    };
    let source = source.to_string_lossy().to_string();
    let file_name = file_name.to_owned();
    let mime_type = mime_type.to_owned();
    let java_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        let vm = unsafe { jni::JavaVM::from_raw(java_app.vm_as_ptr().cast()) };
        if let Err(error) = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw_activity = java_app.activity_as_ptr() as jni::sys::jobject;
            let activity = unsafe {
                env.as_cast_raw::<jni::refs::Global<jni::objects::JObject>>(&raw_activity)?
            };
            let source = env.new_string(&source)?;
            let file_name = env.new_string(&file_name)?;
            let mime_type = env.new_string(&mime_type)?;
            env.call_method(
                activity.as_ref(),
                jni::jni_str!("requestStorageExport"),
                jni::jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
                &[
                    jni::JValue::from(&source),
                    jni::JValue::from(&file_name),
                    jni::JValue::from(&mime_type),
                ],
            )?;
            Ok(())
        }) {
            bevy::log::warn!("Could not open Android export picker: {error}");
        }
    }));
    true
}

fn start_option_count(lifecycle: &LifecycleState) -> usize {
    start_action_visuals(start_has_load(lifecycle)).len()
}

fn start_has_load(_lifecycle: &LifecycleState) -> bool {
    load_screen_available()
}

fn start_developer_tools_index(lifecycle: &LifecycleState) -> usize {
    if start_has_load(lifecycle) {
        2
    } else {
        1
    }
}

fn start_options_index(lifecycle: &LifecycleState) -> usize {
    start_developer_tools_index(lifecycle) + 1
}

impl LifecycleState {
    fn effective_world_name(&self) -> &str {
        if self.world_name.trim().is_empty() {
            "The Ashen Crown"
        } else {
            self.world_name.trim()
        }
    }

    fn effective_character_name(&self) -> &str {
        if self.character_name.trim().is_empty() {
            "Elias"
        } else {
            self.character_name.trim()
        }
    }

    fn effective_character_title(&self) -> &str {
        if self.character_title.trim().is_empty() {
            "The Oathbound"
        } else {
            self.character_title.trim()
        }
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn refresh_save_catalog(&mut self) {
        self.save_files = available_save_files();
        self.selected = self.selected.min(save_back_action_index(self));
        self.dirty = true;
    }

    fn refresh_saves(&mut self) {
        self.refresh_save_catalog();
        self.selected = 0;
    }

    pub(crate) fn start_new_game(&mut self, navigation: &mut NavigationState) {
        self.phase = LifecyclePhase::CreateCharacter;
        self.selected = 0;
        self.creation_tab = 0;
        self.appearance_slots =
            creation_appearance_slots(crate::content::load_campaign_content().character_parts);
        self.selected_appearance_slot = 0;
        self.message = None;
        self.pending_state = None;
        navigation.return_screen = None;
        navigation.current_screen = Some(ScreenId::Lifecycle);
        navigation.selected = 0;
        self.dirty = true;
    }

    pub(crate) fn start_load_game(&mut self, navigation: &mut NavigationState) -> bool {
        self.start_load_game_with_saves(navigation, available_save_files())
    }

    fn start_load_game_with_saves(
        &mut self,
        navigation: &mut NavigationState,
        save_files: Vec<SaveEntry>,
    ) -> bool {
        self.save_files = save_files;
        self.phase = LifecyclePhase::Load;
        self.selected = 0;
        self.pending_delete_save = None;
        self.message = None;
        navigation.return_screen = None;
        navigation.current_screen = Some(ScreenId::Lifecycle);
        navigation.selected = 0;
        self.dirty = true;
        true
    }

    pub(crate) fn start_quit_confirmation(
        &mut self,
        navigation: &mut NavigationState,
        return_screen: Option<ScreenId>,
    ) {
        self.phase = LifecyclePhase::QuitConfirm;
        self.selected = 1;
        self.message = None;
        self.quit_variant = next_quit_variant();
        navigation.return_screen = return_screen;
        navigation.current_screen = Some(ScreenId::Lifecycle);
        navigation.selected = 1;
        self.dirty = true;
    }

    pub(crate) fn cancel_quit_confirmation(&mut self, navigation: &mut NavigationState) {
        let return_screen = navigation.return_screen.take();
        if matches!(return_screen, Some(ScreenId::SpatialExploration)) && self.session.is_some() {
            self.phase = LifecyclePhase::Complete;
            self.selected = 0;
            self.message = None;
            navigation.current_screen = return_screen;
            navigation.selected = 0;
            self.dirty = false;
        } else {
            self.phase = LifecyclePhase::Start;
            self.selected = 0;
            self.message = None;
            navigation.current_screen = Some(ScreenId::Lifecycle);
            navigation.selected = 0;
            self.dirty = true;
        }
    }

    fn create_character(&mut self) {
        let world_name = self.effective_world_name();
        let character_name = self.effective_character_name();
        let title = self.effective_character_title();
        let mut state = create_new_state(
            world_name,
            WorldMode::New,
            character_name.to_string(),
            title.to_string(),
        );
        apply_selected_character_appearance(self, &mut state);
        crate::game::world::bootstrap_campaign_content(&mut state);
        let save_path = character_save_path(&GamePaths::get().saves_dir, character_name);
        self.session = Some(GameSession { state, save_path });
        self.pending_state = None;
        self.phase = LifecyclePhase::Complete;
        self.selected = 0;
        self.message = None;
        self.dirty = true;
    }

    fn finish_loading(&mut self) {
        if let Some((mut state, save_path)) = self.pending_state.take() {
            crate::game::world::bootstrap_campaign_content(&mut state);
            if state.character.alive {
                self.session = Some(GameSession { state, save_path });
                self.phase = LifecyclePhase::Complete;
            } else {
                self.session = Some(GameSession { state, save_path });
                self.phase = LifecyclePhase::Death;
            }
            self.selected = 0;
            self.dirty = true;
        }
    }

    fn inherit_character(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let name = if self.character_name.trim().is_empty() {
            "Heir"
        } else {
            self.character_name.trim()
        };
        let title = self.effective_character_title();
        let state = create_inherited_state(&session.state, name.to_string(), title.to_string());
        let save_path = character_save_path(&GamePaths::get().saves_dir, name);
        self.session = Some(GameSession { state, save_path });
        self.phase = LifecyclePhase::Complete;
        self.selected = 0;
        self.message = None;
        self.dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_if_dirty(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut portrait_images: ResMut<PortraitImageCache>,
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    roots: Query<Entity, With<BevyScreenRoot>>,
    creation_screens: Query<(), With<LifecycleCreationScreen>>,
    creation_content: Query<Entity, With<LifecycleCreationContent>>,
    load_content: Query<&LoadScreenContent>,
    save_rows: Query<(Entity, &LoadSaveRow)>,
    empty_states: Query<(), With<LoadEmptyState>>,
    confirmation_dialogs: Query<Entity, With<bevy_presentation::UiConfirmationDialog>>,
    children: Query<&Children>,
    tab_buttons: Query<(Entity, &bevy_presentation::UiTabButton)>,
) {
    if !lifecycle.dirty {
        return;
    }
    // The lifecycle state can change while another dedicated screen (such as
    // Options) is active. In that case, do not rebuild the lifecycle screen or
    // overwrite the destination selected by the input handler. The initial
    // None state is still accepted so Startup can render the start screen.
    if !should_render_lifecycle(navigation.current_screen) {
        return;
    }

    if lifecycle.phase == LifecyclePhase::Load {
        if let Some(hosts) = load_content.iter().next() {
            render_load_content(
                &mut commands,
                *hosts,
                &lifecycle,
                &children,
                &save_rows,
                &empty_states,
                &confirmation_dialogs,
            );
            navigation.current_screen = Some(ScreenId::Lifecycle);
            navigation.selected = lifecycle.selected;
            lifecycle.dirty = false;
            return;
        }
    }

    if lifecycle.phase == LifecyclePhase::CreateCharacter && !creation_screens.is_empty() {
        if let Some(content) = creation_content.iter().next() {
            bevy_presentation::clear_tab_content(&mut commands, content, &children);
            render_creation_content(
                &mut commands,
                content,
                &lifecycle,
                &mut images,
                &mut portrait_images,
            );
            bevy_presentation::update_tab_strip_selection(
                &mut commands,
                &tab_buttons,
                lifecycle.creation_tab,
            );
            navigation.current_screen = Some(ScreenId::Lifecycle);
            navigation.selected = lifecycle.selected;
            lifecycle.dirty = false;
            return;
        }
    }

    for root in &roots {
        commands.entity(root).despawn();
    }
    render(&mut commands, &lifecycle, &mut images, &mut portrait_images);
    navigation.current_screen = Some(ScreenId::Lifecycle);
    navigation.selected = lifecycle.selected;
    lifecycle.dirty = false;
}

fn should_render_lifecycle(current_screen: Option<ScreenId>) -> bool {
    current_screen.is_none() || current_screen == Some(ScreenId::Lifecycle)
}

fn display_version_label() -> String {
    format_display_version(
        env!("CARGO_PKG_VERSION"),
        option_env!("EVER_UNFOLDING_SAGA_VERSION_SUFFIX"),
    )
}

fn format_display_version(package_version: &str, suffix: Option<&str>) -> String {
    let suffix = suffix.map(str::trim).filter(|suffix| !suffix.is_empty());
    match suffix {
        Some(suffix) if suffix.starts_with('-') => format!("v{package_version}{suffix}"),
        Some(suffix) => format!("v{package_version}-{suffix}"),
        None => format!("v{package_version}"),
    }
}

fn render(
    commands: &mut Commands,
    lifecycle: &LifecycleState,
    images: &mut Assets<Image>,
    portrait_images: &mut PortraitImageCache,
) {
    let root = if lifecycle.phase == LifecyclePhase::Start {
        bevy_presentation::spawn_screen_with_right_detail(
            commands,
            "THE EVER-UNFOLDING SAGA",
            display_version_label(),
        )
    } else {
        bevy_presentation::spawn_screen(commands, "THE EVER-UNFOLDING SAGA")
    };
    let panel = if lifecycle.phase == LifecyclePhase::CreateCharacter {
        commands.entity(root).insert(LifecycleCreationScreen);
        let panel = bevy_presentation::spawn_fixed_panel(commands, root);
        commands.entity(panel).insert((
            bevy_presentation::UiSurface,
            BorderColor::all(bevy_presentation::THEME_BORDER),
            BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
        ));
        panel
    } else {
        let panel = bevy_presentation::spawn_panel(commands, root);
        let style = match lifecycle.phase {
            LifecyclePhase::Start => bevy_presentation::GothicCompactPanelStyle::Ornate,
            LifecyclePhase::Load => bevy_presentation::GothicCompactPanelStyle::Standard,
            LifecyclePhase::QuitConfirm => bevy_presentation::GothicCompactPanelStyle::Subdued,
            LifecyclePhase::Death => bevy_presentation::GothicCompactPanelStyle::Accented,
            LifecyclePhase::Complete => bevy_presentation::GothicCompactPanelStyle::Ornate,
            LifecyclePhase::CreateCharacter => unreachable!("creation uses its fixed stone frame"),
        };
        bevy_presentation::apply_gothic_compact_panel(commands, panel, style);
        panel
    };

    match lifecycle.phase {
        LifecyclePhase::Start => render_start(commands, panel, lifecycle),
        LifecyclePhase::Load => render_load(commands, root, panel, lifecycle),
        LifecyclePhase::CreateCharacter => {
            render_creation(commands, panel, lifecycle, images, portrait_images)
        }
        LifecyclePhase::QuitConfirm => render_quit(commands, panel, lifecycle),
        LifecyclePhase::Death => render_death(commands, panel, lifecycle),
        LifecyclePhase::Complete => render_complete(commands, panel, lifecycle),
    }
}

const BEGIN_LIFE_ICON: &str = "new-game";

const START_ACTIONS_WITH_LOAD: &[(&str, &str)] = &[
    ("new-game", "New Game"),
    ("load-game", "Load Game"),
    ("menu", "Developer Tools"),
    ("options", "Options"),
    ("quit", "Quit"),
];

const START_ACTIONS_WITHOUT_LOAD: &[(&str, &str)] = &[
    ("new-game", "New Game"),
    ("menu", "Developer Tools"),
    ("options", "Options"),
    ("quit", "Quit"),
];

fn start_action_visuals(has_load: bool) -> &'static [(&'static str, &'static str)] {
    if has_load {
        START_ACTIONS_WITH_LOAD
    } else {
        START_ACTIONS_WITHOUT_LOAD
    }
}

fn render_start(commands: &mut Commands, panel: Entity, lifecycle: &LifecycleState) {
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        "The road is quiet. Something is listening.",
    );
    if let Some(message) = &lifecycle.message {
        bevy_presentation::spawn_muted_label(commands, panel, message);
    }
    bevy_presentation::spawn_gothic_divider(
        commands,
        panel,
        bevy_presentation::GothicDividerStyle::Ornate,
    );

    let actions = start_action_visuals(start_has_load(lifecycle));
    for (index, (icon, label)) in actions.iter().enumerate() {
        let button = bevy_presentation::spawn_action_button_with_min_width(
            commands,
            panel,
            index,
            *icon,
            *label,
            bevy_presentation::UI_START_MENU_ACTION_MIN_WIDTH_PX,
        );
        if lifecycle.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn load_rows_host_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: bevy_presentation::responsive_vmin(1.389),
        ..default()
    }
}

fn load_auxiliary_host_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(4),
        flex_shrink: 0.0,
        ..default()
    }
}

fn update_load_row_button(commands: &mut Commands, button: Entity, index: usize, selected: bool) {
    commands
        .entity(button)
        .insert(bevy_presentation::ChoiceButton { index });
    if selected {
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
    } else {
        commands
            .entity(button)
            .remove::<bevy_presentation::UiSelected>();
    }
}

fn spawn_load_save_row(
    commands: &mut Commands,
    rows_host: Entity,
    index: usize,
    save: &SaveEntry,
    selected: usize,
) -> Entity {
    let row = bevy_presentation::spawn_option_row(commands, rows_host);
    let title = bevy_presentation::spawn_label(commands, row.label, save_title(save));
    let detail = bevy_presentation::spawn_muted_label(commands, row.label, save_detail(save));
    let (load_button, load_label) = bevy_presentation::spawn_compact_action_button_with_text(
        commands,
        row.controls,
        save_load_action_index(index),
        "Load",
    );
    let (export_button, export_label) = bevy_presentation::spawn_compact_action_button_with_text(
        commands,
        row.controls,
        save_export_action_index(index),
        "Export",
    );
    let (delete_button, delete_label) = bevy_presentation::spawn_danger_action_button_with_text(
        commands,
        row.controls,
        save_delete_action_index(index),
        "Delete",
    );
    update_load_row_button(
        commands,
        load_button,
        save_load_action_index(index),
        selected == save_load_action_index(index),
    );
    update_load_row_button(
        commands,
        export_button,
        save_export_action_index(index),
        selected == save_export_action_index(index),
    );
    update_load_row_button(
        commands,
        delete_button,
        save_delete_action_index(index),
        selected == save_delete_action_index(index),
    );
    commands.entity(row.row).insert(LoadSaveRow {
        key: save.path.clone(),
        title,
        detail,
        load_button,
        load_label,
        export_button,
        export_label,
        delete_button,
        delete_label,
    });
    row.row
}

fn reconcile_load_save_rows(
    commands: &mut Commands,
    rows_host: Entity,
    lifecycle: &LifecycleState,
    children: &Query<&Children>,
    existing_rows: &Query<(Entity, &LoadSaveRow)>,
    empty_states: &Query<(), With<LoadEmptyState>>,
) {
    let mut existing = HashMap::new();
    let mut empty_state = None;
    if let Ok(current_children) = children.get(rows_host) {
        for child in current_children.iter() {
            if let Ok((entity, row)) = existing_rows.get(child) {
                existing.insert(row.key.clone(), (entity, row));
            } else if empty_states.get(child).is_ok() {
                empty_state = Some(child);
            }
        }
    }

    let mut ordered = Vec::with_capacity(lifecycle.save_files.len().saturating_add(1));
    for (index, save) in lifecycle.save_files.iter().enumerate() {
        let key = save.path.clone();
        let title = save_title(save);
        let detail = save_detail(save);
        let entity = if let Some((entity, row)) = existing.remove(&key) {
            commands.entity(row.title).insert(Text::new(title));
            commands.entity(row.detail).insert(Text::new(detail));
            commands.entity(row.load_label).insert(Text::new("Load"));
            commands
                .entity(row.export_label)
                .insert(Text::new("Export"));
            commands
                .entity(row.delete_label)
                .insert(Text::new("Delete"));
            update_load_row_button(
                commands,
                row.load_button,
                save_load_action_index(index),
                lifecycle.selected == save_load_action_index(index),
            );
            update_load_row_button(
                commands,
                row.export_button,
                save_export_action_index(index),
                lifecycle.selected == save_export_action_index(index),
            );
            update_load_row_button(
                commands,
                row.delete_button,
                save_delete_action_index(index),
                lifecycle.selected == save_delete_action_index(index),
            );
            entity
        } else {
            spawn_load_save_row(commands, rows_host, index, save, lifecycle.selected)
        };
        ordered.push(entity);
    }

    for (_, (entity, _)) in existing {
        commands.entity(entity).despawn();
    }

    if lifecycle.save_files.is_empty() {
        let entity = empty_state.unwrap_or_else(|| {
            let label =
                bevy_presentation::spawn_muted_label(commands, rows_host, "No saves found.");
            commands.entity(label).insert(LoadEmptyState);
            label
        });
        commands.entity(entity).insert(Text::new("No saves found."));
        ordered.push(entity);
    } else if let Some(entity) = empty_state {
        commands.entity(entity).despawn();
    }
    commands.entity(rows_host).replace_children(&ordered);
}

fn render_load_footer(commands: &mut Commands, footer: Entity, lifecycle: &LifecycleState) {
    let import_index = save_import_action_index(lifecycle);
    let import = bevy_presentation::spawn_compact_action_button(
        commands,
        footer,
        import_index,
        "Import save",
    );
    update_load_row_button(
        commands,
        import,
        import_index,
        lifecycle.selected == import_index,
    );

    let back_index = save_back_action_index(lifecycle);
    let back = bevy_presentation::spawn_compact_action_button(commands, footer, back_index, "Back");
    update_load_row_button(commands, back, back_index, lifecycle.selected == back_index);
}

fn render_load_message(commands: &mut Commands, messages: Entity, lifecycle: &LifecycleState) {
    if let Some(message) = &lifecycle.message {
        bevy_presentation::spawn_context_message(commands, messages, message);
    }
}

fn render_load_confirmation(commands: &mut Commands, root: Entity, lifecycle: &LifecycleState) {
    let Some(path) = lifecycle.pending_delete_save.as_ref() else {
        return;
    };
    let title = lifecycle
        .save_files
        .iter()
        .find(|save| &save.path == path)
        .map(save_title)
        .unwrap_or_else(|| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string())
        });
    let (confirm, cancel) = delete_dialog_action_indices(lifecycle);
    bevy_presentation::spawn_confirmation_dialog(
        commands,
        root,
        bevy_presentation::ConfirmationDialogSpec {
            title: "DELETE SAVE?",
            message: &format!("Permanently delete {title}? This cannot be undone."),
            confirm_index: confirm,
            cancel_index: cancel,
            confirm_label: "Delete permanently",
            cancel_label: "Cancel",
        },
    );
}

fn render_load_content(
    commands: &mut Commands,
    hosts: LoadScreenContent,
    lifecycle: &LifecycleState,
    children: &Query<&Children>,
    save_rows: &Query<(Entity, &LoadSaveRow)>,
    empty_states: &Query<(), With<LoadEmptyState>>,
    confirmation_dialogs: &Query<Entity, With<bevy_presentation::UiConfirmationDialog>>,
) {
    reconcile_load_save_rows(
        commands,
        hosts.rows,
        lifecycle,
        children,
        save_rows,
        empty_states,
    );
    bevy_presentation::clear_content_host(commands, hosts.messages, children);
    bevy_presentation::clear_content_host(commands, hosts.footer, children);
    render_load_message(commands, hosts.messages, lifecycle);
    render_load_footer(commands, hosts.footer, lifecycle);

    let existing_dialogs = children
        .get(hosts.root)
        .map(|root_children| {
            root_children
                .iter()
                .filter(|entity| confirmation_dialogs.get(*entity).is_ok())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if lifecycle.pending_delete_save.is_some() {
        if existing_dialogs.is_empty() {
            render_load_confirmation(commands, hosts.root, lifecycle);
        }
    } else {
        for dialog in existing_dialogs {
            commands.entity(dialog).despawn();
        }
    }
}

fn render_load(commands: &mut Commands, root: Entity, panel: Entity, lifecycle: &LifecycleState) {
    let list = bevy_presentation::spawn_scrollable_list(commands, panel);
    bevy_presentation::spawn_label(commands, list, "SAVES");
    bevy_presentation::spawn_gothic_divider(
        commands,
        list,
        bevy_presentation::GothicDividerStyle::Plain,
    );
    bevy_presentation::spawn_muted_label(
        commands,
        list,
        "Choose a life to continue. Imports never overwrite existing saves.",
    );

    let rows = commands.spawn(load_rows_host_node()).id();
    commands.entity(list).add_child(rows);
    let messages = commands.spawn(load_auxiliary_host_node()).id();
    commands.entity(panel).add_child(messages);
    let footer = bevy_presentation::spawn_option_footer(commands, panel);
    commands.entity(root).insert(LoadScreenContent {
        root,
        rows,
        messages,
        footer,
    });

    if lifecycle.save_files.is_empty() {
        let empty = bevy_presentation::spawn_muted_label(commands, rows, "No saves found.");
        commands.entity(empty).insert(LoadEmptyState);
    } else {
        for (index, save) in lifecycle.save_files.iter().enumerate() {
            spawn_load_save_row(commands, rows, index, save, lifecycle.selected);
        }
    }
    render_load_message(commands, messages, lifecycle);
    render_load_footer(commands, footer, lifecycle);
    render_load_confirmation(commands, root, lifecycle);
}

fn render_creation(
    commands: &mut Commands,
    panel: Entity,
    lifecycle: &LifecycleState,
    images: &mut Assets<Image>,
    portrait_images: &mut PortraitImageCache,
) {
    bevy_presentation::spawn_tab_strip(
        commands,
        panel,
        &["World", "Character", "Appearance", "Start"],
        lifecycle.creation_tab,
    );
    let tab_content = bevy_presentation::spawn_tab_content(commands, panel);
    commands
        .entity(tab_content)
        .insert(LifecycleCreationContent);
    render_creation_content(commands, tab_content, lifecycle, images, portrait_images);
}

fn render_creation_content(
    commands: &mut Commands,
    tab_content: Entity,
    lifecycle: &LifecycleState,
    images: &mut Assets<Image>,
    portrait_images: &mut PortraitImageCache,
) {
    let content = bevy_presentation::spawn_scrollable_list(commands, tab_content);
    match lifecycle.creation_tab {
        0 => {
            bevy_presentation::spawn_muted_label(
                commands,
                content,
                "Name the world in which this story will unfold.",
            );
            bevy_presentation::spawn_text_input_field(
                commands,
                content,
                0,
                "World name",
                &lifecycle.world_name,
                lifecycle.selected == 0,
            );
        }
        1 => {
            bevy_presentation::spawn_muted_label(
                commands,
                content,
                "Give your traveller a name and an initial title.",
            );
            bevy_presentation::spawn_text_input_field(
                commands,
                content,
                1,
                "Character name",
                &lifecycle.character_name,
                lifecycle.selected == 1,
            );
            bevy_presentation::spawn_text_input_field(
                commands,
                content,
                2,
                "Title",
                &lifecycle.character_title,
                lifecycle.selected == 2,
            );
        }
        2 => {
            bevy_presentation::spawn_muted_label(
                commands,
                content,
                "Choose the portrait and spatial appearance layers that define your traveller. Arms and legs are spatial-only placeholders and do not alter dialogue portraits; NPC portraits remain independently generated.",
            );
            let preview = commands
                .spawn(Node {
                    width: percent(100),
                    height: px(270),
                    min_height: px(240),
                    min_width: px(0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_shrink: 0.0,
                    ..default()
                })
                .id();
            commands.entity(content).add_child(preview);
            let portrait = creation_appearance_portrait(lifecycle);
            let character_name = format!(
                "{} the {}",
                lifecycle.effective_character_name(),
                lifecycle.effective_character_title()
            );
            let slot_controls = lifecycle
                .appearance_slots
                .iter()
                .enumerate()
                .map(|(index, slot)| PortraitSlotControl {
                    name: slot.name.clone(),
                    selected_part: slot.selected_part,
                    choice_count: crate::character_appearance::appearance_slot_choice_count(
                        &slot.name,
                        slot.parts.len(),
                    ),
                    previous_index: 3 + index * 2,
                    next_index: 4 + index * 2,
                })
                .collect::<Vec<_>>();
            bevy_interactions::render_character_appearance_viewer(
                commands,
                preview,
                &character_name,
                Some("PLAYER CHARACTER"),
                &portrait,
                &slot_controls,
                lifecycle.selected,
                Some("No compatible portrait parts are available."),
                images,
                portrait_images,
            );
        }
        3 => {
            bevy_presentation::spawn_label(commands, content, "WORLD");
            bevy_presentation::spawn_label(commands, content, lifecycle.effective_world_name());
            bevy_presentation::spawn_label(commands, content, "CHARACTER");
            bevy_presentation::spawn_label(commands, content, lifecycle.effective_character_name());
            bevy_presentation::spawn_muted_label(
                commands,
                content,
                format!("Title: {}", lifecycle.effective_character_title()),
            );
            bevy_presentation::spawn_label(commands, content, "APPEARANCE");
            bevy_presentation::spawn_muted_label(
                commands,
                content,
                format!(
                    "{} portrait layers selected.",
                    selected_appearance_part_ids(lifecycle).len()
                ),
            );
            bevy_presentation::spawn_label(commands, content, "BACKGROUND");
            bevy_presentation::spawn_muted_label(commands, content, "Not available yet.");
            bevy_presentation::spawn_muted_label(
                commands,
                content,
                "Data-driven character backgrounds and their starting circumstances are planned for a later character-creation update.",
            );

            let footer = bevy_presentation::spawn_option_footer(commands, tab_content);
            let button = bevy_presentation::spawn_action_button(
                commands,
                footer,
                7,
                BEGIN_LIFE_ICON,
                "Begin Life",
            );
            if lifecycle.selected == 7 {
                commands
                    .entity(button)
                    .insert(bevy_presentation::UiSelected);
            }
        }
        _ => {}
    }
}

#[derive(Debug, Clone, Copy)]
struct QuitVariant {
    question: &'static str,
    leave: &'static str,
    stay: &'static str,
    art: &'static str,
}

const QUIT_VARIANTS: [QuitVariant; 16] = [
    QuitVariant {
        question: "You can still hear your name after the room goes quiet.",
        leave: "Let it call.",
        stay: "Answer it.",
        art: r#"             .-.
            /   \
           |  () |
           |  /  |
            \\___/
              )
            (  (
             \\__)
"#,
    },
    QuitVariant {
        question: "The fire is dying. There are still pages left unread.",
        leave: "Close the book.",
        stay: "Turn the page.",
        art: r#"          /\
         /  \
        / /\ \
       / /  \ \
      /_/____\_\
        ||  ||
        ||  ||
        ||  ||
       _||__||_
"#,
    },
    QuitVariant {
        question: "Night has swallowed the road. Your footprints will not outlast it.",
        leave: "Let them fade.",
        stay: "Leave one more behind.",
        art: r#"       _..._       _..._
     .-'     '-. .-'     '-'.
    /           V           \
   /      _           _      \
   |     (_)         (_)     |
   |          .---.          |
    \        /     \        /
     '-._____'-----'_____.-'
"#,
    },
    QuitVariant {
        question: "The last ember is black. Beside it, the stone keeps its silence.",
        leave: "Let the silence stand.",
        stay: "Break the silence.",
        art: r#"            .
           / \
          /   \
         /_____\
         |     |
         | RIP |
         |     |
         |_____|
"#,
    },
    QuitVariant {
        question: "The gate is shut. Nothing beyond it is asking you to return.",
        leave: "Let it stay shut.",
        stay: "Open it once more.",
        art: r#"        ______________________
       /|                    |\
      / |                    | \
     /  |                    |  \
    /   |                    |   \
   /    |                    |    \
  /_____|____________________|_____\
        |                    |
        |        ____        |
        |       |    |       |
        |       |    |       |
        |_______|____|_______|
"#,
    },
    QuitVariant {
        question: "The flame is gone. You remember how the warmth felt.",
        leave: "Let the memory cool.",
        stay: "Strike one more spark.",
        art: r#"             /\
            /  \
           /____\
          |      |
          |  __  |
          | |  | |
          | |__| |
          |______|
             ||
          ___||___
         |        |
         |  .  .  |
         |________|
"#,
    },
    QuitVariant {
        question: "The road goes on without you. It always knew how.",
        leave: "Let it go without me.",
        stay: "Not without me.",
        art: r#"             /\                 /\
            /  \               /  \
           /    \             /    \
          /      \___________/      \
         /                         \
        /                           \
       /_____________________________\
                    ||
                    ||
                    ||
                    ||
"#,
    },
    QuitVariant {
        question: "The dead have patience. The living are the ones who run out.",
        leave: "Let the dead wait.",
        stay: "I am not finished.",
        art: r#"       _        _        _
      | |      | |      | |
     _| |__   _| |__   _| |__
    /     \  /     \  /     \
   /       \/       \/       \
        |     |     |
        |     |     |
   _____|_____|_____|_____
"#,
    },
    QuitVariant {
        question: "You were certain there was only one heartbeat.",
        leave: "Let the other one fade.",
        stay: "Listen again.",
        art: r#"      _    _      _    _
     / \\__/ \\____/ \\__/ \\         \\/       \\/
          \\______
"#,
    },
    QuitVariant {
        question: "There is still heat in the ashes, but it remembers no one.",
        leave: "Let it forget me.",
        stay: "Give it one more ember.",
        art: r#"             .-.
            (   )
             \ /
              V
          _.-'''-._
        .'         '.
       /   .     .   \
      |    |     |    |
       \   '.___.'   /
        '._       _.'
           '-----'
"#,
    },
    QuitVariant {
        question: "The mirror will not show you leaving.",
        leave: "Leave it behind.",
        stay: "Look again.",
        art: r#"       .-----------.
      /             \\
     |      /\\      |
     |     /  \\     |
     |    /____\\    |
     |               |
      \\             /
       '-----------'
"#,
    },
    QuitVariant {
        question: "The names on the stones are wearing thin.",
        leave: "Let them disappear.",
        stay: "Remember them a little longer.",
        art: r#"       __________   __________   __________
      |          | |          | |          |
      |  ....... | |  ....... | |  ....... |
      |  .....  | |  .....  | |  .....  |
      |__________| |__________| |__________|
"#,
    },
    QuitVariant {
        question: "The night took what it came for. One ember is still breathing.",
        leave: "Let it go quiet.",
        stay: "Keep it alive.",
        art: r#"          .-.
         (   )
          \ /
           |
        ___|___
       /       \
      /         \
     |  .----.  |
     | |      | |
      \ \____/ /
       '------'
"#,
    },
    QuitVariant {
        question: "You hear breathing. It stops when you do.",
        leave: "Keep walking.",
        stay: "Hold your breath.",
        art: r#"        .-""""-.
      .'  .--.  '.
     /   (    )   \\
     |    \\__/    |
      \\          /
       '---..---'
"#,
    },
    QuitVariant {
        question: "The rain washed the blood from the stones. Not the memory.",
        leave: "Let the rain finish the work.",
        stay: "Remember why it was spilled.",
        art: r#"          _________
         /________/|
        |        | |
        |   /\   | |
        |  /  \  | |
        | /____\ | /
        |________|/
           .  .
        .  .  .  .
"#,
    },
    QuitVariant {
        question: "You have been alone for a long time. Something disagrees.",
        leave: "Let it be wrong.",
        stay: "Let it speak.",
        art: r#"        .----.     .----.
       /      \\   /      \\
      |        | |        |
      |        | |        |
       \\______/   \\______/
"#,
    },
];

fn next_quit_variant() -> usize {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos() as usize)
        .unwrap_or(0);
    nanos % QUIT_VARIANTS.len()
}

fn quit_confirmation_visuals(variant: &QuitVariant) -> [(&'static str, &'static str); 2] {
    [("quit", variant.leave), ("resume", variant.stay)]
}

fn render_quit(commands: &mut Commands, panel: Entity, lifecycle: &LifecycleState) {
    let variant = QUIT_VARIANTS
        .get(lifecycle.quit_variant % QUIT_VARIANTS.len())
        .expect("quit variant should exist");
    bevy_presentation::spawn_muted_label(commands, panel, variant.question);
    let art = commands
        .spawn((
            Text::new(variant.art),
            Node {
                width: percent(100),
                min_width: px(0),
                max_width: percent(100),
                flex_shrink: 1.0,
                ..default()
            },
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
            bevy_presentation::TextContent,
            TextFont::from_font_size(bevy_presentation::muted_font_size()),
            TextColor(bevy_presentation::THEME_TEXT),
        ))
        .id();
    commands.entity(panel).add_child(art);
    bevy_presentation::spawn_gothic_divider(
        commands,
        panel,
        bevy_presentation::GothicDividerStyle::Plain,
    );
    for (index, (icon, label)) in quit_confirmation_visuals(variant).into_iter().enumerate() {
        let button = bevy_presentation::spawn_action_button(commands, panel, index, icon, label);
        if lifecycle.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn complete_action_visuals(has_pending_load: bool) -> (&'static str, &'static str) {
    if has_pending_load {
        ("explore", "Continue")
    } else {
        ("quit", "Quit")
    }
}

fn render_complete(commands: &mut Commands, panel: Entity, lifecycle: &LifecycleState) {
    let Some(session) = lifecycle.session.as_ref() else {
        bevy_presentation::spawn_muted_label(commands, panel, "No active life.");
        let button = bevy_presentation::spawn_action_button(commands, panel, 0, "quit", "Quit");
        if lifecycle.selected == 0 {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
        return;
    };
    bevy_presentation::spawn_label(
        commands,
        panel,
        format!(
            "{} the {} is ready.",
            session.state.character.name, session.state.character.title
        ),
    );
    let has_pending_load = lifecycle.pending_state.is_some();
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        if has_pending_load {
            "Confirm to load this save and continue into spatial exploration."
        } else {
            "The active life is ready to continue in spatial exploration."
        },
    );
    if let Some(message) = &lifecycle.message {
        bevy_presentation::spawn_muted_label(commands, panel, message);
    }
    bevy_presentation::spawn_gothic_divider(
        commands,
        panel,
        bevy_presentation::GothicDividerStyle::Plain,
    );
    let (icon, label) = complete_action_visuals(has_pending_load);
    let button = bevy_presentation::spawn_action_button(commands, panel, 0, icon, label);
    if lifecycle.selected == 0 {
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
    }
}

fn death_action_visuals() -> [(&'static str, &'static str); 3] {
    [
        ("new-game", "Create a new world"),
        ("character", "Inherit this world with a new character"),
        ("quit", "Quit"),
    ]
}

fn render_death(commands: &mut Commands, panel: Entity, lifecycle: &LifecycleState) {
    let Some(session) = lifecycle.session.as_ref() else {
        return;
    };
    let view = build_death_view(&session.state);
    bevy_presentation::spawn_label(commands, panel, view.screen.title);
    if let Some(subtitle) = view.screen.subtitle {
        bevy_presentation::spawn_muted_label(commands, panel, subtitle);
    }
    for line in view.screen.body {
        bevy_presentation::spawn_label(commands, panel, line);
    }
    bevy_presentation::spawn_muted_label(commands, panel, view.memory_note);
    bevy_presentation::spawn_gothic_divider(
        commands,
        panel,
        bevy_presentation::GothicDividerStyle::Ornate,
    );
    for (index, (icon, label)) in death_action_visuals().into_iter().enumerate() {
        let button = bevy_presentation::spawn_action_button(commands, panel, index, icon, label);
        if lifecycle.selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn build_death_view(state: &GameState) -> DeathView {
    let character = crate::presentation::CharacterView {
        name: state.character.name.clone(),
        title: state.character.title.clone(),
        hp: state.character.hp,
        max_hp: state.character.max_hp,
    };
    let location_name = state
        .world
        .location_by_id(state.character.location_id)
        .map(|location| location.name.clone())
        .unwrap_or_else(|| "an unknown place".to_string());
    let deeds = state
        .world
        .history
        .iter()
        .filter(|entry| {
            entry.text.contains(&character.display_name()) && entry.text.contains("completed ")
        })
        .map(|entry| entry.text.clone())
        .take(5)
        .collect::<Vec<_>>();
    let faction_standing = state
        .factions
        .iter()
        .map(|faction| FactionView {
            name: faction.name.clone(),
            reputation: faction.reputation,
            memories: Vec::new(),
        })
        .collect::<Vec<_>>();
    let dropped_items = state
        .corpses
        .last()
        .map(|corpse| {
            corpse
                .inventory
                .iter()
                .map(|item| ItemView {
                    id: item.id,
                    name: item.name.clone(),
                    description: item.description.clone(),
                    equipped: corpse
                        .equipped_items
                        .iter()
                        .any(|equipped| equipped.item_id == item.id),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut body = vec![format!(
        "{} died at {} on turn {}.",
        character.display_name(),
        location_name,
        state.character.turn
    )];
    body.push(String::new());
    body.push("Deeds remembered:".to_string());
    if deeds.is_empty() {
        body.push("  None recorded.".to_string());
    } else {
        body.extend(deeds.iter().map(|deed| format!("  - {deed}")));
    }
    body.push(String::new());
    body.push("Faction standing at death:".to_string());
    if faction_standing.is_empty() {
        body.push("  None recorded.".to_string());
    } else {
        body.extend(
            faction_standing
                .iter()
                .map(|faction| format!("  - {} {:+}", faction.name, faction.reputation)),
        );
    }
    body.push(String::new());
    body.push("What remains on the body:".to_string());
    if dropped_items.is_empty() {
        body.push("  Nothing worth carrying.".to_string());
    } else {
        body.push(format!(
            "  {}",
            dropped_items
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    DeathView {
        screen: ScreenView {
            title: "DEATH".to_string(),
            subtitle: Some("The body is still. The world is not.".to_string()),
            art: None,
            body,
        },
        character,
        location_name,
        turn: state.character.turn,
        deeds,
        faction_standing,
        dropped_items,
        memory_note: "The next life will know none of this as memory. It can only be discovered."
            .to_string(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/bevy_lifecycle.rs"]
mod tests;
