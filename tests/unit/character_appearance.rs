use super::*;
use crate::content::CharacterPartContent;

fn part(
    id: &str,
    slot: &str,
    weight: u32,
    layer: i32,
    requires: &[&str],
    excludes: &[&str],
) -> CharacterPartContent {
    CharacterPartContent {
        id: id.into(),
        slot: slot.into(),
        selection: Default::default(),
        asset: format!("characters/parts/{id}.png"),
        spatial_asset: None,
        spatial_placeholder_color: None,
        requires_conditions: Vec::new(),
        excludes_conditions: Vec::new(),
        weight,
        layer,
        requires_tags: requires.iter().map(|tag| (*tag).into()).collect(),
        excludes_tags: excludes.iter().map(|tag| (*tag).into()).collect(),
    }
}

#[test]
fn actor_seed_and_portrait_are_reproducible() {
    let parts = vec![
        part("face.one", "face", 1, 10, &[], &[]),
        part("hair.one", "hair", 1, 20, &[], &[]),
    ];
    let seed = actor_appearance_seed(42, 123);
    assert_eq!(seed, actor_appearance_seed(42, 123));
    assert_eq!(
        generate_character_portrait(&parts, seed, &[]),
        generate_character_portrait(&parts, seed, &[])
    );
}

#[test]
fn portrait_layers_follow_explicit_draw_order() {
    let parts = vec![
        part("hair.one", "hair", 1, 30, &[], &[]),
        part("face.one", "face", 1, 10, &[], &[]),
    ];
    let chosen = generate_character_portrait(&parts, 7, &[]);
    assert_eq!(
        chosen.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        vec!["face.one", "hair.one"]
    );
}

#[test]
fn compatibility_tags_filter_candidates() {
    let parts = vec![
        part("head.bearded", "head", 10, 10, &["bearded"], &[]),
        part("head.clean", "head", 10, 10, &[], &["bearded"]),
    ];
    let tags = vec!["bearded".to_string()];
    let chosen = generate_character_portrait(&parts, 12, &tags);
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].id, "head.bearded");
}

#[test]
fn higher_weight_parts_are_selected_more_often() {
    let parts = vec![
        part("rare", "face", 1, 10, &[], &[]),
        part("common", "face", 9, 10, &[], &[]),
    ];
    let mut rare = 0;
    let mut common = 0;
    for seed in 0..500 {
        match generate_character_portrait(&parts, seed, &[])
            .first()
            .map(|p| p.id.as_str())
        {
            Some("rare") => rare += 1,
            Some("common") => common += 1,
            _ => panic!("one compatible part should be selected"),
        }
    }
    assert!(common > rare * 3, "common={common}, rare={rare}");
}

#[test]
fn incompatible_slots_are_omitted_gracefully() {
    let parts = vec![
        part("face.restricted", "face", 1, 10, &["royal"], &[]),
        part("hair.one", "hair", 1, 20, &[], &[]),
    ];
    let chosen = generate_character_portrait(&parts, 5, &[]);
    assert_eq!(chosen.len(), 1);
    assert_eq!(chosen[0].id, "hair.one");
}

#[test]
fn player_portrait_uses_explicit_part_ids_in_draw_order() {
    let parts = vec![
        part("hair.default", "hair", 1, 20, &[], &[]),
        part("face.default", "face", 1, 10, &[], &[]),
        part("face.player", "face", 1, 10, &[], &[]),
        part("hair.player", "hair", 1, 20, &[], &[]),
    ];
    let chosen = resolve_character_portrait(
        &parts,
        &["hair.player".to_string(), "face.player".to_string()],
    );
    assert_eq!(
        chosen
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["face.player", "hair.player"]
    );
}

#[test]
fn explicit_none_choices_remove_optional_player_slots_and_legacy_saves_still_default() {
    let parts = vec![
        part("body.one", "body", 1, 10, &[], &[]),
        part("headgear.hood", "headgear", 1, 20, &[], &[]),
    ];
    let selected = vec!["body.one".to_string(), appearance_slot_none_id("headgear")];

    let chosen = resolve_character_portrait(&parts, &selected);
    assert_eq!(
        chosen
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one"]
    );

    let legacy = resolve_character_portrait(&parts, &["body.one".to_string()]);
    assert_eq!(
        legacy
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one", "headgear.hood"]
    );

    let previously_saved_none = resolve_character_portrait(
        &parts,
        &[
            "body.one".to_string(),
            "__legacy_none__:headgear".to_string(),
        ],
    );
    assert_eq!(
        previously_saved_none
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one"]
    );
}

#[test]
fn optional_npc_slots_are_sometimes_omitted_but_required_slots_remain() {
    let parts = vec![
        part("body.one", "body", 1, 10, &[], &[]),
        part("headgear.hood", "headgear", 1, 20, &[], &[]),
        part("accessory.scarf", "accessory", 1, 15, &[], &[]),
    ];
    let mut headgear_present = 0;
    let mut headgear_omitted = 0;
    let mut accessory_present = 0;
    let mut accessory_omitted = 0;

    for seed in 0..256 {
        let chosen = generate_character_portrait(&parts, seed, &[]);
        assert!(chosen.iter().any(|layer| layer.slot == "body"));
        if chosen.iter().any(|layer| layer.slot == "headgear") {
            headgear_present += 1;
        } else {
            headgear_omitted += 1;
        }
        if chosen.iter().any(|layer| layer.slot == "accessory") {
            accessory_present += 1;
        } else {
            accessory_omitted += 1;
        }
        assert_eq!(chosen, generate_character_portrait(&parts, seed, &[]));
    }

    assert!(headgear_present > 0 && headgear_omitted > 0);
    assert!(accessory_present > 0 && accessory_omitted > 0);
}

#[test]
fn player_portrait_defaults_and_missing_parts_are_stable() {
    let parts = vec![
        part("hair.z", "hair", 1, 20, &[], &[]),
        part("face.z", "face", 1, 10, &[], &[]),
        part("hair.a", "hair", 0, 20, &[], &[]),
        part("face.a", "face", 1, 10, &[], &[]),
        part("face.tagged", "face", 1, 10, &["royal"], &[]),
    ];
    let defaults = default_character_appearance_ids(&parts);
    assert_eq!(defaults, vec!["face.a", "hair.a"]);
    assert_eq!(
        resolve_character_portrait(&parts, &[]),
        resolve_character_portrait(&parts, &["removed.mod.part".to_string()])
    );
    assert_eq!(
        resolve_character_portrait(&parts, &defaults)
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["face.a", "hair.a"]
    );
}

#[test]
fn spatial_layers_reuse_explicit_player_selection_and_placeholder_defaults() {
    let mut body = part("body.one", "body", 1, 10, &[], &[]);
    body.spatial_placeholder_color = Some([1, 2, 3, 255]);
    body.spatial_asset = Some("spatial/characters/body/base.png".into());
    let parts = vec![body, part("face.one", "face", 1, 20, &[], &[])];
    let layers = resolve_character_spatial_layers(
        &parts,
        &["body.one".to_string(), "face.one".to_string()],
        &[],
    );
    assert_eq!(
        layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one", "face.one"]
    );
    assert_eq!(layers[0].placeholder_color, [1, 2, 3, 255]);
    assert_eq!(
        layers[0].asset.as_deref(),
        Some("spatial/characters/body/base.png")
    );
    assert_ne!(layers[1].placeholder_color, [1, 2, 3, 255]);
    assert!(layers[1].asset.is_none());
}

#[test]
fn spatial_npc_layers_are_deterministic_and_reuse_the_portrait_selection() {
    let parts = vec![
        part("body.one", "body", 1, 10, &[], &[]),
        part("face.one", "face", 1, 20, &[], &[]),
        part("headgear.one", "headgear", 1, 30, &[], &[]),
    ];
    let first = generate_character_spatial_layers(&parts, 1234, &[], &[]);
    let second = generate_character_spatial_layers(&parts, 1234, &[], &[]);
    assert_eq!(first, second);
    assert_eq!(
        first
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        generate_character_portrait(&parts, 1234, &[])
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn condition_overlays_follow_authoritative_condition_names_and_can_be_removed() {
    let mut wound = part("condition.wound", "condition_wound", 1, 40, &[], &[]);
    wound.selection = crate::content::CharacterPartSelection::Condition;
    wound.requires_conditions = vec!["Wounded".into()];
    let parts = vec![part("body.one", "body", 1, 10, &[], &[]), wound];
    let healthy = resolve_character_spatial_layers(&parts, &["body.one".into()], &[]);
    assert_eq!(
        healthy
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one"]
    );
    let injured =
        resolve_character_spatial_layers(&parts, &["body.one".into()], &["Wounded".into()]);
    assert_eq!(
        injured
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one", "condition.wound"]
    );
}

#[test]
fn condition_overlays_do_not_change_portrait_appearance_selection() {
    let mut wound = part("condition.wound", "condition_wound", 1, 40, &[], &[]);
    wound.selection = crate::content::CharacterPartSelection::Condition;
    wound.requires_conditions = vec!["Wounded".into()];
    let parts = vec![part("body.one", "body", 1, 10, &[], &[]), wound];
    let portrait = generate_character_portrait(&parts, 55, &[]);
    assert_eq!(
        portrait
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one"]
    );
}

#[test]
fn explicit_spatial_parts_are_never_randomized() {
    let mut weapon = part("weapon.sword", "weapon", 1, 50, &[], &[]);
    weapon.selection = crate::content::CharacterPartSelection::Explicit;
    let parts = vec![part("body.one", "body", 1, 10, &[], &[]), weapon];
    let generated = generate_character_portrait(&parts, 9, &[]);
    assert_eq!(
        generated
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one"]
    );
    let explicitly_selected =
        resolve_character_spatial_layers(&parts, &["body.one".into(), "weapon.sword".into()], &[]);
    assert_eq!(
        explicitly_selected
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one", "weapon.sword"]
    );
}

#[test]
fn spatial_only_anatomy_is_deterministic_and_does_not_change_portraits() {
    let mut arms = part("spatial.arms.base", "arms", 1, 5, &[], &[]);
    arms.selection = crate::content::CharacterPartSelection::SpatialAppearance;
    arms.asset.clear();
    let mut legs = part("spatial.legs.base", "legs", 1, 5, &[], &[]);
    legs.selection = crate::content::CharacterPartSelection::SpatialAppearance;
    legs.asset.clear();
    let mut alternate_arms = arms.clone();
    alternate_arms.id = "spatial.arms.variant".into();
    let parts = vec![
        part("body.one", "body", 1, 10, &[], &[]),
        part("face.one", "face", 1, 20, &[], &[]),
        arms,
        alternate_arms,
        legs,
    ];

    let portrait = generate_character_portrait(&parts, 77, &[]);
    let portrait_parts = [
        part("body.one", "body", 1, 10, &[], &[]),
        part("face.one", "face", 1, 20, &[], &[]),
    ];
    let portrait_without_spatial_parts = generate_character_portrait(&portrait_parts, 77, &[]);
    assert_eq!(portrait, portrait_without_spatial_parts);
    assert_eq!(
        portrait
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["body.one", "face.one"]
    );

    let first = generate_character_spatial_layers(&parts, 77, &[], &[]);
    let second = generate_character_spatial_layers(&parts, 77, &[], &[]);
    assert_eq!(first, second);
    assert_eq!(first.len(), 4);
    assert!(first.iter().any(|layer| {
        layer.slot == "arms"
            && ["spatial.arms.base", "spatial.arms.variant"].contains(&layer.id.as_str())
    }));
    assert!(first.iter().any(|layer| layer.id == "spatial.legs.base"));
    assert!(first.iter().any(|layer| layer.id == "body.one"));
    assert!(first.iter().any(|layer| layer.id == "face.one"));
}

#[test]
fn player_defaults_and_explicit_ids_include_spatial_only_anatomy() {
    let mut arms = part("spatial.arms.base", "arms", 1, 5, &[], &[]);
    arms.selection = crate::content::CharacterPartSelection::SpatialAppearance;
    arms.asset.clear();
    let mut legs = part("spatial.legs.base", "legs", 1, 5, &[], &[]);
    legs.selection = crate::content::CharacterPartSelection::SpatialAppearance;
    legs.asset.clear();
    let parts = vec![
        part("body.one", "body", 1, 10, &[], &[]),
        arms.clone(),
        legs.clone(),
    ];

    let defaults = default_character_appearance_ids(&parts);
    assert_eq!(
        defaults,
        vec![
            "body.one".to_string(),
            "spatial.arms.base".to_string(),
            "spatial.legs.base".to_string(),
        ]
    );
    let mut alternate_arms = arms.clone();
    alternate_arms.id = "spatial.arms.variant".into();
    let parts = vec![
        part("body.one", "body", 1, 10, &[], &[]),
        arms,
        alternate_arms,
        legs,
    ];
    let selected = vec![
        "body.one".into(),
        "spatial.arms.variant".into(),
        "spatial.legs.base".into(),
    ];
    let layers = resolve_character_spatial_layers(&parts, &selected, &[]);
    assert_eq!(
        layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["spatial.arms.variant", "spatial.legs.base", "body.one"]
    );
    assert!(layers
        .iter()
        .filter(|layer| layer.slot == "arms" || layer.slot == "legs")
        .all(|layer| layer.asset.is_none()));

    let legacy_layers = resolve_character_spatial_layers(&parts, &["body.one".into()], &[]);
    assert!(legacy_layers
        .iter()
        .any(|layer| layer.id == "spatial.arms.base"));
    assert!(legacy_layers
        .iter()
        .any(|layer| layer.id == "spatial.legs.base"));
}

#[test]
fn equipped_spatial_only_layers_keep_stable_ids_and_placeholders_without_mod_assets() {
    let mut weapon = part("equipment.layer.ashen_pick", "weapon", 1, 45, &[], &[]);
    weapon.selection = crate::content::CharacterPartSelection::Explicit;
    weapon.asset.clear();
    weapon.spatial_placeholder_color = Some([147, 139, 119, 255]);
    let mut mask = part(
        "equipment.layer.stagebound_mask",
        "headgear",
        1,
        50,
        &[],
        &[],
    );
    mask.selection = crate::content::CharacterPartSelection::Explicit;
    mask.asset.clear();
    mask.spatial_placeholder_color = Some([93, 101, 111, 255]);
    let parts = vec![part("body.one", "body", 1, 10, &[], &[]), weapon, mask];
    let equipped = vec![
        crate::model::EquippedItem {
            item_id: 42,
            definition_id: "equipment.item.ashen_pick".into(),
            slot: "weapon".into(),
            character_part_ids: vec!["equipment.layer.ashen_pick".into()],
        },
        crate::model::EquippedItem {
            item_id: 43,
            definition_id: "equipment.item.stagebound_mask".into(),
            slot: "headgear".into(),
            character_part_ids: vec!["equipment.layer.stagebound_mask".into()],
        },
    ];
    let part_ids = character_spatial_part_ids(&["body.one".into()], &equipped);
    assert_eq!(
        part_ids,
        vec![
            "body.one",
            "equipment.layer.ashen_pick",
            "equipment.layer.stagebound_mask"
        ]
    );
    let snapshot =
        snapshot_character_appearance(&parts, &["body.one".into()], &equipped, &["Wounded".into()]);
    assert_eq!(snapshot.part_ids, part_ids);
    assert_eq!(snapshot.condition_names, vec!["Wounded"]);
    assert_eq!(
        snapshot
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            "body.one",
            "equipment.layer.ashen_pick",
            "equipment.layer.stagebound_mask"
        ]
    );
    let restored_without_mod_content = resolve_character_spatial_snapshot_layers(&[], &snapshot);
    assert_eq!(
        restored_without_mod_content
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            "body.one",
            "equipment.layer.ashen_pick",
            "equipment.layer.stagebound_mask"
        ]
    );

    let replacement_body = part("body.new_catalogue_default", "body", 1, 10, &[], &[]);
    let updated_catalogue = vec![replacement_body, parts[1].clone(), parts[2].clone()];
    let restored_with_changed_catalogue =
        resolve_character_spatial_snapshot_layers(&updated_catalogue, &snapshot);
    assert_eq!(
        restored_with_changed_catalogue
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            "body.one",
            "equipment.layer.ashen_pick",
            "equipment.layer.stagebound_mask"
        ],
        "a corpse must keep the exact layers recorded at death rather than adopting new defaults"
    );
    let missing_body = restored_with_changed_catalogue
        .iter()
        .find(|layer| layer.id == "body.one")
        .expect("the former body layer should remain represented");
    assert!(missing_body.asset.is_none());
    assert_eq!(
        restored_without_mod_content
            .iter()
            .find(|layer| layer.id == "equipment.layer.ashen_pick")
            .unwrap()
            .placeholder_color,
        [147, 139, 119, 255]
    );
}
