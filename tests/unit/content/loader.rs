use super::*;

fn valid_event(id: &str) -> EventContent {
    EventContent {
        id: id.into(),
        trigger: "travel_arrival".into(),
        weight: 1,
        chance_percent: Some(100),
        cooldown_turns: None,
        conditions: None,
        effects: vec![EventEffectContent::Pause],
    }
}

fn empty_mod_content() -> CampaignContent {
    let mut content = default_campaign_content();
    content.world.locations.clear();
    content.factions.clear();
    content.npcs.clear();
    content.character_parts.clear();
    content.quests.clear();
    content.deductions.clear();
    content.encounters.clear();
    content.atmospheres.clear();
    content.item_visuals.clear();
    content.equipment_items.clear();
    content.events.clear();
    content
}

#[test]
fn legacy_npc_content_defaults_knowledge_claims_to_empty() {
    let legacy = serde_json::json!({"id":"npc.legacy","name":"Legacy","title":"Keeper","location_name":"Legacy Place"});
    let npc: NpcContent =
        serde_json::from_value(legacy).expect("legacy NPC content should deserialize");
    assert!(npc.knowledge_claims.is_empty());
}

#[test]
fn authored_conflicting_claims_share_a_stable_subject_and_validate() {
    let content = default_campaign_content();
    let bram = content
        .npcs
        .iter()
        .find(|npc| npc.id == "npc.bram")
        .unwrap();
    let mira = content
        .npcs
        .iter()
        .find(|npc| npc.id == "npc.mira")
        .unwrap();
    assert_eq!(
        bram.knowledge_claims[0].subject_id,
        mira.knowledge_claims[0].subject_id
    );
    assert_ne!(
        bram.knowledge_claims[0].statement,
        mira.knowledge_claims[0].statement
    );
    assert!(content.validate().is_empty(), "{:?}", content.validate());
}

#[test]
fn knowledge_claim_validation_rejects_duplicate_ids_and_unattributed_hearsay() {
    let mut content = default_campaign_content();
    let claim = content
        .npcs
        .iter()
        .find(|npc| npc.id == "npc.bram")
        .unwrap()
        .knowledge_claims[0]
        .clone();
    let mut hearsay = claim.clone();
    hearsay.id = "claim.test.hearsay".into();
    hearsay.basis = crate::model::KnowledgeClaimBasis::Hearsay;
    hearsay.attribution = None;
    let mira = content
        .npcs
        .iter_mut()
        .find(|npc| npc.id == "npc.mira")
        .unwrap();
    mira.knowledge_claims.push(hearsay);
    mira.knowledge_claims.push(claim);
    let issues = content.validate();
    assert!(issues
        .iter()
        .any(|issue| issue.contains("duplicate knowledge claim id")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("must identify who the account came from")));
}

#[test]
fn mods_extend_and_override_npc_claims_by_stable_id() {
    let mut base = default_campaign_content();
    let mut incoming = empty_mod_content();
    incoming.npcs.push(NpcContent {
        id: "npc.bram".into(),
        name: "Bram the Modded".into(),
        title: "Gatekeeper".into(),
        location_name: "Ashen Gate".into(),
        faction_name: None,
        memory: Vec::new(),
        portrait: None,
        appearance_tags: Vec::new(),
        knowledge_claims: vec![
            crate::model::KnowledgeClaim {
                id: "claim.bram.ashen_gate.track_direction".into(),
                subject_id: "case.ashen_gate.track_direction".into(),
                subject_title: "Direction of the tracks".into(),
                statement: "An amended account.".into(),
                basis: crate::model::KnowledgeClaimBasis::Inference,
                attribution: None,
                origin_basis: None,
                origin_attribution: None,
                revision: 0,
                deliberately_deceptive: false,
            },
            crate::model::KnowledgeClaim {
                id: "claim.bram.additional".into(),
                subject_id: "case.additional".into(),
                subject_title: "Another matter".into(),
                statement: "A new account.".into(),
                basis: crate::model::KnowledgeClaimBasis::DirectObservation,
                attribution: None,
                origin_basis: None,
                origin_attribution: None,
                revision: 0,
                deliberately_deceptive: false,
            },
        ],
    });
    merge_campaign_content(&mut base, incoming);
    let bram = base.npcs.iter().find(|npc| npc.id == "npc.bram").unwrap();
    assert_eq!(bram.knowledge_claims.len(), 2);
    assert_eq!(
        bram.knowledge_claims
            .iter()
            .find(|claim| claim.id == "claim.bram.ashen_gate.track_direction")
            .unwrap()
            .statement,
        "An amended account."
    );
    assert!(bram
        .knowledge_claims
        .iter()
        .any(|claim| claim.id == "claim.bram.additional"));
}

#[test]
fn legacy_location_content_defaults_authored_exit_sides_to_empty() {
    let legacy = serde_json::json!({
        "id": "location.legacy",
        "name": "Legacy",
        "description": "Older content.",
        "dangerous": false,
        "exits": ["location.other"]
    });
    let location: LocationContent =
        serde_json::from_value(legacy).expect("legacy content should deserialize");
    assert!(location.exit_sides.is_empty());
    assert!(location.exit_placements.is_empty());
}

#[test]
fn authored_exit_side_must_reference_a_declared_exit() {
    let mut content = default_campaign_content();
    let location = content
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.ashen_gate")
        .unwrap();
    location.exit_sides.insert(
        "location.not_an_exit".into(),
        crate::spatial::MapExitSide::East,
    );
    assert!(content.validate().iter().any(|issue| {
        issue.contains("location.not_an_exit") && issue.contains("does not declare that exit")
    }));
}

#[test]
fn base_campaign_uses_normalized_authored_passage_anchors() {
    let content = default_campaign_content();
    let gate = content
        .world
        .locations
        .iter()
        .find(|location| location.id == "location.ashen_gate")
        .unwrap();

    assert_eq!(
        gate.exit_preference("location.hollow_market"),
        Some((crate::spatial::MapExitSide::East, Some(32_768)))
    );
    assert_eq!(
        gate.exit_preference("location.charred_watchtower"),
        Some((crate::spatial::MapExitSide::North, Some(16_384)))
    );
}

#[test]
fn authored_exit_placement_must_reference_a_declared_exit() {
    let mut content = default_campaign_content();
    let location = content
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.ashen_gate")
        .unwrap();
    location.exit_placements.insert(
        "location.not_an_exit".into(),
        AuthoredExitPlacementContent {
            side: crate::spatial::MapExitSide::East,
            offset_q16: 32_768,
        },
    );
    assert!(content.validate().iter().any(|issue| {
        issue.contains("location.not_an_exit") && issue.contains("does not declare that exit")
    }));
}

#[test]
fn authored_exit_placement_overrides_a_declared_legacy_side() {
    let mut content = default_campaign_content();
    let location = content
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.ashen_gate")
        .unwrap();
    location.exit_sides.insert(
        "location.hollow_market".into(),
        crate::spatial::MapExitSide::West,
    );
    location.exit_placements.insert(
        "location.hollow_market".into(),
        AuthoredExitPlacementContent {
            side: crate::spatial::MapExitSide::East,
            offset_q16: 49_152,
        },
    );
    assert_eq!(
        location.exit_preference("location.hollow_market"),
        Some((crate::spatial::MapExitSide::East, Some(49_152)))
    );
    assert!(!content.validate().iter().any(|issue| {
        issue.contains("location.ashen_gate") && issue.contains("location.hollow_market")
    }));
}

#[test]
fn authored_exit_side_remains_a_legacy_fallback() {
    let mut content = default_campaign_content();
    let location = content
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.ashen_gate")
        .unwrap();
    location.exit_placements.clear();
    location.exit_sides.insert(
        "location.hollow_market".into(),
        crate::spatial::MapExitSide::East,
    );

    assert_eq!(
        location.exit_preference("location.hollow_market"),
        Some((crate::spatial::MapExitSide::East, None))
    );
    assert!(!content.validate().iter().any(|issue| {
        issue.contains("location.ashen_gate") && issue.contains("location.hollow_market")
    }));
}

#[test]
fn mods_extend_and_override_character_parts_by_stable_id() {
    let mut base = default_campaign_content();
    base.character_parts.clear();
    base.character_parts.push(CharacterPartContent {
        id: "portrait.face.base".into(),
        slot: "face".into(),
        selection: Default::default(),
        asset: "characters/parts/face/base.png".into(),
        spatial_asset: None,
        spatial_placeholder_color: None,
        requires_conditions: Vec::new(),
        excludes_conditions: Vec::new(),
        weight: 2,
        layer: 10,
        requires_tags: Vec::new(),
        excludes_tags: Vec::new(),
    });
    let mut incoming = empty_mod_content();
    incoming.character_parts.push(CharacterPartContent {
        id: "portrait.face.base".into(),
        slot: "face".into(),
        asset: "characters/parts/face/modded.png".into(),
        spatial_asset: Some("spatial/characters/face/ashen.png".into()),
        spatial_placeholder_color: Some([80, 90, 100, 255]),
        selection: Default::default(),
        requires_conditions: Vec::new(),
        excludes_conditions: Vec::new(),
        weight: 5,
        layer: 10,
        requires_tags: vec!["human".into()],
        excludes_tags: Vec::new(),
    });
    incoming.character_parts.push(CharacterPartContent {
        id: "portrait.hair.long".into(),
        slot: "hair".into(),
        selection: Default::default(),
        asset: "characters/parts/hair/long.png".into(),
        spatial_asset: None,
        spatial_placeholder_color: None,
        requires_conditions: Vec::new(),
        excludes_conditions: Vec::new(),
        weight: 1,
        layer: 20,
        requires_tags: Vec::new(),
        excludes_tags: Vec::new(),
    });
    merge_campaign_content(&mut base, incoming);

    assert_eq!(base.character_parts.len(), 2);
    let face = base
        .character_parts
        .iter()
        .find(|part| part.id == "portrait.face.base")
        .unwrap();
    assert_eq!(face.asset, "characters/parts/face/modded.png");
    assert_eq!(
        face.spatial_asset.as_deref(),
        Some("spatial/characters/face/ashen.png")
    );
    assert_eq!(face.spatial_placeholder_color, Some([80, 90, 100, 255]));
    assert_eq!(
        face.selection,
        crate::content::CharacterPartSelection::Appearance
    );
    assert_eq!(face.weight, 5);
    assert_eq!(face.requires_tags, vec!["human"]);
}

#[test]
fn legacy_character_parts_default_to_appearance_selection() {
    let content = default_campaign_content();
    let portrait_part = content
        .character_parts
        .iter()
        .find(|part| part.selection != crate::content::CharacterPartSelection::SpatialAppearance)
        .expect("base campaign should include a portrait part");
    let mut legacy = serde_json::to_value(portrait_part).unwrap();
    legacy.as_object_mut().unwrap().remove("selection");

    let decoded: crate::content::CharacterPartContent =
        serde_json::from_value(legacy).expect("legacy character parts should deserialize");
    assert_eq!(
        decoded.selection,
        crate::content::CharacterPartSelection::Appearance
    );
}

#[test]
fn spatial_character_asset_references_are_validated_separately_from_portrait_assets() {
    let mut content = default_campaign_content();
    let part = content
        .character_parts
        .first_mut()
        .expect("base campaign has character parts");
    let part_id = part.id.clone();
    part.spatial_asset = Some("../outside.png".into());
    assert!(content.validate().iter().any(|issue| {
        issue.contains(&part_id) && issue.contains("invalid spatial PNG asset reference")
    }));
}

#[test]
fn contradictory_character_condition_selectors_are_rejected() {
    let mut content = default_campaign_content();
    let part = content
        .character_parts
        .first_mut()
        .expect("base campaign has character parts");
    let part_id = part.id.clone();
    part.selection = crate::content::CharacterPartSelection::Condition;
    part.requires_conditions = vec!["Wounded".into()];
    part.excludes_conditions = vec!["Wounded".into()];
    assert!(content
        .validate()
        .iter()
        .any(|issue| { issue.contains(&part_id) && issue.contains("both requires and excludes") }));
}

#[test]
fn non_appearance_character_parts_cannot_use_appearance_tag_selectors() {
    let mut content = default_campaign_content();
    let part = content
        .character_parts
        .first_mut()
        .expect("base campaign has character parts");
    let part_id = part.id.clone();
    part.selection = crate::content::CharacterPartSelection::Explicit;
    part.requires_tags = vec!["human".into()];
    assert!(content.validate().iter().any(|issue| {
        issue.contains(&part_id)
            && issue.contains("appearance tags with a non-appearance selection mode")
    }));
}

#[test]
fn legacy_encounter_definitions_receive_safe_default_spawn_metadata() {
    let legacy = serde_json::json!({
        "location_name": "Old Shrine",
        "enemy_name": "Old Marauder",
        "enemy_hp": 12,
        "enemy_power": 3,
        "trophy_item_name": "Old Token",
        "description": "A threat from an older campaign definition."
    });
    let profile: EncounterContent =
        serde_json::from_value(legacy).expect("legacy profiles should still deserialize");
    assert!(profile.id.is_none());
    assert!(profile.location_id.is_none());
    assert!(profile.quest_id.is_none());
    assert!(profile.spawn_group.is_none());
    assert_eq!(profile.weight, 1);
    assert!(profile.chance_percent.is_none());
    assert!(profile.conditions.is_none());
}

#[test]
fn encounter_profiles_merge_by_stable_id_and_legacy_mods_preserve_spawn_metadata() {
    let mut base = default_campaign_content();
    let original = {
        let profile = base
            .encounters
            .iter_mut()
            .find(|profile| profile.location_id.as_deref() == Some("location.old_shrine"))
            .expect("base content should define the Old Shrine encounter");
        profile.spawn_group = Some("shrine_watch".into());
        profile.clone()
    };

    let mut legacy_mod = empty_mod_content();
    legacy_mod.encounters.push(EncounterContent {
        id: None,
        location_id: None,
        quest_id: None,
        spawn_group: None,
        behaviour: None,
        location_name: original.location_name.clone(),
        enemy_name: "Modded Wretch".into(),
        enemy_hp: 14,
        enemy_power: 4,
        trophy_item_name: original.trophy_item_name.clone(),
        description: "A modded description.".into(),
        weight: 1,
        chance_percent: None,
        conditions: None,
    });
    merge_campaign_content(&mut base, legacy_mod);

    let overridden = base
        .encounters
        .iter()
        .find(|profile| profile.id == original.id)
        .expect("legacy override should preserve the original stable profile");
    assert_eq!(overridden.enemy_name, "Modded Wretch");
    assert_eq!(overridden.location_id, original.location_id);
    assert_eq!(overridden.quest_id, original.quest_id);
    assert_eq!(overridden.spawn_group, original.spawn_group);
    assert_eq!(overridden.weight, original.weight);
    assert_eq!(
        overridden
            .conditions
            .as_ref()
            .and_then(|value| value.dangerous),
        Some(true)
    );

    let mut additional_mod = empty_mod_content();
    additional_mod.encounters.push(EncounterContent {
        id: Some("encounter.old_shrine.alternate".into()),
        location_id: original.location_id.clone(),
        quest_id: original.quest_id.clone(),
        spawn_group: Some("night_watch".into()),
        behaviour: None,
        location_name: original.location_name.clone(),
        enemy_name: "Shrine Echo".into(),
        enemy_hp: 9,
        enemy_power: 2,
        trophy_item_name: "Echo Shard".into(),
        description: "An echo rises beneath the altar.".into(),
        weight: 2,
        chance_percent: Some(75),
        conditions: Some(EncounterSpawnConditions {
            night: Some(true),
            ..Default::default()
        }),
    });
    merge_campaign_content(&mut base, additional_mod);
    let alternate = base
        .encounters
        .iter()
        .find(|profile| profile.id.as_deref() == Some("encounter.old_shrine.alternate"))
        .expect("mod profile should be appended");
    assert_eq!(alternate.spawn_group.as_deref(), Some("night_watch"));
    assert!(
        base.validate().is_empty(),
        "invalid content: {:?}",
        base.validate()
    );
}

#[test]
fn invalid_encounter_spawn_metadata_is_rejected() {
    let mut content = default_campaign_content();
    let profile = content
        .encounters
        .first_mut()
        .expect("base content should contain encounter profiles");
    profile.weight = 0;
    profile.chance_percent = Some(101);
    profile.spawn_group = Some("  ".into());
    profile.location_id = Some("location.missing".into());
    profile.quest_id = Some("quest.missing".into());
    profile.conditions = Some(EncounterSpawnConditions {
        min_day: Some(9),
        max_day: Some(3),
        required_completed_quest_id: Some("quest.unknown".into()),
        ..Default::default()
    });

    let issues = content.validate();
    assert!(issues.iter().any(|issue| issue.contains("zero weight")));
    assert!(issues.iter().any(|issue| issue.contains("invalid chance")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("empty spawn group")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("unknown location ID")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("unknown quest ID")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("min_day greater than max_day")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("unknown completed quest")));
}

#[test]
fn invalid_events_are_rejected_and_reported() {
    let mut base = default_campaign_content();
    let mut invalid = valid_event("bad.event");
    invalid.weight = 0;
    let mut warnings = Vec::new();

    merge_mod_events(
        &mut base,
        vec![(1, "invalid.mod".into(), vec![invalid])],
        &mut warnings,
    );

    assert!(!base.events.iter().any(|event| event.id == "bad.event"));
    assert!(warnings
        .iter()
        .any(|warning| warning.contains("zero weight")));
}

#[test]
fn mod_events_can_reference_definitions_from_other_mods() {
    let mut base = default_campaign_content();
    let mut event_mod = empty_mod_content();
    let mut event = valid_event("events.cross_mod_reference");
    event.conditions = Some(EventConditionContent {
        locations: vec!["Later Reach".into()],
        faction_name: Some("Later Ward".into()),
        prior_event_id: Some("events.later_dependency".into()),
        ..Default::default()
    });
    event_mod.events.push(event);
    let pending = vec![
        (
            10,
            "events.mod".to_string(),
            std::mem::take(&mut event_mod.events),
        ),
        (
            1,
            "definitions.mod".to_string(),
            vec![valid_event("events.later_dependency")],
        ),
    ];

    // The event is supplied before the location and faction it references.
    merge_campaign_content(&mut base, event_mod);

    let mut definitions_mod = empty_mod_content();
    definitions_mod.world.locations.push(LocationContent {
        id: "location.later-reach".into(),
        name: "Later Reach".into(),
        description: "A test location supplied by another mod.".into(),
        dangerous: false,
        archetype: None,
        exits: Vec::new(),
        scene_art: None,
        scene_image: None,
        spatial_layout: None,
        spatial_environment: None,
        spatial_areas: Vec::new(),
        spatial_area_connections: Vec::new(),
        geography: None,
        spatial_discoveries: Vec::new(),
        exit_sides: Default::default(),
        exit_placements: Default::default(),
    });
    definitions_mod.factions.push(FactionContent {
        id: "faction.later-ward".into(),
        name: "Later Ward".into(),
    });
    merge_campaign_content(&mut base, definitions_mod);

    let mut warnings = Vec::new();
    merge_mod_events(&mut base, pending, &mut warnings);

    assert!(base
        .events
        .iter()
        .any(|candidate| candidate.id == "events.cross_mod_reference"));
    assert!(base
        .events
        .iter()
        .any(|candidate| candidate.id == "events.later_dependency"));
    assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
}

#[test]
fn default_campaign_includes_reusable_character_parts_and_assets() {
    let content = default_campaign_content();

    for slot in [
        "body",
        "face",
        "hair",
        "headgear",
        "accessory",
        "arms",
        "legs",
    ] {
        assert!(
            content.character_parts.iter().any(|part| part.slot == slot),
            "missing bundled character-part slot: {slot}",
        );
    }

    let default_appearance =
        crate::character_appearance::default_character_appearance_ids(&content.character_parts);
    assert!(default_appearance.contains(&"spatial.anatomy.arms".to_string()));
    assert!(default_appearance.contains(&"spatial.anatomy.legs".to_string()));

    for part in &content.character_parts {
        if part.selection == CharacterPartSelection::SpatialAppearance {
            assert!(part.asset.is_empty());
            assert!(part.spatial_asset.is_none());
            assert!(part.spatial_placeholder_color.is_some());
            continue;
        }
        let path = std::path::Path::new("data/assets").join(&part.asset);
        assert!(
            path.is_file(),
            "bundled character-part asset does not exist: {}",
            path.display(),
        );
    }
}

#[test]
fn spatial_only_character_parts_accept_placeholder_only_assets() {
    let content = default_campaign_content();
    let spatial_parts = content
        .character_parts
        .iter()
        .filter(|part| part.selection == CharacterPartSelection::SpatialAppearance)
        .collect::<Vec<_>>();
    assert_eq!(spatial_parts.len(), 2);
    assert!(spatial_parts.iter().any(|part| part.slot == "arms"));
    assert!(spatial_parts.iter().any(|part| part.slot == "legs"));
    assert!(content.validate().is_empty());

    let mut invalid = content;
    let part = invalid
        .character_parts
        .iter_mut()
        .find(|part| part.selection == CharacterPartSelection::SpatialAppearance)
        .unwrap();
    part.asset = "characters/parts/should-not-be-a-portrait.png".into();
    assert!(invalid
        .validate()
        .iter()
        .any(|issue| issue.contains("must not define a portrait asset")));
}

#[test]
fn mods_extend_and_override_spatial_discoveries_by_stable_id() {
    let mut base = default_campaign_content();
    let mut old_shrine = base
        .world
        .locations
        .iter()
        .find(|location| location.id == "location.old_shrine")
        .expect("base Old Shrine should exist")
        .clone();
    old_shrine.spatial_discoveries = vec![
        SpatialDiscoveryContent {
            id: "poi.old_shrine.altar".into(),
            title: "Old Altar".into(),
            description: "Base description.".into(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
        SpatialDiscoveryContent {
            id: "poi.old_shrine.footprints".into(),
            title: "Footprints".into(),
            description: "Footprints cross the dust.".into(),
            requires_evidence: vec!["poi.old_shrine.altar".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
    ];
    base.world
        .locations
        .retain(|location| location.id != old_shrine.id);
    base.world.locations.push(old_shrine.clone());

    let mut incoming = empty_mod_content();
    let mut override_location = old_shrine;
    override_location.spatial_discoveries = vec![
        SpatialDiscoveryContent {
            id: "poi.old_shrine.altar".into(),
            title: "Black Altar".into(),
            description: "A modded description.".into(),
            requires_evidence: vec!["poi.old_shrine.scratches".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
        SpatialDiscoveryContent {
            id: "poi.old_shrine.scratches".into(),
            title: "Scratches".into(),
            description: "Marks appear in the stone.".into(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
    ];
    incoming.world.locations.push(override_location);

    merge_campaign_content(&mut base, incoming);

    let discoveries = &base
        .world
        .locations
        .iter()
        .find(|location| location.id == "location.old_shrine")
        .unwrap()
        .spatial_discoveries;
    assert_eq!(discoveries.len(), 3);
    assert_eq!(
        discoveries
            .iter()
            .find(|discovery| discovery.id == "poi.old_shrine.altar")
            .unwrap()
            .description,
        "A modded description."
    );
    assert_eq!(
        discoveries
            .iter()
            .find(|discovery| discovery.id == "poi.old_shrine.altar")
            .unwrap()
            .requires_evidence,
        vec!["poi.old_shrine.scratches"]
    );
    assert!(discoveries
        .iter()
        .any(|discovery| discovery.id == "poi.old_shrine.footprints"));
    assert!(discoveries
        .iter()
        .any(|discovery| discovery.id == "poi.old_shrine.scratches"));
}

#[test]
fn base_campaign_builds_a_branching_investigation_with_manual_conclusions() {
    let content = default_campaign_content();
    let discovery = |location_id: &str, evidence_id: &str| {
        content
            .world
            .locations
            .iter()
            .find(|location| location.id == location_id)
            .and_then(|location| {
                location
                    .spatial_discoveries
                    .iter()
                    .find(|discovery| discovery.id == evidence_id)
            })
            .unwrap_or_else(|| panic!("missing authored discovery {evidence_id}"))
    };

    assert_eq!(
        discovery("location.ashen_gate", "poi.ashen_gate.dead_road").requires_evidence,
        vec!["poi.ashen_gate.cracked_gate"]
    );
    assert_eq!(
        discovery(
            "location.charred_watchtower",
            "poi.charred_watchtower.rope_scars"
        )
        .requires_evidence,
        vec!["poi.ashen_gate.cracked_gate"]
    );
    let market_lead = discovery(
        "location.hollow_market",
        "poi.hollow_market.abandoned_stall",
    );
    assert!(market_lead.requires_evidence.is_empty());
    assert_eq!(
        market_lead.requires_any_evidence,
        vec![
            "poi.ashen_gate.dead_road",
            "poi.charred_watchtower.rope_scars"
        ]
    );
    assert_eq!(
        discovery("location.hollow_market", "poi.hollow_market.unlit_lantern").requires_evidence,
        vec!["poi.hollow_market.abandoned_stall"]
    );
    assert_eq!(
        discovery("location.old_shrine", "poi.old_shrine.fresh_soot").requires_evidence,
        vec!["poi.hollow_market.unlit_lantern"]
    );
    assert_eq!(
        discovery("location.old_shrine", "poi.old_shrine.black_altar").requires_conclusions,
        vec!["deduction.old_shrine.wick_rite"]
    );

    let wick_rite = content
        .deductions
        .iter()
        .find(|deduction| deduction.id == "deduction.old_shrine.wick_rite")
        .expect("the first authored conclusion should exist");
    assert_eq!(
        wick_rite.requires_evidence,
        vec![
            "poi.hollow_market.unlit_lantern",
            "poi.old_shrine.fresh_soot"
        ]
    );
    let prepared_altar = content
        .deductions
        .iter()
        .find(|deduction| deduction.id == "deduction.old_shrine.prepared_altar")
        .expect("the final authored conclusion should exist");
    assert_eq!(
        prepared_altar.requires_evidence,
        vec!["poi.old_shrine.black_altar"]
    );
    assert_eq!(
        prepared_altar.requires_conclusions,
        vec!["deduction.old_shrine.wick_rite"]
    );

    let shrine_quest = content
        .quests
        .iter()
        .find(|quest| quest.id == "quest.quiet_old_shrine")
        .expect("Quiet the Old Shrine quest should exist");
    assert_eq!(
        shrine_quest.required_evidence_ids,
        vec!["poi.old_shrine.black_altar"]
    );
    assert_eq!(
        shrine_quest.required_deduction_ids,
        vec!["deduction.old_shrine.prepared_altar"]
    );

    let issues = content.validate();
    assert!(
        issues.is_empty(),
        "the authored investigation graph should pass campaign validation: {issues:#?}"
    );
}
#[test]
fn investigation_validation_rejects_unknown_deductions_and_cycles() {
    let mut content = default_campaign_content();
    content.deductions = vec![
        crate::content::definitions::DeductionContent {
            id: "deduction.test.first".into(),
            title: "First".into(),
            description: "A first conclusion.".into(),
            requires_evidence: vec!["missing.evidence".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: vec!["deduction.test.second".into()],
            requires_claims: vec!["claim.not.present".into()],
            requires_any_claims: Vec::new(),
        },
        crate::content::definitions::DeductionContent {
            id: "deduction.test.second".into(),
            title: "Second".into(),
            description: "A second conclusion.".into(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: vec!["deduction.test.first".into()],
            requires_claims: Vec::new(),
            requires_any_claims: Vec::new(),
        },
    ];

    let issues = content.validate();
    assert!(issues
        .iter()
        .any(|issue| issue.contains("requires unknown spatial evidence")));
    assert!(issues.iter().any(|issue| issue.contains("cycle involving")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("requires unknown knowledge claim")));
}

#[test]
fn mods_extend_and_override_deductions_by_stable_id() {
    let mut base = default_campaign_content();
    let original_count = base.deductions.len();
    let mut incoming = empty_mod_content();
    incoming
        .deductions
        .push(crate::content::definitions::DeductionContent {
            id: "deduction.old_shrine.wick_rite".into(),
            title: "A Modded Rite".into(),
            description: "A modded interpretation.".into(),
            requires_evidence: vec!["poi.old_shrine.fresh_soot".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
            requires_claims: Vec::new(),
            requires_any_claims: Vec::new(),
        });
    incoming
        .deductions
        .push(crate::content::definitions::DeductionContent {
            id: "deduction.mod.additional".into(),
            title: "Another Finding".into(),
            description: "An additional authored conclusion.".into(),
            requires_evidence: vec!["poi.old_shrine.black_altar".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
            requires_claims: Vec::new(),
            requires_any_claims: Vec::new(),
        });

    merge_campaign_content(&mut base, incoming);

    assert_eq!(base.deductions.len(), original_count + 1);
    let overridden = base
        .deductions
        .iter()
        .find(|deduction| deduction.id == "deduction.old_shrine.wick_rite")
        .unwrap();
    assert_eq!(overridden.title, "A Modded Rite");
    assert!(base
        .deductions
        .iter()
        .any(|deduction| deduction.id == "deduction.mod.additional"));
}

#[test]
fn legacy_campaign_deductions_and_alternative_prerequisites_default_empty() {
    let legacy: CampaignContent = serde_json::from_value(serde_json::json!({
        "version": 1,
        "world": {
            "region": {
                "id": "region.legacy",
                "name": "Legacy",
                "description": "Legacy content"
            },
            "locations": [{
                "id": "location.legacy",
                "name": "Legacy",
                "description": "Legacy place",
                "dangerous": false,
                "spatial_discoveries": [{
                    "id": "poi.legacy.clue",
                    "title": "Old Clue",
                    "description": "An old clue"
                }]
            }]
        }
    }))
    .expect("legacy campaign content should deserialize");

    assert!(legacy.deductions.is_empty());
    let legacy_deduction: crate::content::definitions::DeductionContent =
        serde_json::from_value(serde_json::json!({
            "id": "deduction.legacy",
            "title": "Legacy",
            "description": "An old conclusion."
        }))
        .expect("legacy deductions should deserialize");
    assert!(legacy_deduction.requires_claims.is_empty());
    assert!(legacy_deduction.requires_any_claims.is_empty());
    let clue = &legacy.world.locations[0].spatial_discoveries[0];
    assert!(clue.requires_evidence.is_empty());
    assert!(clue.requires_any_evidence.is_empty());
    assert!(clue.requires_conclusions.is_empty());
}

#[test]
fn invalid_spatial_discoveries_are_reported_by_content_validation() {
    let mut content = default_campaign_content();
    let location = content
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.old_shrine")
        .unwrap();
    location.spatial_discoveries = vec![
        SpatialDiscoveryContent {
            id: String::new(),
            title: "Missing ID".into(),
            description: "Invalid discovery.".into(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
        SpatialDiscoveryContent {
            id: "poi.old_shrine.duplicate".into(),
            title: String::new(),
            description: "Invalid discovery.".into(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
        SpatialDiscoveryContent {
            id: "poi.old_shrine.duplicate".into(),
            title: "Duplicate".into(),
            description: String::new(),
            requires_evidence: Vec::new(),
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
    ];

    let issues = content.validate();
    assert!(issues.iter().any(|issue| issue.contains("empty id")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("duplicate investigation node id")));
    assert!(issues.iter().any(|issue| issue.contains("empty title")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("empty description")));
}

#[test]
fn quest_evidence_objectives_must_reference_known_unique_discoveries() {
    let mut content = default_campaign_content();
    let quest = content
        .quests
        .first_mut()
        .expect("base campaign should contain a quest template");
    quest.required_evidence_ids = vec![
        "poi.old_shrine.black_altar".into(),
        "missing.evidence".into(),
        "poi.old_shrine.black_altar".into(),
        String::new(),
    ];
    quest.required_deduction_ids = vec![
        "deduction.old_shrine.wick_rite".into(),
        "missing.deduction".into(),
        "deduction.old_shrine.wick_rite".into(),
        String::new(),
    ];

    let issues = content.validate();
    assert!(issues
        .iter()
        .any(|issue| issue.contains("unknown spatial evidence missing.evidence")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("repeats required evidence poi.old_shrine.black_altar")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("empty required evidence ID")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("requires unknown deduction missing.deduction")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("repeats required deduction deduction.old_shrine.wick_rite")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("empty required deduction ID")));
}

#[test]
fn spatial_evidence_requirements_must_exist_and_form_an_acyclic_graph() {
    let mut content = default_campaign_content();
    let old_shrine = content
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.old_shrine")
        .unwrap();
    old_shrine.spatial_discoveries = vec![
        SpatialDiscoveryContent {
            id: "evidence.first".into(),
            title: "First".into(),
            description: "First evidence.".into(),
            requires_evidence: vec!["evidence.second".into(), "missing.evidence".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
        SpatialDiscoveryContent {
            id: "evidence.second".into(),
            title: "Second".into(),
            description: "Second evidence.".into(),
            requires_evidence: vec!["evidence.first".into()],
            requires_any_evidence: Vec::new(),
            requires_conclusions: Vec::new(),
        },
    ];

    let issues = content.validate();
    assert!(issues
        .iter()
        .any(|issue| issue.contains("requires unknown spatial evidence missing.evidence")));
    assert!(issues.iter().any(|issue| issue.contains("contain a cycle")));
}

#[test]
fn encounter_behaviour_defaults_for_legacy_content_and_validates_roaming_limits() {
    let base = default_campaign_content();
    let rootbound = base
        .encounters
        .iter()
        .find(|encounter| encounter.id.as_deref() == Some("encounter.rootbound_stalker"))
        .expect("base campaign should include the Rootbound Stalker");
    let authored_behaviour = rootbound
        .behaviour
        .expect("base Stalker should author roaming");
    assert_eq!(
        authored_behaviour.movement,
        crate::spatial::EncounterMovement::Roaming
    );

    let mut legacy_value = serde_json::to_value(&base).expect("campaign should serialize");
    let encounters = legacy_value
        .get_mut("encounters")
        .and_then(serde_json::Value::as_array_mut)
        .expect("campaign should contain encounter profiles");
    let legacy_profile = encounters
        .iter_mut()
        .find(|profile| {
            profile.get("id").and_then(serde_json::Value::as_str)
                == Some("encounter.rootbound_stalker")
        })
        .expect("Rootbound Stalker profile should exist");
    legacy_profile.as_object_mut().unwrap().remove("behaviour");
    let legacy: CampaignContent =
        serde_json::from_value(legacy_value).expect("older content should omit behaviour");
    let restored = legacy
        .encounters
        .iter()
        .find(|encounter| encounter.id.as_deref() == Some("encounter.rootbound_stalker"))
        .unwrap();
    assert_eq!(restored.behaviour, None);
    assert_eq!(
        restored.behaviour.unwrap_or_default(),
        crate::spatial::EncounterBehaviour::default()
    );

    let mut invalid = base;
    invalid
        .encounters
        .iter_mut()
        .find(|encounter| encounter.id.as_deref() == Some("encounter.rootbound_stalker"))
        .unwrap()
        .behaviour
        .as_mut()
        .unwrap()
        .roaming_radius = 0;
    assert!(
        invalid
            .validate()
            .iter()
            .any(|issue| issue
                .contains("invalid detection range, roaming radius, or action interval"))
    );
}

#[test]
fn legacy_encounter_mod_overrides_preserve_an_authored_base_behaviour() {
    let mut base = default_campaign_content();
    let original = base
        .encounters
        .iter()
        .find(|encounter| encounter.id.as_deref() == Some("encounter.rootbound_stalker"))
        .unwrap()
        .clone();
    let mut legacy_mod = empty_mod_content();
    legacy_mod.encounters.push(EncounterContent {
        id: None,
        location_id: None,
        quest_id: None,
        spawn_group: None,
        behaviour: None,
        location_name: original.location_name.clone(),
        enemy_name: "Modded Stalker".into(),
        enemy_hp: original.enemy_hp,
        enemy_power: original.enemy_power,
        trophy_item_name: original.trophy_item_name.clone(),
        description: "A modded description.".into(),
        weight: 1,
        chance_percent: None,
        conditions: None,
    });
    merge_campaign_content(&mut base, legacy_mod);
    let merged = base
        .encounters
        .iter()
        .find(|encounter| encounter.id.as_deref() == Some("encounter.rootbound_stalker"))
        .unwrap();
    assert_eq!(merged.behaviour, original.behaviour);

    let mut id_mod = empty_mod_content();
    let mut id_override = original.clone();
    id_override.behaviour = None;
    id_override.enemy_name = "ID-overridden Stalker".into();
    id_mod.encounters.push(id_override);
    merge_campaign_content(&mut base, id_mod);
    let id_merged = base
        .encounters
        .iter()
        .find(|encounter| encounter.id.as_deref() == Some("encounter.rootbound_stalker"))
        .unwrap();
    assert_eq!(id_merged.behaviour, original.behaviour);
}

#[test]
fn location_archetype_mod_overrides_preserve_omitted_base_values() {
    let mut base = default_campaign_content();
    let market = base
        .world
        .locations
        .iter_mut()
        .find(|location| location.id == "location.hollow_market")
        .unwrap();
    market.archetype = Some(crate::geography::locations::LocationArchetype::Settlement);

    let mut legacy_mod = empty_mod_content();
    legacy_mod.world.locations.push(LocationContent {
        id: "location.hollow_market".into(),
        name: "Hollow Market".into(),
        description: "A modded description.".into(),
        dangerous: false,
        archetype: None,
        exits: Vec::new(),
        scene_art: None,
        scene_image: None,
        spatial_layout: None,
        spatial_environment: None,
        spatial_areas: Vec::new(),
        spatial_area_connections: Vec::new(),
        geography: None,
        spatial_discoveries: Vec::new(),
        exit_sides: Default::default(),
        exit_placements: Default::default(),
    });
    merge_campaign_content(&mut base, legacy_mod);

    let market = base
        .world
        .locations
        .iter()
        .find(|location| location.id == "location.hollow_market")
        .unwrap();
    assert_eq!(
        market.archetype,
        Some(crate::geography::locations::LocationArchetype::Settlement)
    );

    let mut override_mod = empty_mod_content();
    override_mod.world.locations.push(LocationContent {
        id: "location.hollow_market".into(),
        name: "Hollow Market".into(),
        description: "A landmark now.".into(),
        dangerous: false,
        archetype: Some(crate::geography::locations::LocationArchetype::Landmark),
        exits: Vec::new(),
        scene_art: None,
        scene_image: None,
        spatial_layout: None,
        spatial_environment: None,
        spatial_areas: Vec::new(),
        spatial_area_connections: Vec::new(),
        geography: None,
        spatial_discoveries: Vec::new(),
        exit_sides: Default::default(),
        exit_placements: Default::default(),
    });
    merge_campaign_content(&mut base, override_mod);

    let market = base
        .world
        .locations
        .iter()
        .find(|location| location.id == "location.hollow_market")
        .unwrap();
    assert_eq!(
        market.archetype,
        Some(crate::geography::locations::LocationArchetype::Landmark)
    );
}

#[test]
fn echoes_of_depth_equipment_definitions_merge_with_their_explicit_spatial_parts() {
    let mod_content: CampaignContent =
        serde_json::from_str(include_str!("../../../data/mods/echoes_depth/content.json"))
            .expect("Echoes of Depth content should deserialize");
    assert_eq!(mod_content.equipment_items.len(), 2);

    let mut base = default_campaign_content();
    merge_campaign_content(&mut base, mod_content);
    let equipment_issues = base
        .validate()
        .into_iter()
        .filter(|issue| issue.contains("equipment item"))
        .collect::<Vec<_>>();
    assert!(
        equipment_issues.is_empty(),
        "authored equipment mappings should validate: {equipment_issues:?}"
    );

    for (item_name, definition_id, slot) in [
        (
            "Stagebound Mask",
            "equipment.item.stagebound_mask",
            "headgear",
        ),
        ("Ashen Pick", "equipment.item.ashen_pick", "weapon"),
    ] {
        let definition = base
            .equipment_items
            .iter()
            .find(|definition| definition.item_name == item_name)
            .expect("equipment item should be authored");
        assert_eq!(definition.id, definition_id);
        assert_eq!(definition.slot, slot);
        for part_id in &definition.character_part_ids {
            let part = base
                .character_parts
                .iter()
                .find(|part| &part.id == part_id)
                .expect("equipment mapping should resolve to a stable character part");
            assert_eq!(part.selection, CharacterPartSelection::Explicit);
            assert!(part.asset.is_empty());
            assert_eq!(part.slot, definition.slot);
            assert!(part.spatial_placeholder_color.is_some());
        }
    }
}

#[test]
fn equipment_mappings_reject_unknown_or_non_explicit_character_parts() {
    let mut content = default_campaign_content();
    content.equipment_items.push(EquipmentItemContent {
        id: "equipment.invalid.missing_part".into(),
        item_name: "Missing Weapon".into(),
        slot: "weapon".into(),
        character_part_ids: vec!["equipment.part.unknown".into()],
    });
    content.equipment_items.push(EquipmentItemContent {
        id: "equipment.invalid.randomized_part".into(),
        item_name: "Random Helmet".into(),
        slot: "headgear".into(),
        character_part_ids: vec!["portrait.headgear.hood".into()],
    });
    let issues = content.validate();
    assert!(issues
        .iter()
        .any(|issue| issue.contains("references unknown character part")));
    assert!(issues
        .iter()
        .any(|issue| issue.contains("must reference explicit character parts")));
}
