//! Renderer-neutral assembly of character illustration parts.
//!
//! NPCs use deterministic weighted selection; the player resolves explicitly
//! selected stable part IDs. Image loading and compositing remain frontend work.

use std::collections::{BTreeMap, HashSet};

use crate::content::CharacterPartContent;
use crate::model::{CharacterAppearanceLayerSnapshot, CharacterAppearanceSnapshot, EquippedItem};
use crate::rng::DeterministicRng;

/// Slots that may deliberately contain no portrait layer. Keep this convention
/// renderer-neutral so NPC generation, character creation, and Character Lab
/// agree on which layers are optional.
pub(crate) fn appearance_slot_has_none_choice(slot: &str) -> bool {
    matches!(slot, "headgear" | "accessory")
}

/// Stable save marker for an explicit empty choice. Missing markers retain the
/// legacy behavior of resolving to the slot's first available part.
pub(crate) fn appearance_slot_none_id(slot: &str) -> String {
    format!("none:irondahl:{slot}")
}

pub(crate) fn appearance_slot_choice_count(slot: &str, part_count: usize) -> usize {
    if part_count == 0 {
        0
    } else {
        part_count
            + if appearance_slot_has_none_choice(slot) {
                1
            } else {
                0
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CharacterPortraitLayer {
    pub id: String,
    pub slot: String,
    pub asset: String,
    pub layer: i32,
}

/// Stable, non-random defaults used for new players and saves created before
/// player appearance selection existed. One valid part is chosen per slot.
pub(crate) fn default_character_appearance_ids(parts: &[CharacterPartContent]) -> Vec<String> {
    let mut selected = selectable_player_parts(parts)
        .values()
        .filter_map(|candidates| candidates.first().map(|part| part.id.clone()))
        .collect::<Vec<_>>();
    selected.extend(
        selectable_spatial_appearance_parts(parts)
            .values()
            .filter_map(|candidates| candidates.first().map(|part| part.id.clone())),
    );
    selected
}

/// Resolve a player's explicitly selected part IDs without invoking NPC portrait
/// generation. Missing IDs fall back to the first valid part in their slot so
/// old saves and saves with unavailable mod content still render consistently.
pub(crate) fn resolve_character_portrait(
    parts: &[CharacterPartContent],
    selected_ids: &[String],
) -> Vec<CharacterPortraitLayer> {
    let selected_ids = selected_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut selected = Vec::new();
    for (slot, candidates) in selectable_player_parts(parts) {
        let none_id = appearance_slot_none_id(&slot);
        let has_none_choice = selected_ids.contains(none_id.as_str())
            || selected_ids.iter().any(|id| {
                id.strip_prefix("__")
                    .and_then(|value| value.strip_suffix(&format!("_none__:{slot}")))
                    .is_some_and(|prefix| !prefix.is_empty())
            });
        if has_none_choice {
            continue;
        }
        let chosen = candidates
            .iter()
            .find(|part| selected_ids.contains(part.id.as_str()))
            .copied()
            .or_else(|| candidates.first().copied());
        let Some(chosen) = chosen else {
            continue;
        };
        selected.push(CharacterPortraitLayer {
            id: chosen.id.clone(),
            slot,
            asset: chosen.asset.clone(),
            layer: chosen.layer,
        });
    }
    for part in parts.iter().filter(|part| {
        part.selection == crate::content::CharacterPartSelection::Explicit
            && selected_ids.contains(part.id.as_str())
            && !part.id.trim().is_empty()
            && !part.asset.trim().is_empty()
    }) {
        selected.push(CharacterPortraitLayer {
            id: part.id.clone(),
            slot: part.slot.clone(),
            asset: part.asset.clone(),
            layer: part.layer,
        });
    }
    selected.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    selected
}

fn selectable_player_parts(
    parts: &[CharacterPartContent],
) -> BTreeMap<String, Vec<&CharacterPartContent>> {
    let mut slots = BTreeMap::<String, Vec<&CharacterPartContent>>::new();
    for part in parts.iter().filter(|part| {
        !part.id.trim().is_empty()
            && !part.asset.trim().is_empty()
            && part.requires_tags.is_empty()
            && part.excludes_tags.is_empty()
            && part.selection == crate::content::CharacterPartSelection::Appearance
            && part.requires_conditions.is_empty()
            && part.excludes_conditions.is_empty()
    }) {
        slots.entry(part.slot.clone()).or_default().push(part);
    }
    for candidates in slots.values_mut() {
        candidates.sort_by(|left, right| left.id.cmp(&right.id));
    }
    slots
}

/// A selected character layer prepared for spatial composition. The portrait
/// asset remains independent from the optional animated atlas; absent atlases
/// are represented by a generated geometric placeholder colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CharacterSpatialLayer {
    pub id: String,
    pub slot: String,
    pub asset: Option<String>,
    pub layer: i32,
    pub placeholder_color: [u8; 4],
}

pub(crate) fn resolve_character_spatial_layers(
    parts: &[CharacterPartContent],
    selected_ids: &[String],
    condition_names: &[String],
) -> Vec<CharacterSpatialLayer> {
    let mut selected = resolve_character_portrait(parts, selected_ids);
    selected.extend(resolve_spatial_appearance(parts, selected_ids));
    selected.extend(resolve_explicit_spatial_parts(parts, selected_ids));
    selected.extend(resolve_condition_overlays(parts, condition_names));
    spatial_layers_from_portrait(parts, selected)
}

pub(crate) fn generate_character_spatial_layers(
    parts: &[CharacterPartContent],
    seed: u64,
    appearance_tags: &[String],
    condition_names: &[String],
) -> Vec<CharacterSpatialLayer> {
    let mut selected = generate_character_portrait(parts, seed, appearance_tags);
    selected.extend(generate_spatial_appearance(
        parts,
        seed ^ 0xD1B5_4A32_D192_ED03,
    ));
    selected.extend(resolve_condition_overlays(parts, condition_names));
    spatial_layers_from_portrait(parts, selected)
}

fn resolve_explicit_spatial_parts(
    parts: &[CharacterPartContent],
    selected_ids: &[String],
) -> Vec<CharacterPortraitLayer> {
    let selected_ids = selected_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    parts
        .iter()
        .filter(|part| {
            part.selection == crate::content::CharacterPartSelection::Explicit
                && part.asset.trim().is_empty()
                && selected_ids.contains(part.id.as_str())
        })
        .map(|part| CharacterPortraitLayer {
            id: part.id.clone(),
            slot: part.slot.clone(),
            asset: String::new(),
            layer: part.layer,
        })
        .collect()
}

fn selectable_spatial_appearance_parts(
    parts: &[CharacterPartContent],
) -> BTreeMap<String, Vec<&CharacterPartContent>> {
    let mut slots = BTreeMap::<String, Vec<&CharacterPartContent>>::new();
    for part in parts.iter().filter(|part| {
        part.selection == crate::content::CharacterPartSelection::SpatialAppearance
            && !part.id.trim().is_empty()
            && part.asset.trim().is_empty()
            && part.weight > 0
            && part.requires_tags.is_empty()
            && part.excludes_tags.is_empty()
            && part.requires_conditions.is_empty()
            && part.excludes_conditions.is_empty()
    }) {
        slots.entry(part.slot.clone()).or_default().push(part);
    }
    for candidates in slots.values_mut() {
        candidates.sort_by(|left, right| left.id.cmp(&right.id));
    }
    slots
}

fn resolve_spatial_appearance(
    parts: &[CharacterPartContent],
    selected_ids: &[String],
) -> Vec<CharacterPortraitLayer> {
    let selected_ids = selected_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    selectable_spatial_appearance_parts(parts)
        .into_iter()
        .filter_map(|(slot, candidates)| {
            let chosen = candidates
                .iter()
                .find(|part| selected_ids.contains(part.id.as_str()))
                .copied()
                .or_else(|| candidates.first().copied())?;
            Some(CharacterPortraitLayer {
                id: chosen.id.clone(),
                slot,
                asset: String::new(),
                layer: chosen.layer,
            })
        })
        .collect()
}

fn generate_spatial_appearance(
    parts: &[CharacterPartContent],
    seed: u64,
) -> Vec<CharacterPortraitLayer> {
    let mut rng = DeterministicRng::new(seed);
    selectable_spatial_appearance_parts(parts)
        .into_iter()
        .filter_map(|(slot, candidates)| {
            let total_weight = candidates.iter().fold(0_u64, |total, part| {
                total.saturating_add(u64::from(part.weight))
            });
            if total_weight == 0 {
                return None;
            }
            let mut draw = rng.next_u64() % total_weight;
            for candidate in &candidates {
                let weight = u64::from(candidate.weight);
                if draw < weight {
                    return Some(CharacterPortraitLayer {
                        id: candidate.id.clone(),
                        slot,
                        asset: String::new(),
                        layer: candidate.layer,
                    });
                }
                draw -= weight;
            }
            None
        })
        .collect()
}

fn resolve_condition_overlays(
    parts: &[CharacterPartContent],
    condition_names: &[String],
) -> Vec<CharacterPortraitLayer> {
    let conditions = condition_names
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut overlays = BTreeMap::<String, CharacterPortraitLayer>::new();
    let mut candidates = parts
        .iter()
        .filter(|part| {
            part.selection == crate::content::CharacterPartSelection::Condition
                && (!part.requires_conditions.is_empty() || !part.excludes_conditions.is_empty())
                && part.weight > 0
                && !part.id.trim().is_empty()
                && !part.asset.trim().is_empty()
                && part.requires_tags.is_empty()
                && part.excludes_tags.is_empty()
                && part
                    .requires_conditions
                    .iter()
                    .all(|condition| conditions.contains(condition.as_str()))
                && part
                    .excludes_conditions
                    .iter()
                    .all(|condition| !conditions.contains(condition.as_str()))
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    for part in candidates {
        overlays
            .entry(part.slot.clone())
            .or_insert_with(|| CharacterPortraitLayer {
                id: part.id.clone(),
                slot: part.slot.clone(),
                asset: part.asset.clone(),
                layer: part.layer,
            });
    }
    let mut overlays = overlays.into_values().collect::<Vec<_>>();
    overlays.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    overlays
}

fn spatial_layers_from_portrait(
    parts: &[CharacterPartContent],
    selected: Vec<CharacterPortraitLayer>,
) -> Vec<CharacterSpatialLayer> {
    let by_id = parts
        .iter()
        .map(|part| (part.id.as_str(), part))
        .collect::<std::collections::HashMap<_, _>>();
    let mut layers = selected
        .into_iter()
        .filter_map(|layer| {
            let part = by_id.get(layer.id.as_str())?;
            Some(CharacterSpatialLayer {
                id: layer.id,
                slot: layer.slot,
                asset: part.spatial_asset.clone(),
                layer: layer.layer,
                placeholder_color: part
                    .spatial_placeholder_color
                    .unwrap_or_else(|| spatial_placeholder_color(&part.slot)),
            })
        })
        .collect::<Vec<_>>();
    layers.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    layers
}

pub(crate) fn spatial_placeholder_color(slot: &str) -> [u8; 4] {
    match slot.to_ascii_lowercase().as_str() {
        "body" | "torso" => [78, 86, 96, 255],
        "arms" | "legs" => [166, 119, 91, 255],
        "face" | "skin" | "head" => [166, 119, 91, 255],
        "hair" => [42, 39, 39, 255],
        "headgear" | "armour" => [93, 101, 111, 255],
        "accessory" | "cloak" => [105, 48, 48, 255],
        "weapon" | "shield" | "equipment" => [147, 139, 119, 255],
        value if value.starts_with("condition") || value.starts_with("injury") => {
            [142, 62, 55, 255]
        }
        _ => [105, 105, 105, 255],
    }
}

pub(crate) fn character_spatial_part_ids(
    appearance_part_ids: &[String],
    equipped_items: &[EquippedItem],
) -> Vec<String> {
    let mut part_ids = appearance_part_ids.to_vec();
    for equipped in equipped_items {
        part_ids.extend(equipped.character_part_ids.iter().cloned());
    }
    part_ids.sort();
    part_ids.dedup();
    part_ids
}

/// Capture only stable identifiers and semantic fallback metadata. Resolved asset
/// references and renderer-owned objects are deliberately not written to saves.
pub(crate) fn snapshot_character_appearance(
    parts: &[CharacterPartContent],
    appearance_part_ids: &[String],
    equipped_items: &[EquippedItem],
    condition_names: &[String],
) -> CharacterAppearanceSnapshot {
    let part_ids = character_spatial_part_ids(appearance_part_ids, equipped_items);
    let layers = resolve_character_spatial_layers(parts, &part_ids, condition_names)
        .into_iter()
        .map(|layer| CharacterAppearanceLayerSnapshot {
            id: layer.id,
            slot: layer.slot,
            layer: layer.layer,
            placeholder_color: layer.placeholder_color,
        })
        .collect();
    CharacterAppearanceSnapshot {
        part_ids,
        condition_names: condition_names.to_vec(),
        layers,
    }
}

/// Resolve current assets by stable ID, but retain a saved geometric placeholder
/// whenever a former layer is no longer present in the active content snapshot.
pub(crate) fn resolve_character_spatial_snapshot_layers(
    parts: &[CharacterPartContent],
    snapshot: &CharacterAppearanceSnapshot,
) -> Vec<CharacterSpatialLayer> {
    let mut layers = snapshot
        .layers
        .iter()
        .map(|saved| {
            let current_part = parts.iter().find(|part| part.id == saved.id);
            CharacterSpatialLayer {
                id: saved.id.clone(),
                slot: saved.slot.clone(),
                asset: current_part.and_then(|part| part.spatial_asset.clone()),
                layer: saved.layer,
                placeholder_color: saved.placeholder_color,
            }
        })
        .collect::<Vec<_>>();
    layers.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    layers
}

pub(crate) fn actor_appearance_seed(world_seed: u64, actor_id: u64) -> u64 {
    let mixed = world_seed ^ actor_id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA076_1D64_78BD_642F;
    DeterministicRng::new(mixed).next_u64()
}

/// Select zero or one compatible part per slot through weighted, deterministic selection.
pub(crate) fn generate_character_portrait(
    parts: &[CharacterPartContent],
    seed: u64,
    appearance_tags: &[String],
) -> Vec<CharacterPortraitLayer> {
    let tags = appearance_tags
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut slots: BTreeMap<String, Vec<&CharacterPartContent>> = BTreeMap::new();

    for part in parts {
        if part.weight == 0
            || part.id.trim().is_empty()
            || part.asset.trim().is_empty()
            || part.selection != crate::content::CharacterPartSelection::Appearance
            || !part.requires_conditions.is_empty()
            || !part.excludes_conditions.is_empty()
        {
            continue;
        }
        slots.entry(part.slot.clone()).or_default().push(part);
    }

    let mut rng = DeterministicRng::new(seed);
    let mut selected = Vec::new();
    for (slot, mut candidates) in slots {
        candidates.retain(|part| {
            part.requires_tags
                .iter()
                .all(|tag| tags.contains(tag.as_str()))
                && part
                    .excludes_tags
                    .iter()
                    .all(|tag| !tags.contains(tag.as_str()))
        });
        candidates.sort_by(|left, right| left.id.cmp(&right.id));
        let total_weight = candidates
            .iter()
            .map(|part| u64::from(part.weight))
            .sum::<u64>();
        if total_weight == 0 {
            continue;
        }
        // One additional unit of weight represents choosing no layer. This is
        // deterministic per actor seed and only applies to the optional slots.
        let none_weight = if appearance_slot_has_none_choice(&slot) {
            1
        } else {
            0
        };
        let selection_weight = total_weight + none_weight;
        let mut draw = rng.next_u64() % selection_weight;
        if draw >= total_weight {
            continue;
        }
        let mut chosen = candidates[0];
        for candidate in candidates {
            let weight = u64::from(candidate.weight);
            if draw < weight {
                chosen = candidate;
                break;
            }
            draw -= weight;
        }
        selected.push(CharacterPortraitLayer {
            id: chosen.id.clone(),
            slot,
            asset: chosen.asset.clone(),
            layer: chosen.layer,
        });
    }

    selected.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.slot.cmp(&right.slot))
            .then_with(|| left.id.cmp(&right.id))
    });
    selected
}

#[cfg(test)]
#[path = "../tests/unit/character_appearance.rs"]
mod tests;
