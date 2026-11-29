use crate::game::state_effects;
use crate::model::{EquippedItem, GameState, Quest};
use crate::presentation::{
    CharacterView, InventoryDetailView, InventoryView, ItemView, QuestLogView, QuestObjectiveView,
    QuestView,
};

fn character_view(state: &GameState) -> CharacterView {
    CharacterView {
        name: state.character.name.clone(),
        title: state.character.title.clone(),
        hp: state.character.hp,
        max_hp: state.character.max_hp,
    }
}

fn item_view(item: &crate::model::Item, equipped: bool) -> ItemView {
    ItemView {
        id: item.id,
        name: item.name.clone(),
        description: item.description.clone(),
        equipped,
    }
}

pub(crate) fn build_inventory_view(state: &GameState) -> InventoryView {
    InventoryView {
        character: character_view(state),
        items: state
            .character
            .inventory
            .iter()
            .map(|item| item_view(item, state.character.is_item_equipped(item.id)))
            .collect(),
    }
}

pub(crate) fn equip_item(state: &mut GameState, item_id: u64) -> Result<Option<String>, String> {
    let item = state
        .character
        .inventory
        .iter()
        .find(|item| item.id == item_id)
        .ok_or_else(|| "That item is no longer in your inventory.".to_string())?;
    let definition = state
        .campaign_content
        .as_ref()
        .and_then(|content| {
            content
                .equipment_items
                .iter()
                .find(|definition| definition.item_name == item.name)
        })
        .ok_or_else(|| "This item has no authored equipment mapping.".to_string())?;
    let equipment = EquippedItem {
        item_id,
        definition_id: definition.id.clone(),
        slot: definition.slot.clone(),
        character_part_ids: definition.character_part_ids.clone(),
    };
    let previous = state
        .character
        .equip_item(equipment)
        .map_err(|error| error.to_string())?;
    Ok(previous.and_then(|old| {
        state
            .character
            .inventory
            .iter()
            .find(|item| item.id == old.item_id)
            .map(|item| item.name.clone())
    }))
}

pub(crate) fn unequip_item(state: &mut GameState, item_id: u64) -> bool {
    state.character.unequip_item(item_id)
}

pub(crate) fn build_inventory_detail_view(
    state: &GameState,
    selected: usize,
) -> Option<InventoryDetailView> {
    let item = state.character.inventory.get(selected)?;
    let equipped = state
        .character
        .equipped_items
        .iter()
        .find(|equipped| equipped.item_id == item.id);
    let equipment_slot = equipped
        .map(|equipped| equipped.slot.clone())
        .or_else(|| {
            state
                .campaign_content
                .as_ref()
                .and_then(|content| {
                    content
                        .equipment_items
                        .iter()
                        .find(|definition| definition.item_name == item.name)
                })
                .map(|definition| definition.slot.clone())
        });
    Some(InventoryDetailView {
        item: item_view(item, equipped.is_some()),
        position: selected + 1,
        total: state.character.inventory.len(),
        art: state
            .campaign_content
            .as_ref()
            .and_then(|content| content.item_art_for(&item.name))
            .map(str::to_string),
        equipment_slot,
        equipped: equipped.is_some(),
    })
}

fn build_quest_view(quest: &Quest, tracked: bool) -> QuestView {
    let status = if quest.completed {
        "COMPLETED"
    } else if quest_is_ready(quest) {
        "READY"
    } else {
        "ACTIVE"
    };
    let objectives = quest
        .objectives
        .iter()
        .map(|objective| QuestObjectiveView {
            label: objective.display_label(),
            progress: objective.progress,
            required: objective.required,
            completed: objective.completed,
        })
        .collect();
    QuestView {
        id: quest.id,
        tracked: tracked && quest.offered && !quest.completed,
        title: quest.title.clone(),
        description: quest.description.clone(),
        objectives,
        status: status.to_string(),
        completed: quest.completed,
        reward_claimed: quest.reward_claimed,
        reward_item_name: (!quest.reward_item_name.trim().is_empty())
            .then(|| quest.reward_item_name.clone()),
    }
}

pub(crate) fn build_quest_log_view(state: &GameState) -> QuestLogView {
    QuestLogView {
        character: character_view(state),
        quests: state
            .quests
            .iter()
            .filter(|quest| quest.offered || quest.completed)
            .map(|quest| {
                build_quest_view(quest, state.character.tracked_quest_id == Some(quest.id))
            })
            .collect(),
    }
}

pub(crate) fn build_quest_view_for(state: &GameState, quest_index: usize) -> Option<QuestView> {
    let quest = state
        .quests
        .iter()
        .filter(|quest| quest.offered || quest.completed)
        .nth(quest_index)?;
    Some(build_quest_view(
        quest,
        state.character.tracked_quest_id == Some(quest.id),
    ))
}

fn quest_is_ready(quest: &Quest) -> bool {
    !quest.completed
        && !quest.objectives.is_empty()
        && quest.objectives.iter().all(|objective| objective.completed)
}

pub(crate) fn record_journal_note(state: &mut GameState, note: &str) -> bool {
    if note.is_empty() {
        return false;
    }
    state.character.notes.push(note.to_string());
    state_effects::advance_time(state, 1);
    state.character.turn += 1;
    let character_name = state.character.display_name();
    state.world.record_history(
        state.character.turn,
        format!("{} noted: {}", character_name, note),
    );
    true
}

#[cfg(test)]
#[path = "../../tests/unit/game/records.rs"]
mod tests;
