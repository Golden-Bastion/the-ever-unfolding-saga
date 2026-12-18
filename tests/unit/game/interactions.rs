use super::*;
use crate::model::{create_new_state, WorldMode};

#[test]
fn authored_claims_are_shared_explicitly_and_keep_their_provenance() {
    let mut state = create_new_state(
        "Claim Conversation",
        WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    crate::game::world::bootstrap_campaign_content(&mut state);
    state.world.time_points = 6;
    let mira_index = state
        .npcs
        .iter()
        .position(|npc| npc.name == "Mira")
        .expect("Mira seeded");
    let mira_id = state.npcs[mira_index].id;
    let view = build_conversation_view(&state, mira_index);
    let choice = view
        .knowledge_claim_choice
        .expect("Mira has an authored account");
    assert_eq!(view.options[choice], "Ask about their accounts");
    assert!(state.character.known_knowledge_claims.is_empty());
    let messages = perform_conversation_choice(&mut state, mira_id, choice);
    assert_eq!(state.character.known_knowledge_claims.len(), 1);
    let record = &state.character.known_knowledge_claims[0];
    assert_eq!(record.source_npc_id, mira_id);
    assert_eq!(record.source_npc_content_id.as_deref(), Some("npc.mira"));
    assert_eq!(record.source_npc_name, "Mira");
    assert_eq!(record.claim.subject_id, "case.ashen_gate.track_direction");
    assert_eq!(
        record.claim.basis,
        crate::model::KnowledgeClaimBasis::Inference
    );
    assert!(record.collected_at_minute > 0);
    assert!(messages
        .iter()
        .any(|message| message.contains("personal inference")));
    assert!(build_conversation_view(&state, mira_index)
        .knowledge_claim_choice
        .is_none());
}

#[test]
fn conversation_choice_advances_character_turn() {
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let location_id = state.character.location_id;
    let npc_id = state.world.allocate_id();
    let mut npc = crate::model::Npc::new(npc_id, "Mara", "Keeper", location_id, None);
    npc.memory.push("The road remembers.".to_string());
    state.npcs.push(npc);
    state.character.attributes.insight = 2;

    assert_eq!(state.character.turn, 0);
    let messages = perform_conversation_choice(&mut state, npc_id, 2);

    assert_eq!(state.character.turn, 1);
    assert!(messages
        .iter()
        .any(|message| message.contains("The road remembers.")));
}

#[test]
fn conversation_memory_skips_internal_metadata_and_uses_the_latest_player_memory() {
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let npc_id = state.world.allocate_id();
    let mut npc =
        crate::model::Npc::new(npc_id, "Mara", "Keeper", state.character.location_id, None);
    npc.memory.push("The road remembers.".to_string());
    npc.memory
        .push("[authored anchor] Mara operates at the old road.".to_string());
    let npc_index = state.npcs.len();
    state.npcs.push(npc);
    state.character.attributes.insight = 2;

    let view = build_conversation_view(&state, npc_index);

    assert_eq!(view.memory.as_deref(), Some("The road remembers."));
    assert!(view
        .options
        .iter()
        .any(|option| option == "Ask what they remember"));
}

#[test]
fn conversation_does_not_offer_internal_metadata_as_a_remembered_event() {
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let mut npc = crate::model::Npc::new(
        state.world.allocate_id(),
        "Mara",
        "Keeper",
        state.character.location_id,
        None,
    );
    npc.memory
        .push("[authored anchor] Mara operates at the old road.".to_string());
    let npc_index = state.npcs.len();
    state.npcs.push(npc);
    state.character.attributes.insight = 2;

    let view = build_conversation_view(&state, npc_index);

    assert_eq!(view.memory, None);
    assert!(!view
        .options
        .iter()
        .any(|option| option == "Ask what they remember"));
}

#[test]
fn dialogue_uses_the_players_selected_portrait_and_keeps_npc_generation_seeded() {
    let mut state = create_new_state(
        "Portrait Test",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let npc_id = state.world.allocate_id();
    let npc_index = state.npcs.len();
    state.npcs.push(crate::model::Npc::new(
        npc_id,
        "Mara",
        "Keeper",
        state.character.location_id,
        None,
    ));
    let parts = vec![
        crate::content::CharacterPartContent {
            id: "face.default".into(),
            slot: "face".into(),
            selection: Default::default(),
            asset: "characters/parts/face-default.png".into(),
            spatial_asset: None,
            spatial_placeholder_color: None,
            requires_conditions: Vec::new(),
            excludes_conditions: Vec::new(),
            weight: 1,
            layer: 10,
            requires_tags: Vec::new(),
            excludes_tags: Vec::new(),
        },
        crate::content::CharacterPartContent {
            id: "face.player".into(),
            slot: "face".into(),
            selection: Default::default(),
            asset: "characters/parts/face-player.png".into(),
            spatial_asset: None,
            spatial_placeholder_color: None,
            requires_conditions: Vec::new(),
            excludes_conditions: Vec::new(),
            weight: 1,
            layer: 10,
            requires_tags: Vec::new(),
            excludes_tags: Vec::new(),
        },
        crate::content::CharacterPartContent {
            id: "hair.default".into(),
            slot: "hair".into(),
            selection: Default::default(),
            asset: "characters/parts/hair-default.png".into(),
            spatial_asset: None,
            spatial_placeholder_color: None,
            requires_conditions: Vec::new(),
            excludes_conditions: Vec::new(),
            weight: 1,
            layer: 20,
            requires_tags: Vec::new(),
            excludes_tags: Vec::new(),
        },
        crate::content::CharacterPartContent {
            id: "hair.player".into(),
            slot: "hair".into(),
            selection: Default::default(),
            asset: "characters/parts/hair-player.png".into(),
            spatial_asset: None,
            spatial_placeholder_color: None,
            requires_conditions: Vec::new(),
            excludes_conditions: Vec::new(),
            weight: 1,
            layer: 20,
            requires_tags: Vec::new(),
            excludes_tags: Vec::new(),
        },
    ];
    state
        .campaign_content
        .as_mut()
        .expect("new games retain campaign content")
        .character_parts = parts.clone();
    state.character.appearance_parts = vec!["face.player".into(), "hair.player".into()];

    let view = build_conversation_view(&state, npc_index);
    assert_eq!(
        view.player_portrait
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        vec!["face.player", "hair.player"]
    );

    let world_seed = state
        .world
        .generation
        .map(|generation| generation.seed)
        .unwrap_or(state.world.id);
    let expected_npc = crate::character_appearance::generate_character_portrait(
        &parts,
        crate::character_appearance::actor_appearance_seed(world_seed, npc_id),
        &[],
    );
    assert_eq!(
        view.npc_portrait
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        expected_npc
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn only_nearby_npcs_with_clear_sight_witness_local_encounter_defeats() {
    let mut state = create_new_state(
        "Witness Test",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let location_id = state.character.location_id;
    let near_id = state.world.allocate_id();
    let far_id = state.world.allocate_id();
    let blocked_id = state.world.allocate_id();
    state.npcs.extend([
        crate::model::Npc::new(near_id, "Mara", "Keeper", location_id, None),
        crate::model::Npc::new(far_id, "Oren", "Scout", location_id, None),
        crate::model::Npc::new(blocked_id, "Vela", "Guide", location_id, None),
    ]);
    let mut map = crate::spatial::generate_local_map(
        71,
        format!("location.{location_id}"),
        crate::spatial::LocalMapConfig::default(),
    );
    map.terrain.fill(crate::spatial::Terrain::Floor);
    map.props.clear();
    map.doors.clear();
    map.points_of_interest.clear();
    map.exits.clear();
    map.interactables.clear();
    assert!(crate::spatial::ensure_spatial_encounter(
        &mut map,
        "encounter.witness.test".into(),
        "Ash Marauder".into(),
        "A hostile figure blocks the way.".into(),
        71,
        3,
        "Marauder Token".into(),
    ));
    let encounter_position = crate::spatial::GridPosition { x: 10, y: 10 };
    map.encounters[0].position = encounter_position;
    let blocked_tile = crate::spatial::GridPosition { x: 10, y: 12 };
    let blocked_index =
        usize::from(blocked_tile.y) * usize::from(map.width) + usize::from(blocked_tile.x);
    map.terrain[blocked_index] = crate::spatial::Terrain::Wall;
    map.interactables.extend([
        crate::spatial::SpatialEntityPlacement {
            entity_id: near_id,
            kind: crate::spatial::SpatialEntityKind::Npc,
            position: crate::spatial::GridPosition { x: 12, y: 10 },
        },
        crate::spatial::SpatialEntityPlacement {
            entity_id: far_id,
            kind: crate::spatial::SpatialEntityKind::Npc,
            position: crate::spatial::GridPosition { x: 25, y: 10 },
        },
        crate::spatial::SpatialEntityPlacement {
            entity_id: blocked_id,
            kind: crate::spatial::SpatialEntityKind::Npc,
            position: crate::spatial::GridPosition { x: 10, y: 14 },
        },
    ]);
    state
        .world
        .spatial_areas
        .push(crate::spatial::SpatialArea::from(map));

    let player_name = state.character.display_name();
    let recorded = record_spatial_encounter_defeat_witnesses(
        &mut state,
        location_id,
        "encounter.witness.test",
        "Ash Marauder",
        &player_name,
        "Ashen Gate",
    );
    assert_eq!(recorded, 1);
    assert_eq!(
        state
            .npcs
            .iter()
            .find(|npc| npc.id == near_id)
            .unwrap()
            .witness_reports
            .len(),
        1
    );
    assert_eq!(
        state
            .npcs
            .iter()
            .find(|npc| npc.id == far_id)
            .unwrap()
            .witness_reports
            .len(),
        0
    );
    assert_eq!(
        state
            .npcs
            .iter()
            .find(|npc| npc.id == blocked_id)
            .unwrap()
            .witness_reports
            .len(),
        0
    );
    assert!(state.character.known_witness_reports.is_empty());
    assert_eq!(
        record_spatial_encounter_defeat_witnesses(
            &mut state,
            location_id,
            "encounter.witness.test",
            "Ash Marauder",
            &player_name,
            "Ashen Gate",
        ),
        0,
        "the same NPC must not record a duplicate observation",
    );

    let npc_index = npc_index_by_id(&state, near_id).expect("witness NPC should remain present");
    let view = build_conversation_view(&state, npc_index);
    assert_eq!(view.witness_report_choice, Some(2));
    assert!(view
        .options
        .iter()
        .any(|option| option == "Ask what they witnessed"));
    let messages = perform_conversation_choice(&mut state, near_id, 2);
    assert!(messages.iter().any(|message| {
        message.contains("I saw Ash the Wanderer defeat Ash Marauder at Ashen Gate")
            && message.contains("direct sight")
    }));
    assert_eq!(state.character.known_witness_reports.len(), 1);
    assert_eq!(
        state.character.known_witness_reports[0].observed_at_minute,
        360
    );
    let updated_index =
        npc_index_by_id(&state, near_id).expect("witness NPC should remain present");
    let updated_view = build_conversation_view(&state, updated_index);
    assert_eq!(updated_view.witness_report_choice, None);
}

#[test]
fn witness_knowledge_stays_with_npc_and_is_not_inherited_without_a_conversation() {
    let mut state = create_new_state(
        "Witness Inheritance",
        WorldMode::New,
        "First Warden".to_string(),
        "Ash Walker".to_string(),
    );
    let location_id = state.character.location_id;
    let npc_id = state.world.allocate_id();
    let report = crate::model::WitnessReport {
        id: "witness.encounter_defeated.test".into(),
        witness_npc_id: npc_id,
        witness_name: "Mara".into(),
        source: crate::model::WitnessReportSource::DirectSight,
        observed_at_minute: 1_620,
        event: crate::model::WitnessedEvent::EncounterDefeated {
            encounter_id: "encounter.test".into(),
            player_name: state.character.display_name(),
            enemy_name: "Ash Marauder".into(),
            location_id,
            location_name: "Ashen Gate".into(),
        },
    };
    let mut npc = crate::model::Npc::new(npc_id, "Mara", "Keeper", location_id, None);
    npc.witness_reports.push(report.clone());
    state.npcs.push(npc);
    assert!(state.character.record_witness_report(report));

    let mut successor = crate::model::create_inherited_state(
        &state,
        "Second Warden".to_string(),
        "Ash Walker".to_string(),
    );
    assert!(successor.character.known_witness_reports.is_empty());
    assert_eq!(
        successor
            .npcs
            .iter()
            .find(|npc| npc.id == npc_id)
            .unwrap()
            .witness_reports
            .len(),
        1
    );
    let npc_index =
        npc_index_by_id(&successor, npc_id).expect("source NPC should survive inheritance");
    let view = build_conversation_view(&successor, npc_index);
    assert_eq!(view.witness_report_choice, Some(2));
    let messages = perform_conversation_choice(&mut successor, npc_id, 2);
    assert!(messages
        .iter()
        .any(|message| message.contains("I saw First Warden")));
    assert_eq!(successor.character.known_witness_reports.len(), 1);
}

#[test]
fn legacy_character_and_npc_saves_default_missing_witness_reports() {
    let state = create_new_state(
        "Legacy Witness Save",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let mut character_value = serde_json::to_value(&state.character).expect("serialize character");
    character_value
        .as_object_mut()
        .unwrap()
        .remove("known_witness_reports");
    let character: crate::model::Character = serde_json::from_value(character_value)
        .expect("legacy character should load without witness reports");
    assert!(character.known_witness_reports.is_empty());

    let npc = crate::model::Npc::new(
        state.world.next_id,
        "Mara",
        "Keeper",
        state.character.location_id,
        None,
    );
    let mut npc_value = serde_json::to_value(&npc).expect("serialize NPC");
    npc_value.as_object_mut().unwrap().remove("witness_reports");
    let npc: crate::model::Npc =
        serde_json::from_value(npc_value).expect("legacy NPC should load without witness reports");
    assert!(npc.witness_reports.is_empty());
}
