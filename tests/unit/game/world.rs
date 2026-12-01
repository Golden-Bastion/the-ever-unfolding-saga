use super::*;
use crate::model::{WorldGenerationMetadata, WorldMode};
use crate::procedural::{generate_world, place_authored_content, WorldGenerationConfig};

#[test]
fn loaded_equipment_references_are_validated_for_characters_and_corpses() {
    let mut state = crate::model::create_new_state(
        "Equipment Validation",
        WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    state.character.inventory.push(crate::model::Item {
        id: 900,
        name: "Iron Sabre".into(),
        description: "A test weapon.".into(),
    });
    state.character.equipped_items = vec![
        crate::model::EquippedItem {
            item_id: 900,
            definition_id: "equipment.item.iron_sabre".into(),
            slot: "weapon".into(),
            character_part_ids: vec!["equipment.layer.iron_sabre".into()],
        },
        crate::model::EquippedItem {
            item_id: 901,
            definition_id: "equipment.item.unknown".into(),
            slot: "weapon".into(),
            character_part_ids: vec!["equipment.layer.unknown".into()],
        },
    ];
    state.corpses.push(crate::model::Corpse {
        id: 902,
        equipped_items: vec![crate::model::EquippedItem {
            item_id: 903,
            definition_id: "equipment.item.missing".into(),
            slot: "headgear".into(),
            character_part_ids: vec!["equipment.layer.missing".into()],
        }],
        ..Default::default()
    });

    let warnings = validate_loaded_state(&state);

    assert!(warnings.iter().any(|warning| {
        warning.contains("character equipment references missing inventory item 901")
    }));
    assert!(warnings.iter().any(|warning| {
        warning.contains("character has more than one equipped item in slot weapon")
    }));
    assert!(warnings.iter().any(|warning| {
        warning.contains("corpse 902 equipment references missing inventory item 903")
    }));
}

#[test]
fn generated_world_bootstrap_populates_generated_entities() {
    let content = load_campaign_content();
    let seed = 9090;
    let config = WorldGenerationConfig::default();
    let mut world = generate_world("Test", seed, config);
    world.mode = WorldMode::New;
    world.generation = Some(WorldGenerationMetadata {
        seed,
        region_count: config.region_count,
        location_count: config.location_count,
        extra_edges: config.extra_edges,
        geography_ruleset_version: crate::geography::GEOGRAPHY_RULESET_VERSION,
    });
    place_authored_content(&mut world, &content);
    let character = world.spawn_character("Tester".into(), "Warden".into());
    let mut state = GameState {
        world,
        character,
        threat: Default::default(),
        corpses: Vec::new(),
        factions: Vec::new(),
        npcs: Vec::new(),
        quests: Vec::new(),
        last_announced_location_id: None,
        rng_state: 0,
        campaign_content: Some(content),
    };

    let report = bootstrap_campaign_content(&mut state);
    assert!(report.factions_added > 0);
    assert!(report.npcs_added > 0);
    assert!(state
        .npcs
        .iter()
        .all(|npc| state.world.location_by_id(npc.location_id).is_some()));
}

#[test]
fn authored_claims_are_seeded_and_reconciled_into_existing_npcs() {
    let mut state = crate::model::create_new_state(
        "Claim Seeding",
        WorldMode::New,
        "Tester".into(),
        "Wanderer".into(),
    );
    bootstrap_campaign_content(&mut state);
    let bram = state
        .npcs
        .iter_mut()
        .find(|npc| npc.name == "Bram")
        .expect("base NPC seeded");
    assert_eq!(bram.knowledge_claims.len(), 1);
    assert_eq!(bram.content_id.as_deref(), Some("npc.bram"));
    bram.knowledge_claims.clear();
    bram.content_id = None;
    bootstrap_campaign_content(&mut state);
    let bram = state.npcs.iter().find(|npc| npc.name == "Bram").unwrap();
    assert_eq!(bram.knowledge_claims.len(), 1);
    assert_eq!(bram.content_id.as_deref(), Some("npc.bram"));
    assert_eq!(
        bram.knowledge_claims[0].id,
        "claim.bram.ashen_gate.track_direction"
    );
}

#[test]
fn legacy_npc_and_character_records_default_missing_knowledge_claims() {
    let state = crate::model::create_new_state(
        "Legacy Claims",
        WorldMode::New,
        "Tester".into(),
        "Wanderer".into(),
    );
    let mut state = state;
    bootstrap_campaign_content(&mut state);
    let npc = state.npcs.first().expect("base NPC exists");
    let mut npc_json = serde_json::to_value(npc).unwrap();
    npc_json.as_object_mut().unwrap().remove("knowledge_claims");
    npc_json.as_object_mut().unwrap().remove("content_id");
    let restored_npc: crate::model::Npc =
        serde_json::from_value(npc_json).expect("legacy NPC should load");
    assert!(restored_npc.knowledge_claims.is_empty());
    assert!(restored_npc.content_id.is_none());

    let mut character_json = serde_json::to_value(&state.character).unwrap();
    character_json
        .as_object_mut()
        .unwrap()
        .remove("known_knowledge_claims");
    let restored_character: crate::model::Character =
        serde_json::from_value(character_json).expect("legacy character should load");
    assert!(restored_character.known_knowledge_claims.is_empty());
}

#[test]
fn generated_bootstrap_is_idempotent() {
    let content = load_campaign_content();
    let seed = 9091;
    let config = WorldGenerationConfig::default();
    let mut world = generate_world("Test", seed, config);
    world.mode = WorldMode::New;
    world.generation = Some(WorldGenerationMetadata {
        seed,
        region_count: config.region_count,
        location_count: config.location_count,
        extra_edges: config.extra_edges,
        geography_ruleset_version: crate::geography::GEOGRAPHY_RULESET_VERSION,
    });
    place_authored_content(&mut world, &content);
    let character = world.spawn_character("Tester".into(), "Warden".into());
    let mut state = GameState {
        world,
        character,
        threat: Default::default(),
        corpses: Vec::new(),
        factions: Vec::new(),
        npcs: Vec::new(),
        quests: Vec::new(),
        last_announced_location_id: None,
        rng_state: 0,
        campaign_content: Some(content),
    };

    let first = bootstrap_campaign_content(&mut state);
    let counts = (state.factions.len(), state.npcs.len());
    let second = bootstrap_campaign_content(&mut state);
    assert!(first.factions_added > 0);
    assert!(first.npcs_added > 0);
    assert_eq!((second.factions_added, second.npcs_added), (0, 0));
    assert_eq!(counts, (state.factions.len(), state.npcs.len()));
}
