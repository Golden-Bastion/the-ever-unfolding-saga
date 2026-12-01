use super::{build_character_sheet_view, record_deduction};
use crate::model::{create_new_state, Condition, Faction, WorldMode};

#[test]
fn character_sheet_view_resolves_only_the_current_characters_known_evidence() {
    let mut state = create_new_state(
        "Evidence Journal",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let evidence = state
        .campaign_content
        .as_ref()
        .and_then(|content| {
            content
                .world
                .locations
                .iter()
                .flat_map(|location| location.spatial_discoveries.iter())
                .next()
        })
        .expect("base campaign should contain authored spatial evidence")
        .clone();
    state.character.record_evidence(evidence.id.clone());
    state.character.notes.push("A note in my own words.".into());

    let view = build_character_sheet_view(&state);

    assert_eq!(view.evidence.len(), 1);
    assert_eq!(view.evidence[0].id, evidence.id);
    assert_eq!(view.evidence[0].title, evidence.title);
    assert_eq!(view.evidence[0].description, evidence.description);
    assert_eq!(view.notes, state.character.notes);
    assert!(view
        .notes
        .iter()
        .any(|note| note == "A note in my own words."));
}

#[test]
fn casebook_offers_only_supported_manual_deductions_and_records_them_per_character() {
    let mut state = create_new_state(
        "Casebook",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let evidence_ids = state
        .campaign_content
        .as_ref()
        .unwrap()
        .world
        .locations
        .iter()
        .flat_map(|location| location.spatial_discoveries.iter())
        .map(|discovery| discovery.id.clone())
        .collect::<Vec<_>>();
    assert!(state.character.known_conclusion_ids.is_empty());
    assert!(build_character_sheet_view(&state)
        .available_deductions
        .is_empty());

    let content = state.campaign_content.as_mut().unwrap();
    content.deductions = vec![
        crate::content::definitions::DeductionContent {
            id: "deduction.test.valid".into(),
            title: "A supported conclusion".into(),
            description: "The evidence supports this.".into(),
            requires_evidence: evidence_ids.iter().take(2).cloned().collect(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
            requires_claims: Vec::new(),
            requires_any_claims: Vec::new(),
        },
        crate::content::definitions::DeductionContent {
            id: "deduction.test.locked".into(),
            title: "A later conclusion".into(),
            description: "This needs the first conclusion.".into(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: vec!["deduction.test.valid".into()],
            requires_claims: Vec::new(),
            requires_any_claims: Vec::new(),
        },
    ];
    let view = build_character_sheet_view(&state);
    assert!(view.available_deductions.is_empty());

    state.character.record_evidence(evidence_ids[0].clone());
    state.character.record_evidence(evidence_ids[1].clone());
    let view = build_character_sheet_view(&state);
    assert_eq!(view.available_deductions.len(), 1);
    assert_eq!(view.available_deductions[0].id, "deduction.test.valid");
    assert!(record_deduction(&mut state, "deduction.test.valid"));
    assert!(!record_deduction(&mut state, "deduction.test.valid"));

    let view = build_character_sheet_view(&state);
    assert_eq!(view.known_conclusions.len(), 1);
    assert_eq!(view.known_conclusions[0].title, "A supported conclusion");
    assert_eq!(view.available_deductions.len(), 1);
    assert_eq!(view.available_deductions[0].id, "deduction.test.locked");
}

#[test]
fn authored_conflicting_claims_require_both_accounts_and_physical_evidence() {
    let mut state = create_new_state(
        "Claim-Gated Deduction",
        WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    crate::game::world::bootstrap_campaign_content(&mut state);
    state.character.record_evidence("poi.ashen_gate.dead_road");
    let deduction_id = "deduction.ashen_gate.track_direction";
    assert!(!build_character_sheet_view(&state)
        .available_deductions
        .iter()
        .any(|deduction| deduction.id == deduction_id));

    let claims = state
        .npcs
        .iter()
        .filter(|npc| npc.name == "Bram" || npc.name == "Mira")
        .map(|npc| {
            (
                npc.id,
                npc.content_id.clone(),
                npc.name.clone(),
                npc.knowledge_claims[0].clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(claims.len(), 2);
    for (index, (source_id, source_content_id, source_name, claim)) in
        claims.into_iter().enumerate()
    {
        assert!(state
            .character
            .record_knowledge_claim(crate::model::CollectedKnowledgeClaim {
                claim,
                source_npc_id: source_id,
                source_npc_content_id: source_content_id,
                source_npc_name: source_name,
                collected_at_minute: index as u64 + 1,
            }));
        let view = build_character_sheet_view(&state);
        let available = view
            .available_deductions
            .iter()
            .find(|deduction| deduction.id == deduction_id);
        if index == 0 {
            assert!(
                available.is_none(),
                "both conflicting accounts are required"
            );
        } else {
            let available = available.expect("evidence and both accounts unlock the conclusion");
            assert!(available
                .supporting_findings
                .iter()
                .any(|finding| finding == "Dead Road"));
            assert!(available
                .supporting_findings
                .iter()
                .any(|finding| finding.contains("The marks begin at the gate")));
            assert!(available
                .supporting_findings
                .iter()
                .any(|finding| finding.contains("From the market end")));
        }
    }
    assert!(record_deduction(&mut state, deduction_id));
    assert!(state.character.knows_conclusion(deduction_id));
}

#[test]
fn casebook_groups_collected_claims_by_subject_and_keeps_source_metadata() {
    let mut state = create_new_state(
        "Claim Casebook",
        WorldMode::New,
        "Ash".into(),
        "Wanderer".into(),
    );
    crate::game::world::bootstrap_campaign_content(&mut state);
    let sources = state
        .npcs
        .iter()
        .filter(|npc| npc.name == "Bram" || npc.name == "Mira")
        .collect::<Vec<_>>();
    for (npc, day) in sources
        .into_iter()
        .map(|npc| (npc, if npc.name == "Bram" { 1_u64 } else { 2_u64 }))
    {
        let claim = npc.knowledge_claims[0].clone();
        assert!(state
            .character
            .record_knowledge_claim(crate::model::CollectedKnowledgeClaim {
                claim,
                source_npc_id: npc.id,
                source_npc_content_id: npc.content_id.clone(),
                source_npc_name: npc.name.clone(),
                collected_at_minute: day * 1_440,
            }));
    }
    let view = build_character_sheet_view(&state);
    assert_eq!(view.knowledge_claims.len(), 2);
    assert_eq!(
        view.knowledge_claims[0].subject_id,
        view.knowledge_claims[1].subject_id
    );
    assert_eq!(
        view.knowledge_claims[0].subject_title,
        "Direction of the Ashen Gate tracks"
    );
    assert!(view
        .knowledge_claims
        .iter()
        .any(|claim| claim.source_npc_name == "Bram" && claim.collected_day == 2));
    assert!(view
        .knowledge_claims
        .iter()
        .any(|claim| claim.source_npc_name == "Mira" && claim.collected_day == 3));
    let successor = crate::model::Character::new(
        999,
        "Successor".into(),
        "Wanderer".into(),
        state.character.location_id,
    );
    assert!(successor.known_knowledge_claims.is_empty());
}

#[test]
fn character_sheet_view_preserves_derived_character_data() {
    let mut state = create_new_state(
        "Test World",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    state.character.level = 3;
    state.character.experience = 27;
    state.character.hp = 8;
    state.character.attributes.might = 4;
    state.character.conditions = vec![Condition {
        name: "Wounded".to_string(),
        remaining: 2,
        penalty: -1,
        bonus: 0,
    }];
    let mut faction = Faction::new(20, "Wardens");
    faction.reputation = 5;
    faction.memory = vec![
        "A debt remembered.".to_string(),
        "[authored anchor] Wardens are anchored in the northern reach.".to_string(),
        "[generated relationship] alliance with the Ashen Court.".to_string(),
        "A generated faction shaped by a harsh mountain region.".to_string(),
    ];
    state.factions.push(faction);

    let view = build_character_sheet_view(&state);

    assert_eq!(view.character.display_name(), "Ash the Wanderer");
    assert_eq!(view.level, 3);
    assert_eq!(view.experience, 27);
    assert_eq!(view.next_level_experience, 150);
    assert_eq!(view.attributes.might, 4);
    assert_eq!(view.attributes.effective_might, 3);
    assert_eq!(view.conditions[0].remaining, 2);
    assert_eq!(view.factions[0].reputation, 5);
    assert_eq!(view.factions[0].memories, vec!["A debt remembered."]);
    assert_eq!(state.factions[0].memory.len(), 4);
}

#[test]
fn casebook_view_shows_witness_reports_with_source_and_observation_day() {
    let mut state = create_new_state(
        "Witness Casebook",
        WorldMode::New,
        "Ash".to_string(),
        "Wanderer".to_string(),
    );
    let report = crate::model::WitnessReport {
        id: "witness.encounter_defeated.casebook".into(),
        witness_npc_id: 900,
        witness_name: "Mara the Keeper".into(),
        source: crate::model::WitnessReportSource::DirectSight,
        observed_at_minute: 1_620,
        event: crate::model::WitnessedEvent::EncounterDefeated {
            encounter_id: "encounter.casebook".into(),
            player_name: state.character.display_name(),
            enemy_name: "Ash Marauder".into(),
            location_id: state.character.location_id,
            location_name: "Ashen Gate".into(),
        },
    };
    assert!(state.character.record_witness_report(report));
    let view = build_character_sheet_view(&state);
    assert_eq!(view.witness_reports.len(), 1);
    assert_eq!(view.witness_reports[0].witness_name, "Mara the Keeper");
    assert_eq!(view.witness_reports[0].source_label, "Direct sight");
    assert_eq!(view.witness_reports[0].observed_day, 2);
    assert_eq!(
        view.witness_reports[0].summary,
        "Ash the Wanderer defeated Ash Marauder at Ashen Gate."
    );
}
