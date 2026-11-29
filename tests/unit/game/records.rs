use super::*;
use crate::content::{CharacterPartContent, CharacterPartSelection, EquipmentItemContent};
use crate::model::{create_new_state, GameState, Item, WorldMode};

fn add_weapon_mapping(state: &mut GameState, item_name: &str, definition_id: &str, part_id: &str) {
    let content = state
        .campaign_content
        .as_mut()
        .expect("new game should retain campaign content");
    content.character_parts.push(CharacterPartContent {
        id: part_id.into(),
        slot: "weapon".into(),
        selection: CharacterPartSelection::Explicit,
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
    content.equipment_items.push(EquipmentItemContent {
        id: definition_id.into(),
        item_name: item_name.into(),
        slot: "weapon".into(),
        character_part_ids: vec![part_id.into()],
    });
}

fn equipment_state() -> GameState {
    let mut state = create_new_state(
        "Equipment Test",
        WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    add_weapon_mapping(
        &mut state,
        "Ashen Pick",
        "equipment.item.ashen_pick",
        "equipment.layer.ashen_pick",
    );
    add_weapon_mapping(
        &mut state,
        "Iron Sabre",
        "equipment.item.iron_sabre",
        "equipment.layer.iron_sabre",
    );
    for (id, name) in [(701, "Ashen Pick"), (702, "Iron Sabre"), (703, "Old Key")] {
        state.character.inventory.push(Item {
            id,
            name: name.into(),
            description: format!("The {name}."),
        });
    }
    state
}

#[test]
fn inventory_items_are_not_equipped_until_an_explicit_action() {
    let mut state = equipment_state();
    assert!(state.character.equipped_items.is_empty());
    assert!(build_inventory_view(&state)
        .items
        .iter()
        .all(|item| !item.equipped));

    let previous = equip_item(&mut state, 701).expect("authored pick should equip");
    assert_eq!(previous, None);
    assert_eq!(state.character.inventory.len(), 3);
    assert_eq!(state.character.equipped_items.len(), 1);
    assert_eq!(state.character.equipped_items[0].item_id, 701);
    assert_eq!(
        state.character.equipped_items[0].definition_id,
        "equipment.item.ashen_pick"
    );
    assert_eq!(state.character.equipped_items[0].slot, "weapon");
    assert_eq!(
        state.character.equipped_items[0].character_part_ids,
        vec!["equipment.layer.ashen_pick"]
    );

    let inventory = build_inventory_view(&state);
    assert!(
        inventory
            .items
            .iter()
            .find(|item| item.id == 701)
            .unwrap()
            .equipped
    );
    assert!(
        !inventory
            .items
            .iter()
            .find(|item| item.id == 702)
            .unwrap()
            .equipped
    );
    let detail = build_inventory_detail_view(&state, 0).expect("pick detail should resolve");
    assert!(detail.equipped);
    assert_eq!(detail.equipment_slot.as_deref(), Some("weapon"));
}

#[test]
fn equipping_another_item_replaces_the_slot_without_destroying_either_item() {
    let mut state = equipment_state();
    assert_eq!(equip_item(&mut state, 701).unwrap(), None);
    assert_eq!(
        equip_item(&mut state, 702).unwrap(),
        Some("Ashen Pick".to_string())
    );

    assert_eq!(state.character.inventory.len(), 3);
    assert_eq!(
        state
            .character
            .inventory
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>(),
        vec![701, 702, 703]
    );
    assert_eq!(state.character.equipped_items.len(), 1);
    assert_eq!(state.character.equipped_items[0].item_id, 702);
    assert_eq!(
        state.character.equipped_items[0].definition_id,
        "equipment.item.iron_sabre"
    );
    assert!(!state.character.is_item_equipped(701));
    assert!(state.character.is_item_equipped(702));

    assert!(unequip_item(&mut state, 702));
    assert!(state.character.equipped_items.is_empty());
    assert_eq!(state.character.inventory.len(), 3);
    assert!(!unequip_item(&mut state, 702));
}

#[test]
fn unknown_or_non_inventory_items_cannot_be_equipped() {
    let mut state = equipment_state();
    assert!(equip_item(&mut state, 999).is_err());
    assert!(equip_item(&mut state, 703).is_err());
    assert!(state.character.equipped_items.is_empty());
    assert_eq!(state.character.inventory.len(), 3);
}
