use super::*;

#[test]
fn remains_search_advances_character_turn_with_time() {
    let mut state = crate::model::create_new_state(
        "Test World",
        crate::model::WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let location_id = state.character.location_id;
    let corpse_id = state.world.allocate_id();
    state.corpses.push(crate::model::Corpse {
        id: corpse_id,
        location_id,
        inventory: vec![crate::model::Item {
            id: state.world.allocate_id(),
            name: "Relic".to_string(),
            description: "A weathered relic.".to_string(),
        }],
        former_name: "Mara".to_string(),
        former_title: "Keeper".to_string(),
        ..Default::default()
    });

    let old_turn = state.character.turn;
    let old_time_points = state.world.time_points;
    let result = search_remains_for_bevy(&mut state, 0);

    assert!(result.is_ok());
    assert_eq!(state.character.turn, old_turn + 1);
    assert_eq!(state.world.time_points, (old_time_points + 1) % 12);
}

#[test]
fn negative_insight_experience_is_clamped_instead_of_panicking() {
    assert_eq!(remains_experience(-6), 0);
    assert_eq!(remains_experience(0), 5);
    assert_eq!(remains_experience(3), 8);
}

#[test]
fn death_moves_equipment_and_captures_a_renderer_neutral_corpse_snapshot() {
    let mut state = crate::model::create_new_state(
        "Equipment Death",
        crate::model::WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let content = state
        .campaign_content
        .as_mut()
        .expect("campaign content should load");
    content
        .character_parts
        .push(crate::content::CharacterPartContent {
            id: "equipment.layer.ashen_pick".into(),
            slot: "weapon".into(),
            selection: crate::content::CharacterPartSelection::Explicit,
            asset: String::new(),
            spatial_asset: None,
            spatial_placeholder_color: Some([147, 139, 119, 255]),
            requires_conditions: Vec::new(),
            excludes_conditions: Vec::new(),
            weight: 1,
            layer: 45,
            requires_tags: Vec::new(),
            excludes_tags: Vec::new(),
        });
    content
        .equipment_items
        .push(crate::content::EquipmentItemContent {
            id: "equipment.item.ashen_pick".into(),
            item_name: "Ashen Pick".into(),
            slot: "weapon".into(),
            character_part_ids: vec!["equipment.layer.ashen_pick".into()],
        });
    let item_id = state.world.allocate_id();
    state.character.inventory.push(crate::model::Item {
        id: item_id,
        name: "Ashen Pick".into(),
        description: "A balanced mining tool.".into(),
    });
    assert!(crate::game::records::equip_item(&mut state, item_id).is_ok());
    state
        .character
        .conditions
        .push(crate::model::Condition::new("Wounded", 3, 1));
    let global_position =
        crate::spatial_chunks::GlobalSpatialPosition::from_millimetres(80_000, 350_000, -120_000);
    assert!(state
        .character
        .set_global_spatial_position(Some(global_position)));

    mark_character_dead(&mut state, "A test defeat".into(), "Ashen Gate");

    assert!(!state.character.alive);
    assert!(state.character.inventory.is_empty());
    assert!(state.character.equipped_items.is_empty());
    assert_eq!(state.corpses.len(), 1);
    let corpse = &state.corpses[0];
    assert_eq!(corpse.global_spatial_position, Some(global_position));
    assert_eq!(corpse.inventory.len(), 1);
    assert_eq!(corpse.inventory[0].id, item_id);
    assert_eq!(corpse.equipped_items.len(), 1);
    assert_eq!(corpse.equipped_items[0].item_id, item_id);
    assert!(corpse
        .appearance
        .part_ids
        .contains(&"equipment.layer.ashen_pick".to_string()));
    assert!(corpse
        .appearance
        .condition_names
        .contains(&"Wounded".to_string()));
    let layer = corpse
        .appearance
        .layers
        .iter()
        .find(|layer| layer.id == "equipment.layer.ashen_pick")
        .expect("corpse should retain the former weapon appearance");
    assert_eq!(layer.slot, "weapon");
    assert_eq!(layer.layer, 45);
    assert_eq!(layer.placeholder_color, [147, 139, 119, 255]);

    let successor =
        crate::model::create_inherited_state(&state, "Second Warden".into(), "Wanderer".into());
    assert!(successor.character.inventory.is_empty());
    assert!(successor.character.equipped_items.is_empty());
    assert_eq!(successor.corpses[0].inventory.len(), 1);
    assert_eq!(successor.corpses[0].equipped_items.len(), 1);
    assert_eq!(
        successor.corpses[0].global_spatial_position,
        Some(global_position)
    );

    let serialized = serde_json::to_value(corpse).expect("corpse should serialize");
    let restored: crate::model::Corpse =
        serde_json::from_value(serialized).expect("corpse snapshot should round-trip");
    assert_eq!(restored.equipped_items.len(), 1);
    assert_eq!(
        restored.equipped_items[0].definition_id,
        "equipment.item.ashen_pick"
    );
    assert_eq!(restored.appearance, corpse.appearance);
}

#[test]
fn recovered_corpse_gear_does_not_auto_equip_and_legacy_fields_default_empty() {
    let mut state = crate::model::create_new_state(
        "Corpse Recovery",
        crate::model::WorldMode::New,
        "Second Warden".to_string(),
        "Wanderer".to_string(),
    );
    let location_id = state.character.location_id;
    let item_id = state.world.allocate_id();
    state.corpses.push(crate::model::Corpse {
        id: state.world.allocate_id(),
        former_name: "First Warden".into(),
        former_title: "Wanderer".into(),
        location_id,
        inventory: vec![crate::model::Item {
            id: item_id,
            name: "Ashen Pick".into(),
            description: "A balanced mining tool.".into(),
        }],
        equipped_items: vec![crate::model::EquippedItem {
            item_id,
            definition_id: "equipment.item.ashen_pick".into(),
            slot: "weapon".into(),
            character_part_ids: vec!["equipment.layer.ashen_pick".into()],
        }],
        appearance: crate::model::CharacterAppearanceSnapshot {
            part_ids: vec!["equipment.layer.ashen_pick".into()],
            condition_names: vec!["Wounded".into()],
            layers: vec![crate::model::CharacterAppearanceLayerSnapshot {
                id: "equipment.layer.ashen_pick".into(),
                slot: "weapon".into(),
                layer: 45,
                placeholder_color: [147, 139, 119, 255],
            }],
        },
        ..Default::default()
    });

    let result = search_remains_for_bevy(&mut state, 0).expect("corpse should be recoverable");
    assert_eq!(result.items.len(), 1);
    assert!(
        result.items[0].equipped,
        "recovery should preserve the provenance label"
    );
    assert_eq!(state.character.inventory.len(), 1);
    assert!(state.character.equipped_items.is_empty());
    assert!(state.corpses[0].equipped_items.is_empty());

    let mut legacy_character =
        serde_json::to_value(&state.character).expect("character should serialize");
    legacy_character
        .as_object_mut()
        .unwrap()
        .remove("equipped_items");
    let restored_character: crate::model::Character =
        serde_json::from_value(legacy_character).expect("legacy character save should load");
    assert!(restored_character.equipped_items.is_empty());

    let mut legacy_corpse =
        serde_json::to_value(&state.corpses[0]).expect("corpse should serialize");
    legacy_corpse
        .as_object_mut()
        .unwrap()
        .remove("equipped_items");
    legacy_corpse.as_object_mut().unwrap().remove("appearance");
    let restored_corpse: crate::model::Corpse =
        serde_json::from_value(legacy_corpse).expect("legacy corpse save should load");
    assert!(restored_corpse.equipped_items.is_empty());
    assert!(restored_corpse.appearance.part_ids.is_empty());
}
