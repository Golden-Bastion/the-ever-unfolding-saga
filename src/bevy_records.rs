//! Bevy presentation and navigation for the Character hub and other non-combat records.
//!
//! Character tabs and their detail flows reuse the existing frontend-neutral view
//! models and authoritative game mutations.

use std::collections::HashMap;

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use crate::bevy_lifecycle::{LifecyclePhase, LifecycleState};
use crate::bevy_presentation::{
    self, BevyScreenRoot, GameplayInputQueue, NavigationState, ScreenId,
};
use crate::game::{actions, character, history_screen, records};
use crate::input::InputEvent;
use crate::presentation::{
    CharacterSheetView, HistoryEntryView, HistoryView, InventoryDetailView, InventoryView,
    QuestLogView, QuestView,
};

const CHARACTER_TAB_LABELS: [&str; 6] = [
    "General",
    "Reputation",
    "Inventory",
    "Quests",
    "Journal",
    "Casebook",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharacterTab {
    General,
    Reputation,
    Inventory,
    Quests,
    Journal,
    Casebook,
}

impl CharacterTab {
    const ALL: [Self; 6] = [
        Self::General,
        Self::Reputation,
        Self::Inventory,
        Self::Quests,
        Self::Journal,
        Self::Casebook,
    ];

    fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    fn index(self) -> usize {
        match self {
            Self::General => 0,
            Self::Reputation => 1,
            Self::Inventory => 2,
            Self::Quests => 3,
            Self::Journal => 4,
            Self::Casebook => 5,
        }
    }

    fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }
}

fn character_tab_back_index(
    tab: CharacterTab,
    inventory_count: usize,
    quest_count: usize,
    chronicle_count: usize,
    deduction_count: usize,
) -> usize {
    match tab {
        CharacterTab::General | CharacterTab::Reputation => 0,
        CharacterTab::Inventory => inventory_count,
        CharacterTab::Quests => quest_count,
        CharacterTab::Journal => chronicle_count + 1,
        CharacterTab::Casebook => deduction_count,
    }
}

fn character_tab_selection_count(
    tab: CharacterTab,
    inventory_count: usize,
    quest_count: usize,
    chronicle_count: usize,
    deduction_count: usize,
) -> usize {
    character_tab_back_index(
        tab,
        inventory_count,
        quest_count,
        chronicle_count,
        deduction_count,
    ) + 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordScreen {
    Character,
    InventoryDetail,
    QuestDetail,
    Meditation,
    MeditationResult,
    ChronicleDetail,
    JournalEntry,
}

#[derive(Component)]
struct CharacterHubScreen;

#[derive(Component, Clone, Copy)]
struct CharacterHubContent {
    list: Entity,
    rows: Option<Entity>,
    footer: Entity,
    tab: CharacterTab,
}

#[derive(Component)]
struct CharacterListRow {
    key: String,
    label: Entity,
}

#[derive(Component)]
struct CharacterEmptyState;

#[derive(Component)]
struct RecordDetailContentHost;

#[derive(Component)]
struct RecordDetailScreen {
    screen: RecordScreen,
    content: Entity,
}

#[derive(Resource)]
pub(crate) struct RecordScreenState {
    screen: RecordScreen,
    active_navigation: Option<ScreenId>,
    character_tab: CharacterTab,
    selected: usize,
    detail_index: usize,
    message: Option<String>,
    meditation_result: Option<crate::presentation::MeditationResultView>,
    journal_draft: String,
    dirty: bool,
}

impl Default for RecordScreenState {
    fn default() -> Self {
        Self {
            screen: RecordScreen::Character,
            active_navigation: None,
            character_tab: CharacterTab::General,
            selected: 0,
            detail_index: 0,
            message: None,
            meditation_result: None,
            journal_draft: String::new(),
            dirty: true,
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<RecordScreenState>().add_systems(
        Update,
        (sync_screen, text_input, record_input, render_if_active).chain(),
    );
}

fn is_record_screen(screen: Option<ScreenId>) -> bool {
    matches!(screen, Some(ScreenId::Character | ScreenId::Meditation))
}

fn sync_screen(
    lifecycle: Res<LifecycleState>,
    navigation: Res<NavigationState>,
    mut records_state: ResMut<RecordScreenState>,
) {
    if lifecycle.phase != LifecyclePhase::Complete || !is_record_screen(navigation.current_screen) {
        records_state.active_navigation = None;
        return;
    }

    let Some(screen) = navigation.current_screen else {
        return;
    };
    if records_state.active_navigation == Some(screen) {
        return;
    }

    records_state.active_navigation = Some(screen);
    records_state.screen = match screen {
        ScreenId::Character => {
            records_state.character_tab = CharacterTab::General;
            RecordScreen::Character
        }
        ScreenId::Meditation => RecordScreen::Meditation,
        _ => return,
    };
    records_state.selected = 0;
    records_state.detail_index = 0;
    records_state.message = None;
    records_state.meditation_result = None;
    records_state.journal_draft.clear();
    records_state.dirty = true;
}

fn text_input(
    mut keyboard: MessageReader<KeyboardInput>,
    navigation: Res<NavigationState>,
    mut records_state: ResMut<RecordScreenState>,
) {
    if !is_record_screen(navigation.current_screen)
        || records_state.screen != RecordScreen::JournalEntry
        || records_state.message.is_some()
    {
        return;
    }

    for event in keyboard.read() {
        if let Some(text) = &event.text {
            if !text.chars().any(char::is_control) {
                records_state.journal_draft.push_str(text);
                records_state.dirty = true;
            }
        }
    }
}

fn record_input(
    mut lifecycle: ResMut<LifecycleState>,
    mut navigation: ResMut<NavigationState>,
    mut records_state: ResMut<RecordScreenState>,
    mut input_queue: ResMut<GameplayInputQueue>,
) {
    if lifecycle.phase != LifecyclePhase::Complete
        || !is_record_screen(navigation.current_screen)
        || input_queue.0.is_empty()
    {
        return;
    }

    let events = std::mem::take(&mut input_queue.0);
    for event in events {
        match event {
            InputEvent::SelectTab(index) if records_state.screen == RecordScreen::Character => {
                if let Some(tab) = CharacterTab::from_index(index) {
                    records_state.character_tab = tab;
                    records_state.selected = 0;
                    records_state.message = None;
                    records_state.dirty = true;
                }
            }
            InputEvent::Tab if records_state.screen == RecordScreen::Character => {
                records_state.character_tab = records_state.character_tab.next();
                records_state.selected = 0;
                records_state.message = None;
                records_state.dirty = true;
            }
            InputEvent::Up => move_selection(&mut records_state, &lifecycle, -1),
            InputEvent::Down => move_selection(&mut records_state, &lifecycle, 1),
            InputEvent::Home => {
                records_state.selected = 0;
            }
            InputEvent::SetSelection(index) => {
                let count = selection_count(&records_state, &lifecycle);
                if count > 0 {
                    records_state.selected = index.min(count - 1);
                }
            }
            InputEvent::End => move_to_end(&mut records_state, &lifecycle),
            InputEvent::PageUp => move_selection(&mut records_state, &lifecycle, -5),
            InputEvent::PageDown => move_selection(&mut records_state, &lifecycle, 5),
            InputEvent::Backspace => {
                if records_state.screen == RecordScreen::JournalEntry
                    && records_state.message.is_none()
                {
                    records_state.journal_draft.pop();
                    records_state.dirty = true;
                }
            }
            InputEvent::Confirm => {
                records_state.selected = navigation.selected;
                activate(&mut lifecycle, &mut navigation, &mut records_state);
            }
            InputEvent::Cancel => cancel(&mut navigation, &mut records_state),
            _ => {}
        }
        navigation.selected = records_state.selected;
    }
}

fn journal_chronicle_entries<'a>(
    history: &'a HistoryView,
    character: &CharacterSheetView,
) -> Vec<(usize, &'a HistoryEntryView)> {
    history
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            !is_personal_note_history_entry(
                &entry.text,
                &character.character.display_name(),
                &character.notes,
            )
        })
        .collect()
}

fn is_personal_note_history_entry(text: &str, character_name: &str, notes: &[String]) -> bool {
    let prefix = format!("{character_name} noted: ");
    text.strip_prefix(&prefix)
        .is_some_and(|note| notes.iter().any(|saved_note| saved_note == note))
}

fn selection_count(records_state: &RecordScreenState, lifecycle: &LifecycleState) -> usize {
    let Some(session) = lifecycle.session.as_ref() else {
        return 1;
    };
    match records_state.screen {
        RecordScreen::Character => {
            let inventory_count = records::build_inventory_view(&session.state).items.len();
            let quest_count = records::build_quest_log_view(&session.state).quests.len();
            let character_view = character::build_character_sheet_view(&session.state);
            let history_view = history_screen::build_view(&session.state);
            let chronicle_count = journal_chronicle_entries(&history_view, &character_view).len();
            character_tab_selection_count(
                records_state.character_tab,
                inventory_count,
                quest_count,
                chronicle_count,
                character_view.available_deductions.len(),
            )
        }
        RecordScreen::InventoryDetail => {
            records::build_inventory_detail_view(&session.state, records_state.detail_index)
                .map(|view| if view.equipment_slot.is_some() { 2 } else { 1 })
                .unwrap_or(1)
        }
        RecordScreen::MeditationResult | RecordScreen::ChronicleDetail => 1,
        RecordScreen::QuestDetail => {
            let view = records::build_quest_view_for(&session.state, records_state.detail_index);
            if view.is_some_and(|view| !view.completed) {
                2
            } else {
                1
            }
        }
        RecordScreen::Meditation => {
            let view = actions::build_meditation_view(&session.state);
            if view.safe_to_meditate {
                view.targets.len() + 1
            } else {
                1
            }
        }
        RecordScreen::JournalEntry => 2,
    }
}

fn move_selection(
    records_state: &mut RecordScreenState,
    lifecycle: &LifecycleState,
    direction: isize,
) {
    let count = selection_count(records_state, lifecycle);
    if count == 0 {
        return;
    }
    records_state.selected =
        (records_state.selected as isize + direction).rem_euclid(count as isize) as usize;
}

fn move_to_end(records_state: &mut RecordScreenState, lifecycle: &LifecycleState) {
    let count = selection_count(records_state, lifecycle);
    if count > 0 {
        records_state.selected = count - 1;
    }
}

fn close_to_return_screen(navigation: &mut NavigationState) {
    navigation.return_to_previous_screen(ScreenId::SpatialExploration);
}

fn return_to_character(records_state: &mut RecordScreenState, tab: CharacterTab) {
    records_state.screen = RecordScreen::Character;
    records_state.character_tab = tab;
    records_state.selected = records_state.detail_index;
    records_state.message = None;
    records_state.dirty = true;
}

fn activate(
    lifecycle: &mut LifecycleState,
    navigation: &mut NavigationState,
    records_state: &mut RecordScreenState,
) {
    let mut lifecycle_changed = false;
    {
        let Some(session) = lifecycle.session.as_mut() else {
            return;
        };

        match records_state.screen {
            RecordScreen::Character => match records_state.character_tab {
                CharacterTab::General | CharacterTab::Reputation => {
                    close_to_return_screen(navigation);
                }
                CharacterTab::Inventory => {
                    let view = records::build_inventory_view(&session.state);
                    if records_state.selected < view.items.len() {
                        records_state.detail_index = records_state.selected;
                        records_state.screen = RecordScreen::InventoryDetail;
                        records_state.selected = 0;
                        records_state.dirty = true;
                    } else {
                        close_to_return_screen(navigation);
                    }
                }
                CharacterTab::Quests => {
                    let view = records::build_quest_log_view(&session.state);
                    if records_state.selected < view.quests.len() {
                        records_state.detail_index = records_state.selected;
                        records_state.screen = RecordScreen::QuestDetail;
                        records_state.selected = 0;
                        records_state.dirty = true;
                    } else {
                        close_to_return_screen(navigation);
                    }
                }
                CharacterTab::Journal => {
                    let character_view = character::build_character_sheet_view(&session.state);
                    let history_view = history_screen::build_view(&session.state);
                    let entries = journal_chronicle_entries(&history_view, &character_view);
                    if records_state.selected < entries.len() {
                        records_state.detail_index = records_state.selected;
                        records_state.screen = RecordScreen::ChronicleDetail;
                        records_state.selected = 0;
                        records_state.dirty = true;
                    } else if records_state.selected == entries.len() {
                        records_state.screen = RecordScreen::JournalEntry;
                        records_state.selected = 0;
                        records_state.message = None;
                        records_state.journal_draft.clear();
                        records_state.dirty = true;
                    } else {
                        close_to_return_screen(navigation);
                    }
                }
                CharacterTab::Casebook => {
                    let view = character::build_character_sheet_view(&session.state);
                    if let Some(deduction) = view.available_deductions.get(records_state.selected) {
                        let id = deduction.id.clone();
                        let title = deduction.title.clone();
                        if character::record_deduction(&mut session.state, &id) {
                            lifecycle_changed = true;
                            records_state.message = Some(format!("Recorded conclusion: {title}."));
                        } else {
                            records_state.message =
                                Some("Those findings no longer support that conclusion.".into());
                        }
                        records_state.dirty = true;
                    } else {
                        close_to_return_screen(navigation);
                    }
                }
            },
            RecordScreen::InventoryDetail => {
                if let Some(view) =
                    records::build_inventory_detail_view(&session.state, records_state.detail_index)
                {
                    if records_state.selected == 0 {
                        if view.equipped {
                            if records::unequip_item(&mut session.state, view.item.id) {
                                lifecycle_changed = true;
                                records_state.message =
                                    Some(format!("Unequipped {}.", view.item.name));
                            } else {
                                records_state.message =
                                    Some("That item is no longer equipped.".into());
                            }
                            records_state.dirty = true;
                        } else if view.equipment_slot.is_some() {
                            match records::equip_item(&mut session.state, view.item.id) {
                                Ok(previous) => {
                                    lifecycle_changed = true;
                                    records_state.message = Some(match previous {
                                        Some(previous) => format!(
                                            "Equipped {} in {}; {} was unequipped.",
                                            view.item.name,
                                            view.equipment_slot.as_deref().unwrap_or("its slot"),
                                            previous
                                        ),
                                        None => format!(
                                            "Equipped {} in {}.",
                                            view.item.name,
                                            view.equipment_slot.as_deref().unwrap_or("its slot")
                                        ),
                                    });
                                }
                                Err(error) => records_state.message = Some(error),
                            }
                            records_state.dirty = true;
                        } else {
                            return_to_character(records_state, CharacterTab::Inventory);
                        }
                    } else {
                        return_to_character(records_state, CharacterTab::Inventory);
                    }
                } else {
                    return_to_character(records_state, CharacterTab::Inventory);
                }
            }
            RecordScreen::QuestDetail => {
                let quest_view =
                    records::build_quest_view_for(&session.state, records_state.detail_index);
                if records_state.selected == 0
                    && quest_view.as_ref().is_some_and(|view| !view.completed)
                {
                    let quest_id = quest_view.expect("validated quest view").id;
                    if crate::game::quests::toggle_tracking(&mut session.state, quest_id) {
                        lifecycle_changed = true;
                        records_state.message = Some(
                            if session.state.character.tracked_quest_id == Some(quest_id) {
                                "Quest tracked. Its next destination will be marked on the World Map when it can be resolved.".to_string()
                            } else {
                                "Quest untracked.".to_string()
                            },
                        );
                        records_state.dirty = true;
                    }
                } else {
                    return_to_character(records_state, CharacterTab::Quests);
                }
            }
            RecordScreen::Meditation => {
                let view = actions::build_meditation_view(&session.state);
                if !view.safe_to_meditate || records_state.selected >= view.targets.len() {
                    close_to_return_screen(navigation);
                } else {
                    match actions::meditate_to_target(
                        &mut session.state,
                        &session.save_path,
                        records_state.selected,
                    ) {
                        Ok(result) => {
                            records_state.meditation_result = Some(result);
                            records_state.screen = RecordScreen::MeditationResult;
                            records_state.selected = 0;
                            records_state.message = None;
                            records_state.dirty = true;
                        }
                        Err(err) => {
                            records_state.message = Some(err.to_string());
                            records_state.dirty = true;
                        }
                    }
                }
            }
            RecordScreen::MeditationResult => close_to_return_screen(navigation),
            RecordScreen::ChronicleDetail => {
                return_to_character(records_state, CharacterTab::Journal);
            }
            RecordScreen::JournalEntry => {
                if records_state.message.is_some() {
                    records_state.screen = RecordScreen::Character;
                    records_state.character_tab = CharacterTab::Journal;
                    records_state.selected = 0;
                    records_state.message = None;
                    records_state.journal_draft.clear();
                    records_state.dirty = true;
                    return;
                }
                match records_state.selected {
                    0 => {
                        if records::record_journal_note(
                            &mut session.state,
                            &records_state.journal_draft,
                        ) {
                            records_state.message =
                                Some("The journal entry is recorded.".to_string());
                        } else {
                            records_state.message =
                                Some("Write a note before recording it.".to_string());
                        }
                        records_state.dirty = true;
                    }
                    _ => {
                        records_state.screen = RecordScreen::Character;
                        records_state.character_tab = CharacterTab::Journal;
                        records_state.selected = 0;
                        records_state.journal_draft.clear();
                        records_state.message = None;
                        records_state.dirty = true;
                    }
                }
            }
        }
    }
    if lifecycle_changed {
        lifecycle.mark_dirty();
    }
}

fn cancel(navigation: &mut NavigationState, records_state: &mut RecordScreenState) {
    match records_state.screen {
        RecordScreen::Character | RecordScreen::Meditation | RecordScreen::MeditationResult => {
            close_to_return_screen(navigation);
        }
        RecordScreen::InventoryDetail => {
            return_to_character(records_state, CharacterTab::Inventory);
        }
        RecordScreen::QuestDetail => {
            return_to_character(records_state, CharacterTab::Quests);
        }
        RecordScreen::ChronicleDetail => {
            return_to_character(records_state, CharacterTab::Journal);
        }
        RecordScreen::JournalEntry => {
            records_state.screen = RecordScreen::Character;
            records_state.character_tab = CharacterTab::Journal;
            records_state.selected = 0;
            records_state.message = None;
            records_state.journal_draft.clear();
            records_state.dirty = true;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_if_active(
    mut commands: Commands,
    lifecycle: Res<LifecycleState>,
    navigation: Res<NavigationState>,
    mut records_state: ResMut<RecordScreenState>,
    roots: Query<Entity, With<BevyScreenRoot>>,
    character_screens: Query<(), With<CharacterHubScreen>>,
    character_content: Query<(Entity, &CharacterHubContent)>,
    character_rows: Query<(Entity, &CharacterListRow)>,
    empty_states: Query<(), With<CharacterEmptyState>>,
    detail_screens: Query<(Entity, &RecordDetailScreen)>,
    detail_content_hosts: Query<Entity, With<RecordDetailContentHost>>,
    children: Query<&Children>,
    tab_buttons: Query<(Entity, &bevy_presentation::UiTabButton)>,
) {
    if lifecycle.phase != LifecyclePhase::Complete || !is_record_screen(navigation.current_screen) {
        return;
    }
    if !records_state.dirty {
        return;
    }

    let Some(session) = lifecycle.session.as_ref() else {
        return;
    };
    let character_view = character::build_character_sheet_view(&session.state);

    if records_state.screen == RecordScreen::Character && !character_screens.is_empty() {
        if let Some((content, retained)) = character_content.iter().next() {
            let inventory = records::build_inventory_view(&session.state);
            let quests = records::build_quest_log_view(&session.state);
            let history = history_screen::build_view(&session.state);
            let mut hosts = *retained;
            let tab_changed = hosts.tab != records_state.character_tab;
            let previous_uses_keyed_rows =
                matches!(hosts.tab, CharacterTab::Inventory | CharacterTab::Quests);
            let next_uses_keyed_rows = matches!(
                records_state.character_tab,
                CharacterTab::Inventory | CharacterTab::Quests
            );
            if tab_changed {
                commands
                    .entity(hosts.list)
                    .insert(bevy::ui::ScrollPosition::default());
            }
            if !previous_uses_keyed_rows || !next_uses_keyed_rows {
                bevy_presentation::clear_content_host(&mut commands, hosts.list, &children);
                hosts.rows = None;
            }
            bevy_presentation::clear_content_host(&mut commands, hosts.footer, &children);
            hosts.tab = records_state.character_tab;
            render_character_hub_content(
                &mut commands,
                &mut hosts,
                &character_view,
                &inventory,
                &quests,
                &history,
                records_state.selected,
                &children,
                &character_rows,
                &empty_states,
            );
            commands.entity(content).insert(hosts);
            bevy_presentation::update_tab_strip_selection(
                &mut commands,
                &tab_buttons,
                records_state.character_tab.index(),
            );
            records_state.dirty = false;
            return;
        }
    }

    if records_state.screen != RecordScreen::Character {
        let retained_content = detail_screens.iter().find_map(|(_, detail)| {
            (detail.screen == records_state.screen
                && detail_content_hosts.get(detail.content).is_ok())
            .then_some(detail.content)
        });
        if let Some(content) = retained_content {
            bevy_presentation::clear_content_host(&mut commands, content, &children);
            render_record_detail_content(
                &mut commands,
                content,
                records_state.screen,
                &session.state,
                &character_view,
                &records_state,
            );
            records_state.dirty = false;
            return;
        }
    }

    for root in &roots {
        commands.entity(root).despawn();
    }

    match records_state.screen {
        RecordScreen::Character => render_character_hub(
            &mut commands,
            &character_view,
            &records::build_inventory_view(&session.state),
            &records::build_quest_log_view(&session.state),
            &history_screen::build_view(&session.state),
            records_state.character_tab,
            records_state.selected,
            &children,
            &character_rows,
            &empty_states,
        ),
        screen => {
            let (_, content) = spawn_record_detail_shell(&mut commands, screen);
            render_record_detail_content(
                &mut commands,
                content,
                screen,
                &session.state,
                &character_view,
                &records_state,
            );
        }
    }
    records_state.dirty = false;
}

fn record_detail_title(screen: RecordScreen) -> &'static str {
    match screen {
        RecordScreen::Character => "CHARACTER",
        RecordScreen::InventoryDetail => "INVENTORY | ITEM",
        RecordScreen::QuestDetail => "QUEST | DETAILS",
        RecordScreen::Meditation => "MEDITATION",
        RecordScreen::MeditationResult => "MEDITATION | COMPLETE",
        RecordScreen::ChronicleDetail => "JOURNAL | CHRONICLE",
        RecordScreen::JournalEntry => "WRITE IN JOURNAL",
    }
}

fn spawn_record_detail_shell(commands: &mut Commands, screen: RecordScreen) -> (Entity, Entity) {
    let root = bevy_presentation::spawn_screen(commands, record_detail_title(screen));
    let content = bevy_presentation::spawn_panel(commands, root);
    let style = match screen {
        RecordScreen::Character | RecordScreen::InventoryDetail => {
            bevy_presentation::GothicCompactPanelStyle::Standard
        }
        RecordScreen::QuestDetail | RecordScreen::JournalEntry => {
            bevy_presentation::GothicCompactPanelStyle::Ornate
        }
        RecordScreen::Meditation | RecordScreen::MeditationResult => {
            bevy_presentation::GothicCompactPanelStyle::Accented
        }
        RecordScreen::ChronicleDetail => {
            bevy_presentation::GothicCompactPanelStyle::Subdued
        }
    };
    bevy_presentation::apply_gothic_compact_panel(commands, content, style);
    bevy_presentation::spawn_gothic_divider(
        commands,
        content,
        bevy_presentation::GothicDividerStyle::Plain,
    );
    commands.entity(content).insert(RecordDetailContentHost);
    commands
        .entity(root)
        .insert(RecordDetailScreen { screen, content });
    (root, content)
}

fn render_record_detail_content(
    commands: &mut Commands,
    content: Entity,
    screen: RecordScreen,
    state: &crate::model::GameState,
    character_view: &CharacterSheetView,
    records_state: &RecordScreenState,
) {
    match screen {
        RecordScreen::Character => {}
        RecordScreen::InventoryDetail => render_inventory_detail(
            commands,
            content,
            &records::build_inventory_detail_view(state, records_state.detail_index),
            records_state.selected,
            records_state.message.as_deref(),
        ),
        RecordScreen::QuestDetail => render_quest_detail(
            commands,
            content,
            records::build_quest_view_for(state, records_state.detail_index).as_ref(),
            records_state.selected,
            records_state.message.as_deref(),
        ),
        RecordScreen::Meditation => render_meditation(
            commands,
            content,
            &actions::build_meditation_view(state),
            records_state.selected,
            records_state.message.as_deref(),
        ),
        RecordScreen::MeditationResult => {
            render_meditation_result(commands, content, records_state.meditation_result.as_ref())
        }
        RecordScreen::ChronicleDetail => {
            let history_view = history_screen::build_view(state);
            let entries = journal_chronicle_entries(&history_view, character_view);
            render_chronicle_detail(
                commands,
                content,
                entries
                    .get(records_state.detail_index)
                    .map(|(_, entry)| *entry),
            );
        }
        RecordScreen::JournalEntry => render_journal_entry(
            commands,
            content,
            state,
            &records_state.journal_draft,
            records_state.selected,
            records_state.message.as_deref(),
        ),
    }
}

fn render_header(commands: &mut Commands, parent: Entity, subtitle: impl Into<String>) {
    bevy_presentation::spawn_muted_label(commands, parent, subtitle);
}

#[allow(clippy::too_many_arguments)]
fn render_character_hub(
    commands: &mut Commands,
    character: &CharacterSheetView,
    inventory: &InventoryView,
    quests: &QuestLogView,
    history: &HistoryView,
    tab: CharacterTab,
    selected: usize,
    children: &Query<&Children>,
    character_rows: &Query<(Entity, &CharacterListRow)>,
    empty_states: &Query<(), With<CharacterEmptyState>>,
) {
    let root = bevy_presentation::spawn_screen(commands, "CHARACTER");
    commands.entity(root).insert(CharacterHubScreen);
    let frame = commands
        .spawn(Node {
            width: percent(100),
            min_width: px(0),
            min_height: px(0),
            flex_grow: 1.0,
            flex_shrink: 1.0,
            position_type: PositionType::Relative,
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .id();
    commands.entity(root).add_child(frame);
    let panel = bevy_presentation::spawn_fixed_panel(commands, frame);
    bevy_presentation::spawn_gothic_panel_crown(commands, frame);
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        format!(
            "{} | Level {}",
            character.character.display_name(),
            character.level
        ),
    );
    bevy_presentation::spawn_tab_strip(commands, panel, &CHARACTER_TAB_LABELS, tab.index());
    let content = bevy_presentation::spawn_tab_content(commands, panel);
    let list = bevy_presentation::spawn_scrollable_list(commands, content);
    let footer = bevy_presentation::spawn_option_footer(commands, content);
    let mut hosts = CharacterHubContent {
        list,
        rows: None,
        footer,
        tab,
    };
    render_character_hub_content(
        commands,
        &mut hosts,
        character,
        inventory,
        quests,
        history,
        selected,
        children,
        character_rows,
        empty_states,
    );
    commands.entity(content).insert(hosts);
}

#[allow(clippy::too_many_arguments)]
fn render_character_hub_content(
    commands: &mut Commands,
    hosts: &mut CharacterHubContent,
    character: &CharacterSheetView,
    inventory: &InventoryView,
    quests: &QuestLogView,
    history: &HistoryView,
    selected: usize,
    children: &Query<&Children>,
    character_rows: &Query<(Entity, &CharacterListRow)>,
    empty_states: &Query<(), With<CharacterEmptyState>>,
) {
    match hosts.tab {
        CharacterTab::General => {
            render_character_general_tab(commands, hosts.list, character);
        }
        CharacterTab::Reputation => {
            render_character_reputation_tab(commands, hosts.list, character);
        }
        CharacterTab::Inventory => {
            let rows = *hosts.rows.get_or_insert_with(|| {
                bevy_presentation::spawn_action_button_group(commands, hosts.list)
            });
            render_inventory_tab(
                commands,
                rows,
                inventory,
                selected,
                children,
                character_rows,
                empty_states,
            );
        }
        CharacterTab::Quests => {
            let rows = *hosts.rows.get_or_insert_with(|| {
                bevy_presentation::spawn_action_button_group(commands, hosts.list)
            });
            render_quests_tab(
                commands,
                rows,
                quests,
                selected,
                children,
                character_rows,
                empty_states,
            );
        }
        CharacterTab::Journal => {
            render_journal_tab(commands, hosts.list, character, history, selected);
        }
        CharacterTab::Casebook => {
            render_casebook_tab(commands, hosts.list, character, selected);
        }
    }

    let back_index = character_tab_back_index(
        hosts.tab,
        inventory.items.len(),
        quests.quests.len(),
        journal_chronicle_entries(history, character).len(),
        character.available_deductions.len(),
    );
    let back =
        bevy_presentation::spawn_action_button(commands, hosts.footer, back_index, "back", "Back");
    if selected == back_index {
        commands.entity(back).insert(bevy_presentation::UiSelected);
    }
}

fn render_character_general_tab(
    commands: &mut Commands,
    parent: Entity,
    view: &CharacterSheetView,
) {
    bevy_presentation::spawn_label(
        commands,
        parent,
        format!(
            "Health: {}/{} | Experience: {}/{}",
            view.character.hp, view.character.max_hp, view.experience, view.next_level_experience
        ),
    );
    bevy_presentation::spawn_label(
        commands,
        parent,
        format!(
            "Might {} (effective {}) | Insight {} (effective {}) | Endurance {} (effective {})",
            view.attributes.might,
            view.attributes.effective_might,
            view.attributes.insight,
            view.attributes.effective_insight,
            view.attributes.endurance,
            view.attributes.effective_endurance,
        ),
    );
    if view.conditions.is_empty() {
        bevy_presentation::spawn_muted_label(commands, parent, "Conditions: none");
    } else {
        bevy_presentation::spawn_label(commands, parent, "Conditions");
        for condition in &view.conditions {
            let effect = match (condition.penalty, condition.bonus) {
                (penalty, bonus) if penalty < 0 && bonus > 0 => {
                    format!(" {:+} penalty, {:+} bonus", penalty, bonus)
                }
                (penalty, _) if penalty < 0 => format!(" {:+} penalty", penalty),
                (_, bonus) if bonus > 0 => format!(" {:+} bonus", bonus),
                _ => String::new(),
            };
            bevy_presentation::spawn_muted_label(
                commands,
                parent,
                format!(
                    "{} | {} portions{}",
                    condition.name, condition.remaining, effect
                ),
            );
        }
    }
}

fn render_character_reputation_tab(
    commands: &mut Commands,
    parent: Entity,
    view: &CharacterSheetView,
) {
    if view.factions.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No faction reputations have been recorded.",
        );
    } else {
        for faction in &view.factions {
            bevy_presentation::spawn_label(
                commands,
                parent,
                format!("{} {:+}", faction.name, faction.reputation),
            );
            for memory in faction.memories.iter().rev() {
                bevy_presentation::spawn_muted_label(commands, parent, format!("  | {memory}"));
            }
        }
    }
}

fn render_inventory_tab(
    commands: &mut Commands,
    parent: Entity,
    view: &InventoryView,
    selected: usize,
    children: &Query<&Children>,
    character_rows: &Query<(Entity, &CharacterListRow)>,
    empty_states: &Query<(), With<CharacterEmptyState>>,
) {
    let rows = view
        .items
        .iter()
        .map(|item| {
            (
                format!("inventory:{}", item.id),
                "item".to_string(),
                if item.equipped {
                    format!("{} [EQUIPPED]", item.name)
                } else {
                    item.name.clone()
                },
            )
        })
        .collect();
    reconcile_character_rows(
        commands,
        parent,
        rows,
        selected,
        "Your pack is empty.",
        children,
        character_rows,
        empty_states,
    );
}

#[allow(clippy::too_many_arguments)]
fn reconcile_character_rows(
    commands: &mut Commands,
    rows_host: Entity,
    desired: Vec<(String, String, String)>,
    selected: usize,
    empty_message: &str,
    children: &Query<&Children>,
    existing_rows: &Query<(Entity, &CharacterListRow)>,
    empty_states: &Query<(), With<CharacterEmptyState>>,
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

    let mut ordered = Vec::with_capacity(desired.len().saturating_add(1));
    for (index, (key, icon, label)) in desired.into_iter().enumerate() {
        let button = if let Some((entity, row)) = existing.remove(&key) {
            commands.entity(row.label).insert(Text::new(label));
            update_character_row_button(commands, entity, index, selected == index);
            entity
        } else {
            let (button, label_entity) = bevy_presentation::spawn_action_button_with_text(
                commands, rows_host, index, icon, label,
            );
            commands.entity(button).insert(CharacterListRow {
                key,
                label: label_entity,
            });
            update_character_row_button(commands, button, index, selected == index);
            button
        };
        ordered.push(button);
    }

    for (_, (entity, _)) in existing {
        commands.entity(entity).despawn();
    }

    if ordered.is_empty() {
        let entity = empty_state.unwrap_or_else(|| {
            let label = bevy_presentation::spawn_muted_label(commands, rows_host, empty_message);
            commands.entity(label).insert(CharacterEmptyState);
            label
        });
        commands.entity(entity).insert(Text::new(empty_message));
        ordered.push(entity);
    } else if let Some(entity) = empty_state {
        commands.entity(entity).despawn();
    }
    commands.entity(rows_host).replace_children(&ordered);
}

fn update_character_row_button(
    commands: &mut Commands,
    button: Entity,
    index: usize,
    selected: bool,
) {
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

fn render_inventory_detail(
    commands: &mut Commands,
    panel: Entity,
    view: &Option<InventoryDetailView>,
    selected: usize,
    message: Option<&str>,
) {
    render_header(commands, panel, "Inspect the selected item.");
    let Some(view) = view else {
        bevy_presentation::spawn_muted_label(commands, panel, "That item is no longer available.");
        let button = bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back");
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
        return;
    };
    bevy_presentation::spawn_label(commands, panel, &view.item.name);
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        format!("Item {} of {}", view.position, view.total),
    );
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        if view.item.description.trim().is_empty() {
            "No description is available.".to_string()
        } else {
            view.item.description.clone()
        },
    );
    if let Some(slot) = view.equipment_slot.as_deref() {
        bevy_presentation::spawn_muted_label(
            commands,
            panel,
            if view.equipped {
                format!("Equipped in {slot}.")
            } else {
                format!("Can be equipped in {slot}.")
            },
        );
        let label = if view.equipped { "Unequip" } else { "Equip" };
        let action = bevy_presentation::spawn_action_button(commands, panel, 0, "equipment", label);
        if selected == 0 {
            commands
                .entity(action)
                .insert(bevy_presentation::UiSelected);
        }
        let back =
            bevy_presentation::spawn_action_button(commands, panel, 1, "back", "Back to inventory");
        if selected == 1 {
            commands.entity(back).insert(bevy_presentation::UiSelected);
        }
    } else {
        let back =
            bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back to inventory");
        commands.entity(back).insert(bevy_presentation::UiSelected);
    }
    if let Some(message) = message {
        bevy_presentation::spawn_muted_label(commands, panel, message);
    }
}

fn render_quests_tab(
    commands: &mut Commands,
    parent: Entity,
    view: &QuestLogView,
    selected: usize,
    children: &Query<&Children>,
    character_rows: &Query<(Entity, &CharacterListRow)>,
    empty_states: &Query<(), With<CharacterEmptyState>>,
) {
    let rows = view
        .quests
        .iter()
        .map(|quest| {
            (
                format!("quest:{}", quest.id),
                "quests".to_string(),
                format!(
                    "{}[{}] {}",
                    if quest.tracked { "[TRACKED] " } else { "" },
                    quest.status,
                    quest.title
                ),
            )
        })
        .collect();
    reconcile_character_rows(
        commands,
        parent,
        rows,
        selected,
        "No quests have been recorded yet.",
        children,
        character_rows,
        empty_states,
    );
}

fn render_casebook_tab(
    commands: &mut Commands,
    parent: Entity,
    character: &CharacterSheetView,
    selected: usize,
) {
    bevy_presentation::spawn_label(commands, parent, "KNOWN EVIDENCE");
    if character.evidence.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No evidence has been understood by this character.",
        );
    } else {
        for evidence in &character.evidence {
            bevy_presentation::spawn_label(commands, parent, &evidence.title);
            if !evidence.description.trim().is_empty() {
                bevy_presentation::spawn_muted_label(commands, parent, &evidence.description);
            }
        }
    }

    bevy_presentation::spawn_label(commands, parent, "AVAILABLE DEDUCTIONS");
    if character.available_deductions.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No supported conclusions are ready to record.",
        );
    } else {
        for (index, deduction) in character.available_deductions.iter().enumerate() {
            let button = bevy_presentation::spawn_action_button(
                commands,
                parent,
                index,
                "deduction",
                format!("Connect the evidence: {}", deduction.title),
            );
            if selected == index {
                commands
                    .entity(button)
                    .insert(bevy_presentation::UiSelected);
            }
            bevy_presentation::spawn_muted_label(commands, parent, &deduction.description);
            if !deduction.supporting_findings.is_empty() {
                bevy_presentation::spawn_muted_label(
                    commands,
                    parent,
                    format!("Based on: {}", deduction.supporting_findings.join(", ")),
                );
            }
        }
    }

    bevy_presentation::spawn_label(commands, parent, "RECORDED CONCLUSIONS");
    if character.known_conclusions.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No conclusions have been recorded by this character.",
        );
    } else {
        for conclusion in &character.known_conclusions {
            bevy_presentation::spawn_label(commands, parent, &conclusion.title);
            if !conclusion.description.trim().is_empty() {
                bevy_presentation::spawn_muted_label(commands, parent, &conclusion.description);
            }
        }
    }

    bevy_presentation::spawn_label(commands, parent, "WITNESS REPORTS");
    if character.witness_reports.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No witness reports have been collected.",
        );
    } else {
        for report in &character.witness_reports {
            bevy_presentation::spawn_label(commands, parent, &report.summary);
            bevy_presentation::spawn_muted_label(
                commands,
                parent,
                format!(
                    "{} | {} | Day {}",
                    report.source_label, report.witness_name, report.observed_day
                ),
            );
        }
    }

    bevy_presentation::spawn_label(commands, parent, "ACCOUNTS & TESTIMONY");
    if character.knowledge_claims.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No accounts have been collected by this character.",
        );
    } else {
        let mut previous_subject: Option<&str> = None;
        for claim in &character.knowledge_claims {
            if previous_subject != Some(claim.subject_id.as_str()) {
                bevy_presentation::spawn_label(commands, parent, &claim.subject_title);
                previous_subject = Some(claim.subject_id.as_str());
            }
            bevy_presentation::spawn_muted_label(commands, parent, &claim.statement);
            let attribution = claim
                .attribution
                .as_deref()
                .map(|source| format!(" | Attributed to {source}"))
                .unwrap_or_default();
            let revision_label = if claim.revision == 0 {
                "Original account".to_string()
            } else {
                format!("Correction {}", claim.revision)
            };
            bevy_presentation::spawn_muted_label(
                commands,
                parent,
                format!(
                    "{} | {} | Day {} | {}{}",
                    claim.basis_label,
                    claim.source_npc_name,
                    claim.collected_day,
                    revision_label,
                    attribution
                ),
            );
        }
    }
}

fn render_journal_tab(
    commands: &mut Commands,
    parent: Entity,
    character: &CharacterSheetView,
    history: &HistoryView,
    selected: usize,
) {
    let entries = journal_chronicle_entries(history, character);
    bevy_presentation::spawn_label(commands, parent, "CHRONICLE");
    bevy_presentation::spawn_muted_label(commands, parent, &history.time);
    if entries.is_empty() {
        bevy_presentation::spawn_muted_label(
            commands,
            parent,
            "No chronicle entries have been recorded.",
        );
    } else {
        for (index, (_, entry)) in entries.iter().enumerate() {
            let button = bevy_presentation::spawn_action_button(
                commands,
                parent,
                index,
                "history",
                format!("Day {} {} {}", entry.day, entry_marker(entry), entry.text),
            );
            if selected == index {
                commands
                    .entity(button)
                    .insert(bevy_presentation::UiSelected);
            }
        }
    }

    bevy_presentation::spawn_label(commands, parent, "PERSONAL NOTES");
    if character.notes.is_empty() {
        bevy_presentation::spawn_muted_label(commands, parent, "The journal is empty.");
    } else {
        for (index, note) in character.notes.iter().enumerate() {
            bevy_presentation::spawn_muted_label(
                commands,
                parent,
                format!("{}. {}", index + 1, note),
            );
        }
    }

    let write_index = entries.len();
    let button = bevy_presentation::spawn_action_button(
        commands,
        parent,
        write_index,
        "write",
        "Write journal note",
    );
    if selected == write_index {
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
    }
}

fn render_quest_detail(
    commands: &mut Commands,
    panel: Entity,
    view: Option<&QuestView>,
    selected: usize,
    message: Option<&str>,
) {
    render_header(commands, panel, "Objective progress and reward.");
    if let Some(message) = message {
        bevy_presentation::spawn_muted_label(commands, panel, message);
    }
    let Some(view) = view else {
        bevy_presentation::spawn_muted_label(commands, panel, "That quest is no longer available.");
        let button = bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back");
        if selected == 0 {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
        return;
    };
    bevy_presentation::spawn_label(commands, panel, &view.title);
    bevy_presentation::spawn_muted_label(commands, panel, format!("Status: {}", view.status));
    if !view.description.trim().is_empty() {
        bevy_presentation::spawn_muted_label(commands, panel, &view.description);
    }
    bevy_presentation::spawn_label(commands, panel, "Objectives");
    if view.objectives.is_empty() {
        bevy_presentation::spawn_muted_label(commands, panel, "No objectives recorded.");
    } else {
        for objective in &view.objectives {
            let marker = if objective.completed { "x" } else { " " };
            bevy_presentation::spawn_muted_label(
                commands,
                panel,
                format!(
                    "[{marker}] {} ({}/{})",
                    objective.label, objective.progress, objective.required
                ),
            );
        }
    }
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        format!(
            "Reward: {}",
            view.reward_item_name.as_deref().unwrap_or("-")
        ),
    );
    let back_index = if view.completed { 0 } else { 1 };
    if !view.completed {
        let tracking = bevy_presentation::spawn_action_button(
            commands,
            panel,
            0,
            if view.tracked { "untrack" } else { "track" },
            if view.tracked {
                "Untrack quest"
            } else {
                "Track quest"
            },
        );
        if selected == 0 {
            commands
                .entity(tracking)
                .insert(bevy_presentation::UiSelected);
        }
    }
    let back = bevy_presentation::spawn_action_button(
        commands,
        panel,
        back_index,
        "back",
        "Back to quest log",
    );
    if selected == back_index {
        commands.entity(back).insert(bevy_presentation::UiSelected);
    }
}

fn render_meditation(
    commands: &mut Commands,
    panel: Entity,
    view: &crate::presentation::MeditationView,
    selected: usize,
    message: Option<&str>,
) {
    render_header(commands, panel, &view.current_time);
    if let Some(message) = message.or(view.unavailable_message.as_deref()) {
        bevy_presentation::spawn_muted_label(commands, panel, message);
    }
    if !view.safe_to_meditate {
        let button = bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back");
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
        return;
    }
    bevy_presentation::spawn_muted_label(commands, panel, "Choose when to end your meditation.");
    for (index, target) in view.targets.iter().enumerate() {
        let button = bevy_presentation::spawn_action_button(
            commands,
            panel,
            index,
            "meditate",
            target.label.clone(),
        );
        if selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
    let back = view.targets.len();
    let button = bevy_presentation::spawn_action_button(commands, panel, back, "cancel", "Cancel");
    if selected == back {
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
    }
}

fn render_meditation_result(
    commands: &mut Commands,
    panel: Entity,
    result: Option<&crate::presentation::MeditationResultView>,
) {
    render_header(commands, panel, "The result of your rest.");
    let Some(result) = result else {
        bevy_presentation::spawn_muted_label(commands, panel, "No meditation result is available.");
        let button = bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back");
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
        return;
    };
    bevy_presentation::spawn_label(commands, panel, &result.ending_time);
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        format!("Time meditated: {} portion(s)", result.portions),
    );
    bevy_presentation::spawn_muted_label(
        commands,
        panel,
        format!("HP recovered: {}", result.hp_recovered),
    );
    if result.exhausted_removed {
        bevy_presentation::spawn_muted_label(commands, panel, "Exhausted is removed.");
    }
    if result.well_rested_applied {
        bevy_presentation::spawn_muted_label(commands, panel, "Well-rested is applied.");
    }
    let button =
        bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back to gameplay");
    commands
        .entity(button)
        .insert(bevy_presentation::UiSelected);
}

fn render_chronicle_detail(
    commands: &mut Commands,
    panel: Entity,
    entry: Option<&HistoryEntryView>,
) {
    render_header(commands, panel, "Recorded world events.");
    let Some(entry) = entry else {
        bevy_presentation::spawn_muted_label(
            commands,
            panel,
            "That history entry is no longer available.",
        );
        let button = bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back");
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
        return;
    };
    bevy_presentation::spawn_label(commands, panel, format!("Day {}", entry.day));
    bevy_presentation::spawn_muted_label(commands, panel, &entry.text);
    if let Some(event_id) = &entry.event_id {
        bevy_presentation::spawn_muted_label(commands, panel, format!("Event: {event_id}"));
    }
    if let Some(location) = &entry.location_name {
        bevy_presentation::spawn_muted_label(commands, panel, format!("Location: {location}"));
    }
    if let Some(outcome) = &entry.outcome {
        bevy_presentation::spawn_muted_label(commands, panel, format!("Outcome: {outcome}"));
    }
    let button =
        bevy_presentation::spawn_action_button(commands, panel, 0, "back", "Back to journal");
    commands
        .entity(button)
        .insert(bevy_presentation::UiSelected);
}

fn render_journal_entry(
    commands: &mut Commands,
    panel: Entity,
    state: &crate::model::GameState,
    draft: &str,
    selected: usize,
    message: Option<&str>,
) {
    render_header(commands, panel, state.character.display_name());
    if let Some(message) = message {
        bevy_presentation::spawn_label(commands, panel, message);
        let button =
            bevy_presentation::spawn_action_button(commands, panel, 0, "continue", "Continue");
        commands
            .entity(button)
            .insert(bevy_presentation::UiSelected);
        return;
    }
    bevy_presentation::spawn_muted_label(commands, panel, "Type a note. Backspace edits it.");
    bevy_presentation::spawn_label(
        commands,
        panel,
        if draft.is_empty() {
            "_".to_string()
        } else {
            draft.to_string()
        },
    );
    for (index, (icon, label)) in [("write", "Record note"), ("cancel", "Cancel")]
        .into_iter()
        .enumerate()
    {
        let button = bevy_presentation::spawn_action_button(commands, panel, index, icon, label);
        if selected == index {
            commands
                .entity(button)
                .insert(bevy_presentation::UiSelected);
        }
    }
}

fn entry_marker(entry: &HistoryEntryView) -> &'static str {
    match entry.entry_type {
        crate::presentation::HistoryEntryViewType::Event => "[EVENT]",
        crate::presentation::HistoryEntryViewType::Narrative => "[NOTE]",
    }
}

#[cfg(test)]
#[path = "../tests/unit/bevy_records.rs"]
mod tests;
