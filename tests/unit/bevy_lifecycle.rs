#[test]
fn start_menu_keeps_load_available_when_no_saves_exist() {
    let mut lifecycle = super::LifecycleState::default();
    assert_eq!(super::start_option_count(&lifecycle), 5);
    assert_eq!(super::start_developer_tools_index(&lifecycle), 2);
    assert_eq!(super::start_options_index(&lifecycle), 3);

    lifecycle.save_files.push(super::SaveEntry {
        path: std::path::PathBuf::from("save.json"),
        metadata: None,
    });
    assert_eq!(super::start_option_count(&lifecycle), 5);
    assert_eq!(super::start_developer_tools_index(&lifecycle), 2);
    assert_eq!(super::start_options_index(&lifecycle), 3);
}

use super::*;

#[test]
fn load_save_action_indices_reserve_footer_and_confirmation_actions() {
    let mut lifecycle = LifecycleState {
        phase: LifecyclePhase::Load,
        ..LifecycleState::default()
    };
    lifecycle.save_files = vec![
        super::SaveEntry {
            path: PathBuf::from("saves/first.json.gz"),
            metadata: None,
        },
        super::SaveEntry {
            path: PathBuf::from("saves/second.json.gz"),
            metadata: None,
        },
    ];

    assert_eq!(super::save_load_action_index(0), 0);
    assert_eq!(super::save_export_action_index(0), 1);
    assert_eq!(super::save_delete_action_index(0), 2);
    assert_eq!(super::save_load_action_index(1), 3);
    assert_eq!(super::save_export_action_index(1), 4);
    assert_eq!(super::save_delete_action_index(1), 5);
    assert_eq!(super::save_import_action_index(&lifecycle), 6);
    assert_eq!(super::save_back_action_index(&lifecycle), 7);
    assert_eq!(super::delete_dialog_action_indices(&lifecycle), (8, 9));

    lifecycle.pending_delete_save = Some(PathBuf::from("saves/first.json.gz"));
    assert_eq!(super::min_selection(&lifecycle), 8);
    assert_eq!(super::max_selection(&lifecycle), 9);
}

#[test]
fn deleting_a_save_requires_confirmation_before_removing_the_file() {
    let directory = std::env::temp_dir().join(format!(
        "teus-save-delete-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("character.save");
    std::fs::write(&path, b"test save contents").unwrap();

    let mut lifecycle = LifecycleState {
        phase: LifecyclePhase::Load,
        save_files: vec![super::SaveEntry {
            path: path.clone(),
            metadata: None,
        }],
        selected: super::save_delete_action_index(0),
        ..LifecycleState::default()
    };
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        ..NavigationState::default()
    };

    super::activate_selection(&mut lifecycle, &mut navigation);
    assert_eq!(
        lifecycle.pending_delete_save.as_deref(),
        Some(path.as_path())
    );
    assert!(path.is_file());
    assert_eq!(
        lifecycle.selected,
        super::delete_dialog_action_indices(&lifecycle).1
    );

    lifecycle.selected = super::delete_dialog_action_indices(&lifecycle).0;
    super::activate_selection(&mut lifecycle, &mut navigation);
    assert!(lifecycle.pending_delete_save.is_none());
    assert!(!path.exists());
    assert!(lifecycle.save_files.is_empty());
    assert_eq!(
        lifecycle.selected,
        super::save_import_action_index(&lifecycle)
    );
    assert_eq!(
        lifecycle.message.as_deref(),
        Some("Deleted save for character.save.")
    );

    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn cancelling_save_deletion_keeps_the_file_and_restores_the_row_action() {
    let directory = std::env::temp_dir().join(format!(
        "teus-save-delete-cancel-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("character.save");
    std::fs::write(&path, b"test save contents").unwrap();

    let mut lifecycle = LifecycleState {
        phase: LifecyclePhase::Load,
        save_files: vec![super::SaveEntry {
            path: path.clone(),
            metadata: None,
        }],
        selected: super::save_delete_action_index(0),
        ..LifecycleState::default()
    };
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        ..NavigationState::default()
    };

    super::activate_selection(&mut lifecycle, &mut navigation);
    super::handle_cancel(&mut lifecycle, &mut navigation);

    assert!(lifecycle.pending_delete_save.is_none());
    assert!(path.is_file());
    assert_eq!(lifecycle.selected, super::save_delete_action_index(0));
    assert!(lifecycle.message.is_none());

    std::fs::remove_dir_all(directory).unwrap();
}

#[derive(Resource)]
struct LoadRowsFixture(Entity);

fn spawn_load_rows_host(mut commands: Commands) {
    let host = commands.spawn(Node::default()).id();
    commands.insert_resource(LoadRowsFixture(host));
}

fn reconcile_test_load_rows(
    mut commands: Commands,
    lifecycle: Res<LifecycleState>,
    fixture: Res<LoadRowsFixture>,
    children: Query<&Children>,
    rows: Query<(Entity, &super::LoadSaveRow)>,
    empty_states: Query<(), With<super::LoadEmptyState>>,
) {
    super::reconcile_load_save_rows(
        &mut commands,
        fixture.0,
        &lifecycle,
        &children,
        &rows,
        &empty_states,
    );
}

fn find_load_row(world: &mut World, key: &PathBuf) -> Entity {
    let mut rows = world.query::<(Entity, &super::LoadSaveRow)>();
    rows.iter(world)
        .find_map(|(entity, row)| (&row.key == key).then_some(entity))
        .expect("save row should exist")
}

#[test]
fn load_rows_reconcile_by_path_and_keep_entities_across_reordering() {
    let first = PathBuf::from("saves/first.json.gz");
    let second = PathBuf::from("saves/second.json.gz");
    let third = PathBuf::from("saves/third.json.gz");
    let lifecycle = LifecycleState {
        phase: LifecyclePhase::Load,
        save_files: vec![
            super::SaveEntry {
                path: first.clone(),
                metadata: None,
            },
            super::SaveEntry {
                path: second.clone(),
                metadata: None,
            },
        ],
        ..LifecycleState::default()
    };

    let mut world = World::new();
    world.insert_resource(lifecycle);
    let mut setup = Schedule::default();
    setup.add_systems(spawn_load_rows_host);
    setup.run(&mut world);
    world.flush();
    let host = world.resource::<LoadRowsFixture>().0;

    let mut render = Schedule::default();
    render.add_systems(reconcile_test_load_rows);
    render.run(&mut world);
    world.flush();

    let first_entity = find_load_row(&mut world, &first);
    let second_entity = find_load_row(&mut world, &second);

    {
        let mut state = world.resource_mut::<LifecycleState>();
        state.save_files = vec![
            super::SaveEntry {
                path: second.clone(),
                metadata: None,
            },
            super::SaveEntry {
                path: third.clone(),
                metadata: None,
            },
        ];
        state.selected = super::save_export_action_index(0);
    }

    render.run(&mut world);
    world.flush();

    let second_after = find_load_row(&mut world, &second);
    let third_entity = find_load_row(&mut world, &third);
    assert_eq!(second_after, second_entity);
    assert_ne!(third_entity, first_entity);
    assert!(world.get::<super::LoadSaveRow>(first_entity).is_none());

    let ordered = world
        .get::<Children>(host)
        .unwrap()
        .iter()
        .collect::<Vec<_>>();
    assert_eq!(ordered, vec![second_entity, third_entity]);

    let second_row = world.get::<super::LoadSaveRow>(second_entity).unwrap();
    for (button, expected_index) in [
        (second_row.load_button, super::save_load_action_index(0)),
        (second_row.export_button, super::save_export_action_index(0)),
        (second_row.delete_button, super::save_delete_action_index(0)),
    ] {
        assert_eq!(
            world
                .get::<bevy_presentation::ChoiceButton>(button)
                .unwrap()
                .index,
            expected_index
        );
    }
    assert!(world
        .get::<bevy_presentation::UiSelected>(second_row.export_button)
        .is_some());
}

#[test]
fn load_screen_opens_without_saves_so_import_remains_available() {
    let mut lifecycle = LifecycleState::default();
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        ..NavigationState::default()
    };

    assert!(lifecycle.start_load_game_with_saves(&mut navigation, Vec::new()));
    assert_eq!(lifecycle.phase, LifecyclePhase::Load);
    assert!(lifecycle.save_files.is_empty());
    assert_eq!(super::save_import_action_index(&lifecycle), 0);
    assert_eq!(super::save_back_action_index(&lifecycle), 1);
    assert_eq!(navigation.current_screen, Some(ScreenId::Lifecycle));
}

#[test]
fn display_version_uses_package_version_when_no_suffix_is_supplied() {
    assert_eq!(format_display_version("0.52.3", None), "v0.52.3");
    assert_eq!(format_display_version("0.52.3", Some("  ")), "v0.52.3");
}

#[test]
fn display_version_appends_custom_suffix_with_a_single_separator() {
    assert_eq!(
        format_display_version("0.52.3", Some("custom-preview")),
        "v0.52.3-custom-preview"
    );
    assert_eq!(
        format_display_version("0.52.3", Some("-custom-preview")),
        "v0.52.3-custom-preview"
    );
}

#[test]
fn quit_confirmation_can_return_to_gameplay() {
    let mut lifecycle = LifecycleState::default();
    let state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "Ash Walker".to_string(),
    );
    lifecycle.session = Some(GameSession {
        state,
        save_path: PathBuf::from("saves/test.json.gz"),
    });
    lifecycle.phase = LifecyclePhase::QuitConfirm;
    lifecycle.selected = 1;

    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        return_screen: Some(ScreenId::SpatialExploration),
        selected: 1,
    };

    lifecycle.cancel_quit_confirmation(&mut navigation);

    assert_eq!(lifecycle.phase, LifecyclePhase::Complete);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert_eq!(navigation.return_screen, None);
    assert_eq!(lifecycle.selected, 0);
    assert!(!lifecycle.dirty);
}

#[test]
fn quit_confirmation_can_return_to_spatial_exploration() {
    let mut lifecycle = LifecycleState::default();
    let state = create_new_state(
        "Test World",
        WorldMode::New,
        "Tester".to_string(),
        "The Oathbound".to_string(),
    );
    lifecycle.session = Some(GameSession {
        state,
        save_path: PathBuf::from("saves/test.json.gz"),
    });
    lifecycle.phase = LifecyclePhase::QuitConfirm;
    lifecycle.selected = 1;

    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        return_screen: Some(ScreenId::SpatialExploration),
        selected: 1,
    };

    lifecycle.cancel_quit_confirmation(&mut navigation);

    assert_eq!(lifecycle.phase, LifecyclePhase::Complete);
    assert_eq!(
        navigation.current_screen,
        Some(ScreenId::SpatialExploration)
    );
    assert_eq!(navigation.return_screen, None);
    assert_eq!(lifecycle.selected, 0);
    assert!(!lifecycle.dirty);
}

#[test]
fn options_activation_keeps_navigation_on_the_options_screen() {
    let mut lifecycle = LifecycleState::default();
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        return_screen: None,
        selected: 0,
    };

    lifecycle.phase = LifecyclePhase::Start;
    lifecycle.selected = super::start_options_index(&lifecycle);

    super::activate_selection(&mut lifecycle, &mut navigation);

    assert_eq!(navigation.current_screen, Some(ScreenId::Options));
    assert_eq!(navigation.return_screen, Some(ScreenId::Lifecycle));
}

#[test]
fn developer_tools_activation_opens_without_starting_a_campaign() {
    let mut lifecycle = LifecycleState::default();
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        return_screen: None,
        selected: 0,
    };

    lifecycle.phase = LifecyclePhase::Start;
    lifecycle.selected = super::start_developer_tools_index(&lifecycle);

    let transition = super::activate_selection(&mut lifecycle, &mut navigation);

    assert_eq!(transition, None);
    assert_eq!(lifecycle.phase, LifecyclePhase::Start);
    assert_eq!(navigation.current_screen, Some(ScreenId::DeveloperTools));
    assert_eq!(navigation.return_screen, Some(ScreenId::Lifecycle));
}

#[test]
fn load_back_returns_to_the_start_screen() {
    let mut lifecycle = LifecycleState {
        phase: LifecyclePhase::Load,
        ..LifecycleState::default()
    };
    lifecycle.save_files.push(super::SaveEntry {
        path: std::path::PathBuf::from("saves/test.json.gz"),
        metadata: None,
    });
    lifecycle.selected = super::save_back_action_index(&lifecycle);
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        return_screen: None,
        selected: lifecycle.selected,
    };

    super::activate_selection(&mut lifecycle, &mut navigation);

    assert_eq!(lifecycle.phase, LifecyclePhase::Start);
    assert_eq!(lifecycle.selected, 0);
    assert_eq!(navigation.current_screen, Some(ScreenId::Lifecycle));
    assert_eq!(navigation.selected, 0);
}

#[test]
fn lifecycle_renderer_allows_initial_screen_but_not_dedicated_screen_overwrite() {
    assert!(super::should_render_lifecycle(None));
    assert!(super::should_render_lifecycle(Some(ScreenId::Lifecycle)));
    assert!(!super::should_render_lifecycle(Some(ScreenId::Options)));
    assert!(!super::should_render_lifecycle(Some(
        ScreenId::SpatialExploration
    )));
}

#[test]
fn start_screen_keeps_load_available_without_saves() {
    let state = LifecycleState::default();
    assert_eq!(start_option_count(&state), 5);
    assert_eq!(start_developer_tools_index(&state), 2);
    assert_eq!(start_options_index(&state), 3);
    assert!(start_has_load(&state));
}

#[test]
fn character_save_paths_use_the_dedicated_saves_directory() {
    let saves_dir = PathBuf::from("saves");
    let path = character_save_path(&saves_dir, "Ash Walker");
    assert_eq!(path.parent(), Some(saves_dir.as_path()));
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("ever_unfolding_saga_save_Ash Walker.json.gz")
    );
}

#[test]
fn android_text_snapshots_replace_the_buffer_and_reset_the_cursor() {
    let mut field = EditableText::new("The Ashen Crown");

    field.queue_edit(TextEdit::Insert("stale pending edit".into()));
    super::replace_text_snapshot(&mut field, "Málaga 🜏");

    assert_eq!(field.value().to_string(), "Málaga 🜏");
    assert_eq!(field.pending_edits.len(), 1);
    assert_eq!(field.pending_edits[0], TextEdit::TextEnd(false));

    super::replace_text_snapshot(&mut field, "Short");

    assert_eq!(field.value().to_string(), "Short");
    assert_eq!(field.pending_edits.len(), 1);
    assert_eq!(field.pending_edits[0], TextEdit::TextEnd(false));
}

#[test]
fn default_creation_values_match_legacy_flow() {
    let state = LifecycleState::default();
    assert_eq!(state.world_name, "The Ashen Crown");
    assert_eq!(state.creation_tab, 0);
    assert!(state.character_name.is_empty());
    assert_eq!(state.character_title, "The Oathbound");
}

#[test]
fn creation_tabs_have_independent_selection_ranges() {
    assert_eq!(creation_selection_bounds(0, 5), (0, 0));
    assert_eq!(creation_selection_bounds(1, 5), (1, 2));
    assert_eq!(creation_selection_bounds(2, 0), (3, 3));
    assert_eq!(creation_selection_bounds(2, 2), (3, 6));
    assert_eq!(creation_selection_bounds(3, 5), (7, 7));
    assert_eq!(creation_tab_for_field(0), 0);
    assert_eq!(creation_tab_for_field(1), 1);
    assert_eq!(creation_tab_for_field(2), 1);
}

#[test]
fn selecting_a_creation_tab_updates_the_active_selection() {
    let mut lifecycle = LifecycleState {
        phase: LifecyclePhase::CreateCharacter,
        selected: 2,
        dirty: false,
        ..LifecycleState::default()
    };
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        selected: 2,
        ..NavigationState::default()
    };

    select_creation_tab(&mut lifecycle, &mut navigation, 2);

    assert_eq!(lifecycle.creation_tab, 2);
    assert_eq!(lifecycle.selected, 3);
    assert_eq!(navigation.selected, 3);
    assert!(lifecycle.dirty);
}

#[test]
fn creation_confirmation_advances_through_world_character_and_start_tabs() {
    let mut lifecycle = LifecycleState {
        phase: LifecyclePhase::CreateCharacter,
        ..LifecycleState::default()
    };
    let mut navigation = NavigationState {
        current_screen: Some(ScreenId::Lifecycle),
        ..NavigationState::default()
    };

    activate_selection(&mut lifecycle, &mut navigation);
    assert_eq!(lifecycle.creation_tab, 1);
    assert_eq!(lifecycle.selected, 1);

    activate_selection(&mut lifecycle, &mut navigation);
    assert_eq!(lifecycle.creation_tab, 1);
    assert_eq!(lifecycle.selected, 2);

    activate_selection(&mut lifecycle, &mut navigation);
    assert_eq!(lifecycle.creation_tab, 2);
    assert_eq!(lifecycle.selected, 3);
}

#[test]
fn empty_creation_values_keep_the_existing_effective_defaults() {
    let mut lifecycle = LifecycleState::default();
    assert_eq!(lifecycle.effective_world_name(), "The Ashen Crown");
    assert!(lifecycle.character_name.is_empty());
    assert_eq!(lifecycle.effective_character_name(), "Elias");
    assert_eq!(lifecycle.effective_character_title(), "The Oathbound");

    lifecycle.world_name = "  My World  ".to_string();
    lifecycle.character_name = "  My Character  ".to_string();
    lifecycle.character_title = "  My Title  ".to_string();
    assert_eq!(lifecycle.effective_world_name(), "My World");
    assert_eq!(lifecycle.effective_character_name(), "My Character");
    assert_eq!(lifecycle.effective_character_title(), "My Title");
}

#[test]
fn lifecycle_buttons_reference_existing_ui_icon_assets() {
    let mut icons = vec![BEGIN_LIFE_ICON];
    icons.extend(
        start_action_visuals(true)
            .iter()
            .chain(start_action_visuals(false).iter())
            .map(|(icon, _)| *icon),
    );
    icons.extend(
        quit_confirmation_visuals(&QuitVariant {
            question: "Question",
            leave: "Leave",
            stay: "Stay",
            art: "",
        })
        .iter()
        .map(|(icon, _)| *icon),
    );
    icons.extend(death_action_visuals().iter().map(|(icon, _)| *icon));

    for icon in icons {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/assets/icons/ui")
            .join(format!("{icon}.png"));
        assert!(
            path.is_file(),
            "missing bundled UI icon asset: {}",
            path.display()
        );
    }
}

#[test]
fn creation_field_focus_is_explicit_and_stops_at_the_review_tab() {
    assert!(should_focus_creation_field(0, None));
    assert!(should_focus_creation_field(1, Some(0)));
    assert!(!should_focus_creation_field(1, Some(1)));
    assert!(!should_focus_creation_field(3, None));
    assert!(!should_focus_creation_field(7, None));
}

#[test]
fn appearance_creation_uses_two_controls_per_slot_and_persists_the_selection() {
    assert_eq!(creation_selection_bounds(2, 0), (3, 3));
    assert_eq!(creation_selection_bounds(2, 5), (3, 12));
    assert_eq!(creation_selection_bounds(3, 5), (7, 7));

    let mut lifecycle = LifecycleState::default();
    let mut navigation = NavigationState::default();
    lifecycle.start_new_game(&mut navigation);
    let slot_count = lifecycle.appearance_slots.len();
    assert!(slot_count > 0);
    assert_eq!(
        creation_selection_bounds(2, slot_count),
        (3, 3 + slot_count * 2 - 1)
    );

    select_creation_tab(&mut lifecycle, &mut navigation, 2);
    let initial_part = lifecycle.appearance_slots[0].parts[0].id.clone();
    let part_count = lifecycle.appearance_slots[0].parts.len();
    cycle_appearance_part(&mut lifecycle, 1);
    if part_count > 1 {
        assert_ne!(
            lifecycle.appearance_slots[0].parts[lifecycle.appearance_slots[0].selected_part].id,
            initial_part
        );
    }

    let selected = selected_appearance_part_ids(&lifecycle);
    assert_eq!(selected.len(), slot_count);

    select_creation_tab(&mut lifecycle, &mut navigation, 3);
    assert_eq!(lifecycle.selected, 7);
    let mut state = crate::model::create_new_state(
        "Appearance Test",
        crate::model::WorldMode::New,
        "Wanderer".into(),
        "Ash Walker".into(),
    );
    apply_selected_character_appearance(&lifecycle, &mut state);
    assert_eq!(state.character.appearance_parts, selected);
}

#[test]
fn lifecycle_complete_action_reflects_pending_save_confirmation() {
    assert_eq!(complete_action_visuals(true), ("explore", "Continue"));
    assert_eq!(complete_action_visuals(false), ("quit", "Quit"));
}

#[test]
fn appearance_buttons_change_the_part_for_the_slot_the_row_represents() {
    use crate::input::InputEvent;

    fn activate_button(
        lifecycle: &mut LifecycleState,
        navigation: &mut NavigationState,
        index: usize,
    ) {
        let mut queue = Vec::new();
        crate::bevy_presentation::queue_choice_activation(&mut queue, index);
        for event in queue {
            match event {
                InputEvent::SetSelection(selected) => {
                    super::set_selection(lifecycle, navigation, selected);
                }
                InputEvent::Confirm => {
                    let _ = super::activate_selection(lifecycle, navigation);
                }
                other => panic!("unexpected appearance button event: {other:?}"),
            }
        }
    }

    let mut lifecycle = LifecycleState::default();
    let mut navigation = NavigationState::default();
    lifecycle.start_new_game(&mut navigation);
    select_creation_tab(&mut lifecycle, &mut navigation, 2);

    assert!(lifecycle.appearance_slots.len() > 1);
    let part_slot = lifecycle
        .appearance_slots
        .iter()
        .position(|slot| slot.parts.len() > 1)
        .expect("the bundled appearance catalogue has at least one multi-part slot");
    lifecycle.selected_appearance_slot = part_slot;
    let part_count = lifecycle.appearance_slots[part_slot].parts.len();

    let other_slot = (part_slot + 1) % lifecycle.appearance_slots.len();
    let other_part_before = lifecycle.appearance_slots[other_slot].selected_part;

    activate_button(&mut lifecycle, &mut navigation, 3 + part_slot * 2);
    assert_eq!(lifecycle.selected_appearance_slot, part_slot);
    let expected_previous = crate::character_appearance::appearance_slot_choice_count(
        &lifecycle.appearance_slots[part_slot].name,
        part_count,
    ) - 1;
    assert_eq!(
        lifecycle.appearance_slots[part_slot].selected_part, expected_previous,
        "The left arrow must wrap to the previous choice in its own slot"
    );
    assert_eq!(
        lifecycle.appearance_slots[other_slot].selected_part, other_part_before,
        "Changing one layer must not change another layer"
    );

    activate_button(&mut lifecycle, &mut navigation, 4 + part_slot * 2);
    assert_eq!(lifecycle.selected_appearance_slot, part_slot);
    assert_eq!(
        lifecycle.appearance_slots[part_slot].selected_part, 0,
        "The right arrow must advance within the same slot"
    );

    let other_count = lifecycle.appearance_slots[other_slot].parts.len();
    activate_button(&mut lifecycle, &mut navigation, 3 + other_slot * 2);
    assert_eq!(lifecycle.selected_appearance_slot, other_slot);
    if other_count > 1 {
        assert_eq!(
            lifecycle.appearance_slots[other_slot].selected_part,
            other_count - 1,
            "The other slot must respond to its own left arrow"
        );
    }
}

#[test]
fn optional_creation_slot_none_choice_is_saved_and_omitted_from_preview() {
    let mut lifecycle = LifecycleState::default();
    let mut navigation = NavigationState::default();
    lifecycle.start_new_game(&mut navigation);
    let headgear = lifecycle
        .appearance_slots
        .iter()
        .position(|slot| slot.name == "headgear")
        .expect("the bundled catalogue includes headgear");
    let count = lifecycle.appearance_slots[headgear].parts.len();

    lifecycle.appearance_slots[headgear].selected_part = count;
    let selected = selected_appearance_part_ids(&lifecycle);
    assert!(
        selected.contains(&crate::character_appearance::appearance_slot_none_id(
            "headgear"
        ))
    );
    assert!(creation_appearance_portrait(&lifecycle)
        .layers
        .iter()
        .all(|layer| layer.slot != "headgear"));

    lifecycle.appearance_slots[headgear].selected_part = 0;
    assert!(!selected_appearance_part_ids(&lifecycle).contains(
        &crate::character_appearance::appearance_slot_none_id("headgear")
    ));
}

#[test]
fn creation_appearance_slots_follow_the_portrait_view_order() {
    let parts = ["body", "face", "headgear", "accessory", "hair"]
        .into_iter()
        .map(|slot| crate::content::CharacterPartContent {
            id: format!("{slot}.default"),
            slot: slot.into(),
            selection: Default::default(),
            asset: format!("{slot}.png"),
            spatial_asset: None,
            spatial_placeholder_color: None,
            requires_conditions: Vec::new(),
            excludes_conditions: Vec::new(),
            weight: 1,
            layer: 1,
            requires_tags: Vec::new(),
            excludes_tags: Vec::new(),
        })
        .collect();

    let slots = creation_appearance_slots(parts);
    let order = slots
        .iter()
        .map(|slot| slot.name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(order, vec!["headgear", "hair", "face", "accessory", "body"]);
    assert!(crate::character_appearance::appearance_slot_has_none_choice("headgear"));
    assert!(crate::character_appearance::appearance_slot_has_none_choice("accessory"));
    assert!(!crate::character_appearance::appearance_slot_has_none_choice("body"));
}

#[test]
fn character_creation_exposes_spatial_anatomy_without_adding_portrait_layers() {
    let arms = crate::content::CharacterPartContent {
        id: "spatial.arms.base".into(),
        slot: "arms".into(),
        selection: crate::content::CharacterPartSelection::SpatialAppearance,
        asset: String::new(),
        spatial_asset: None,
        spatial_placeholder_color: Some([166, 119, 91, 255]),
        requires_conditions: Vec::new(),
        excludes_conditions: Vec::new(),
        weight: 1,
        layer: 5,
        requires_tags: Vec::new(),
        excludes_tags: Vec::new(),
    };
    let mut legs = arms.clone();
    legs.id = "spatial.legs.base".into();
    legs.slot = "legs".into();
    let mut body = arms.clone();
    body.id = "portrait.body.base".into();
    body.slot = "body".into();
    body.selection = crate::content::CharacterPartSelection::Appearance;
    body.asset = "body.png".into();
    body.spatial_placeholder_color = None;

    let slots = creation_appearance_slots(vec![body, arms.clone(), legs.clone()]);
    let order = slots
        .iter()
        .map(|slot| slot.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(order, vec!["body", "arms", "legs"]);

    let lifecycle = LifecycleState {
        appearance_slots: slots,
        ..LifecycleState::default()
    };
    let selected = selected_appearance_part_ids(&lifecycle);
    assert!(selected.contains(&arms.id));
    assert!(selected.contains(&legs.id));
    let portrait = creation_appearance_portrait(&lifecycle);
    assert_eq!(portrait.layers.len(), 1);
    assert_eq!(portrait.layers[0].slot, "body");
}

#[derive(Resource, Clone, Copy)]
struct RetainedLoadScreenFixture {
    root: Entity,
    list: Entity,
    hosts: super::LoadScreenContent,
}

fn spawn_retained_load_screen_fixture(mut commands: Commands) {
    let root = commands.spawn_empty().id();
    let list = commands
        .spawn((
            Node::default(),
            bevy_presentation::TouchScrollablePanel,
            ScrollPosition(Vec2::ZERO),
        ))
        .id();
    let rows = commands.spawn(Node::default()).id();
    let messages = commands.spawn(Node::default()).id();
    let footer = commands.spawn(Node::default()).id();
    commands.entity(root).add_child(list);
    commands.entity(list).add_child(rows);
    commands.entity(root).add_child(messages);
    commands.entity(root).add_child(footer);

    let hosts = super::LoadScreenContent {
        root,
        rows,
        messages,
        footer,
    };
    commands.entity(root).insert(hosts);
    commands.insert_resource(RetainedLoadScreenFixture { root, list, hosts });
}

fn refresh_retained_load_screen_fixture(
    mut commands: Commands,
    fixture: Res<RetainedLoadScreenFixture>,
    lifecycle: Res<LifecycleState>,
    children: Query<&Children>,
    rows: Query<(Entity, &super::LoadSaveRow)>,
    empty_states: Query<(), With<super::LoadEmptyState>>,
    confirmation_dialogs: Query<Entity, With<bevy_presentation::UiConfirmationDialog>>,
) {
    super::render_load_content(
        &mut commands,
        fixture.hosts,
        &lifecycle,
        &children,
        &rows,
        &empty_states,
        &confirmation_dialogs,
    );
}

#[test]
fn load_refresh_keeps_the_scroll_shell_and_host_entities_mounted() {
    let first = PathBuf::from("saves/first.json.gz");
    let second = PathBuf::from("saves/second.json.gz");
    let third = PathBuf::from("saves/third.json.gz");
    let lifecycle = LifecycleState {
        phase: LifecyclePhase::Load,
        save_files: vec![
            super::SaveEntry {
                path: first.clone(),
                metadata: None,
            },
            super::SaveEntry {
                path: second.clone(),
                metadata: None,
            },
        ],
        ..LifecycleState::default()
    };

    let mut world = World::new();
    world.insert_resource(lifecycle);
    let mut setup = Schedule::default();
    setup.add_systems(spawn_retained_load_screen_fixture);
    setup.run(&mut world);
    world.flush();

    let fixture = *world.resource::<RetainedLoadScreenFixture>();
    world
        .entity_mut(fixture.list)
        .insert(ScrollPosition(Vec2::new(0.0, 132.0)));

    let mut refresh = Schedule::default();
    refresh.add_systems(refresh_retained_load_screen_fixture);
    refresh.run(&mut world);
    world.flush();

    let first_entity = find_load_row(&mut world, &first);
    let second_entity = find_load_row(&mut world, &second);
    {
        let mut state = world.resource_mut::<LifecycleState>();
        state.save_files = vec![
            super::SaveEntry {
                path: second.clone(),
                metadata: None,
            },
            super::SaveEntry {
                path: third.clone(),
                metadata: None,
            },
        ];
        state.message = Some("Save catalogue refreshed.".to_string());
        state.selected = super::save_export_action_index(0);
    }

    refresh.run(&mut world);
    world.flush();

    assert!(world
        .get::<super::LoadScreenContent>(fixture.root)
        .is_some());
    assert!(world
        .get::<bevy_presentation::TouchScrollablePanel>(fixture.list)
        .is_some());
    assert_eq!(
        world.get::<ScrollPosition>(fixture.list).unwrap().0,
        Vec2::new(0.0, 132.0)
    );
    assert!(world.get::<Node>(fixture.hosts.rows).is_some());
    assert!(world.get::<Node>(fixture.hosts.messages).is_some());
    assert!(world.get::<Node>(fixture.hosts.footer).is_some());
    assert_eq!(find_load_row(&mut world, &second), second_entity);
    assert_ne!(find_load_row(&mut world, &third), first_entity);
    assert!(world.get::<super::LoadSaveRow>(first_entity).is_none());
}
