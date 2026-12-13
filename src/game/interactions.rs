use crate::character_appearance::{
    actor_appearance_seed, generate_character_portrait, resolve_character_portrait,
};
use crate::game::{quests, state_effects};
use crate::model::{
    CollectedKnowledgeClaim, EntityId, Faction, GameState, KnowledgeClaimBasis, Quest,
    WitnessReport, WitnessReportSource, WitnessedEvent,
};
use crate::presentation::{
    CharacterPortraitLayerView, CharacterPortraitView, CharacterView, ConversationView, NpcView,
    TalkView,
};
use crate::spatial::{SpatialEncounterStatus, SpatialEntityKind};

const NPC_WITNESS_RANGE_TILES: u32 = 8;

pub(crate) fn npc_ids_at_location(state: &GameState, location_id: EntityId) -> Vec<EntityId> {
    state
        .npcs
        .iter()
        .filter(|npc| npc.location_id == location_id)
        .map(|npc| npc.id)
        .collect()
}

pub(crate) fn npc_index_by_id(state: &GameState, npc_id: EntityId) -> Option<usize> {
    state.npcs.iter().position(|npc| npc.id == npc_id)
}

pub(crate) fn absolute_world_minute(world: &crate::model::World) -> u64 {
    u64::from(world.day.saturating_sub(1))
        .saturating_mul(1_440)
        .saturating_add(u64::from(world.time_points).saturating_mul(120))
        .saturating_add(u64::from(world.minutes_into_time_point.min(119)))
}

/// Persist a direct visual account for each NPC who can plausibly see a local
/// encounter defeat. Location membership alone is deliberately insufficient.
pub(crate) fn record_spatial_encounter_defeat_witnesses(
    state: &mut GameState,
    location_id: EntityId,
    encounter_id: &str,
    enemy_name: &str,
    player_name: &str,
    location_name: &str,
) -> usize {
    let map_id = format!("location.{location_id}");
    let Some(map) = state
        .world
        .local_maps
        .iter()
        .find(|map| map.location_id == map_id)
    else {
        return 0;
    };
    let Some(encounter) = map.encounters.iter().find(|encounter| {
        encounter.id == encounter_id && encounter.status == SpatialEncounterStatus::Active
    }) else {
        return 0;
    };
    let encounter_position = encounter.position;

    let witnesses = map
        .interactables
        .iter()
        .filter(|placement| placement.kind == SpatialEntityKind::Npc)
        .filter_map(|placement| {
            let npc = state
                .npcs
                .iter()
                .find(|npc| npc.id == placement.entity_id && npc.location_id == location_id)?;
            if placement.position.manhattan_distance(encounter_position) > NPC_WITNESS_RANGE_TILES {
                return None;
            }
            let observer_position = (
                f32::from(placement.position.x) + 0.5,
                f32::from(placement.position.y) + 0.5,
            );
            let event_position = (
                f32::from(encounter_position.x) + 0.5,
                f32::from(encounter_position.y) + 0.5,
            );
            crate::interaction_actions::has_clear_line_of_sight(
                map,
                observer_position,
                event_position,
            )
            .then(|| (npc.id, npc.name.clone()))
        })
        .collect::<Vec<_>>();

    let observed_at_minute = absolute_world_minute(&state.world);
    let mut recorded = 0;
    for (witness_npc_id, witness_name) in witnesses {
        let report = WitnessReport {
            id: format!("witness.encounter_defeated.{location_id}.{encounter_id}.{witness_npc_id}"),
            witness_npc_id,
            witness_name,
            source: WitnessReportSource::DirectSight,
            observed_at_minute,
            event: WitnessedEvent::EncounterDefeated {
                encounter_id: encounter_id.to_string(),
                player_name: player_name.to_string(),
                enemy_name: enemy_name.to_string(),
                location_id,
                location_name: location_name.to_string(),
            },
        };
        let Some(npc) = state.npcs.iter_mut().find(|npc| npc.id == witness_npc_id) else {
            continue;
        };
        if npc
            .witness_reports
            .iter()
            .any(|known| known.id == report.id)
        {
            continue;
        }
        npc.witness_reports.push(report);
        recorded += 1;
    }
    recorded
}

/// Resolve one bounded local NPC conversation at an active in-game hour boundary.
/// A conversation requires two placed actors within speaking range and a clear
/// line of sight. Faction membership and mere location co-presence never share
/// knowledge by themselves.
pub(crate) fn advance_npc_knowledge_exchange(
    state: &mut GameState,
    map: &crate::spatial::LocalMap,
    minute: u64,
) -> bool {
    if minute == 0 || minute % 60 != 0 {
        return false;
    }
    let Some(location_id) = map
        .location_id
        .strip_prefix("location.")
        .and_then(|value| value.parse::<EntityId>().ok())
    else {
        return false;
    };

    let mut participants = map
        .interactables
        .iter()
        .filter(|placement| placement.kind == SpatialEntityKind::Npc)
        .filter_map(|placement| {
            state
                .npcs
                .iter()
                .find(|npc| npc.id == placement.entity_id && npc.location_id == location_id)
                .map(|npc| (npc.id, placement.position))
        })
        .collect::<Vec<_>>();
    participants.sort_by_key(|(npc_id, _)| *npc_id);
    participants.dedup_by_key(|(npc_id, _)| *npc_id);

    for left_index in 0..participants.len() {
        for right_index in (left_index + 1)..participants.len() {
            let (left_id, left_position) = participants[left_index];
            let (right_id, right_position) = participants[right_index];
            if left_position.manhattan_distance(right_position) > 4 {
                continue;
            }
            let left_eye = (
                f32::from(left_position.x) + 0.5,
                f32::from(left_position.y) + 0.5,
            );
            let right_eye = (
                f32::from(right_position.x) + 0.5,
                f32::from(right_position.y) + 0.5,
            );
            if !crate::interaction_actions::has_clear_line_of_sight(map, left_eye, right_eye) {
                continue;
            }
            let Some(left_index) = npc_index_by_id(state, left_id) else {
                continue;
            };
            let Some(right_index) = npc_index_by_id(state, right_id) else {
                continue;
            };
            let left = &state.npcs[left_index];
            let right = &state.npcs[right_index];
            if minute.saturating_sub(left.last_knowledge_exchange_minute) < 60
                || minute.saturating_sub(right.last_knowledge_exchange_minute) < 60
            {
                continue;
            }

            let left_name = left.name.clone();
            let right_name = right.name.clone();
            let left_claims = left.knowledge_claims.clone();
            let right_claims = right.knowledge_claims.clone();
            let to_left = claim_to_forward(&right_claims, &left_claims, &right_name);
            let to_right = claim_to_forward(&left_claims, &right_claims, &left_name);
            if to_left.is_none() && to_right.is_none() {
                continue;
            }

            if let Some(claim) = to_left {
                receive_npc_claim(&mut state.npcs[left_index], claim);
            }
            if let Some(claim) = to_right {
                receive_npc_claim(&mut state.npcs[right_index], claim);
            }
            state.npcs[left_index].last_knowledge_exchange_minute = minute;
            state.npcs[right_index].last_knowledge_exchange_minute = minute;
            return true;
        }
    }
    false
}

fn claim_to_forward(
    source_claims: &[crate::model::KnowledgeClaim],
    receiver_claims: &[crate::model::KnowledgeClaim],
    source_name: &str,
) -> Option<crate::model::KnowledgeClaim> {
    let mut candidates = source_claims
        .iter()
        .filter(|claim| {
            !claim.id.trim().is_empty()
                && receiver_claims
                    .iter()
                    .filter(|known| known.id == claim.id)
                    .map(|known| known.revision)
                    .max()
                    .is_none_or(|revision| revision < claim.revision)
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| {
        a.id.cmp(&b.id)
            .then_with(|| a.revision.cmp(&b.revision))
    });
    let mut claim = candidates.first()?.to_owned().clone();
    if claim.origin_basis.is_none() {
        claim.origin_basis = Some(claim.basis);
        claim.origin_attribution = claim.attribution.clone();
    }
    claim.basis = KnowledgeClaimBasis::Hearsay;
    claim.attribution = Some(source_name.to_string());
    Some(claim)
}

fn receive_npc_claim(npc: &mut crate::model::Npc, claim: crate::model::KnowledgeClaim) {
    if let Some(existing) = npc
        .knowledge_claims
        .iter_mut()
        .find(|known| known.id == claim.id)
    {
        if claim.revision > existing.revision {
            *existing = claim;
        }
    } else {
        npc.knowledge_claims.push(claim);
    }
}

fn quest_key(quest: &Quest) -> String {
    if quest.content_id.is_empty() {
        format!("legacy.quest.{}", quest.id)
    } else {
        quest.content_id.clone()
    }
}

pub(crate) fn faction_id_by_name(state: &GameState, faction_name: &str) -> Option<EntityId> {
    state
        .factions
        .iter()
        .find(|faction| faction.name == faction_name)
        .map(|faction| faction.id)
}

fn faction_by_id_mut(state: &mut GameState, faction_id: EntityId) -> Option<&mut Faction> {
    state
        .factions
        .iter_mut()
        .find(|faction| faction.id == faction_id)
}

fn build_talk_view(state: &GameState) -> TalkView {
    let location_id = state.character.location_id;
    TalkView {
        npcs: npc_ids_at_location(state, location_id)
            .into_iter()
            .filter_map(|npc_id| {
                let npc = state.npcs.get(npc_index_by_id(state, npc_id)?)?;
                let faction_name = npc.faction_id.and_then(|faction_id| {
                    state
                        .factions
                        .iter()
                        .find(|faction| faction.id == faction_id)
                        .map(|faction| faction.name.clone())
                });
                Some(NpcView {
                    name: npc.name.clone(),
                    title: npc.title.clone(),
                    faction_name,
                })
            })
            .collect(),
    }
}

fn portrait_view(
    layers: Vec<crate::character_appearance::CharacterPortraitLayer>,
) -> CharacterPortraitView {
    CharacterPortraitView {
        layers: layers
            .into_iter()
            .map(|layer| CharacterPortraitLayerView {
                id: layer.id,
                slot: layer.slot,
                asset: layer.asset,
                layer: layer.layer,
            })
            .collect(),
    }
}

fn build_conversation_view(state: &GameState, npc_index: usize) -> ConversationView {
    let npc = &state.npcs[npc_index];
    let npc_view = NpcView {
        name: npc.name.clone(),
        title: npc.title.clone(),
        faction_name: npc.faction_id.and_then(|faction_id| {
            state
                .factions
                .iter()
                .find(|faction| faction.id == faction_id)
                .map(|faction| faction.name.clone())
        }),
    };
    let npc_name = npc_view.display_name();
    let content = state.campaign_content.as_ref();
    let portrait = content
        .and_then(|content| content.portrait_for(&npc.name))
        .map(str::to_string);
    let parts = content
        .map(|content| content.character_parts.as_slice())
        .unwrap_or(&[]);
    let world_seed = state
        .world
        .generation
        .map(|generation| generation.seed)
        .unwrap_or(state.world.id);
    let npc_tags = content
        .map(|content| content.appearance_tags_for(&npc.name))
        .unwrap_or(&[]);
    let player_layers = resolve_character_portrait(parts, &state.character.appearance_parts);
    let npc_layers =
        generate_character_portrait(parts, actor_appearance_seed(world_seed, npc.id), npc_tags);
    let player = CharacterView {
        name: state.character.name.clone(),
        title: state.character.title.clone(),
        hp: state.character.hp,
        max_hp: state.character.max_hp,
    };
    let memory = npc
        .memory
        .iter()
        .rev()
        .find(|entry| !crate::model::is_internal_memory_entry(entry))
        .cloned();
    let available = npc_is_available_now(state.world.time_points);
    let unavailable_message =
        (!available).then(|| npc_unavailable_message(&npc_name, state.world.time_points));
    let mut options = vec![
        "Ask if they need help".to_string(),
        "Tell them it's done".to_string(),
    ];
    if state.character.effective_insight() >= 2 && memory.is_some() {
        options.push("Ask what they remember".to_string());
    }
    let witness_report_choice = npc
        .witness_reports
        .iter()
        .any(|report| {
            report.witness_npc_id == npc.id && !state.character.knows_witness_report(&report.id)
        })
        .then(|| {
            let choice = options.len();
            options.push("Ask what they witnessed".to_string());
            choice
        });

    let knowledge_claim_choice = npc.knowledge_claims.iter().any(|claim| {
        state
            .character
            .known_knowledge_claim_revision(&claim.id)
            .is_none_or(|revision| revision < claim.revision)
    })
        .then(|| {
            let choice = options.len();
            options.push("Ask about their accounts".to_string());
            choice
        });

    ConversationView {
        player,
        player_portrait: portrait_view(player_layers),
        npc: npc_view,
        npc_portrait: portrait_view(npc_layers),
        portrait,
        memory,
        options,
        witness_report_choice,
        knowledge_claim_choice,
        available,
        unavailable_message,
    }
}

fn remember_npc(state: &mut GameState, npc_id: EntityId, memory: String) {
    if let Some(index) = npc_index_by_id(state, npc_id) {
        let npc = &mut state.npcs[index];
        npc.memory.push(memory);
        if npc.memory.len() > 5 {
            let remove_count = npc.memory.len() - 5;
            npc.memory.drain(0..remove_count);
        }
    }
}

fn remember_faction(state: &mut GameState, faction_id: EntityId, memory: String) {
    if let Some(faction) = faction_by_id_mut(state, faction_id) {
        faction.memory.push(memory);
        if faction.memory.len() > 5 {
            let remove_count = faction.memory.len() - 5;
            faction.memory.drain(0..remove_count);
        }
    }
}

fn npc_unavailable_message(npc_name: &str, points: u32) -> String {
    let slot = points % 12;
    let (reason, hint) = match slot {
        0 | 1 => ("It is too late in the night.", "Try again after dawn."),
        10 | 11 => ("It is too late tonight.", "Try again in the morning."),
        2..=5 => (
            "It is still too early in the day.",
            "Try again later today.",
        ),
        6..=9 => ("It is too late in the day.", "Try again tomorrow morning."),
        _ => ("They are unavailable right now.", "Try again later."),
    };
    format!(
        "{} is not available right now. {} {}",
        npc_name, reason, hint
    )
}

fn npc_is_available_now(points: u32) -> bool {
    matches!(points % 12, 2..=9)
}

pub(crate) fn update_faction_memory_for_location(
    state: &mut GameState,
    location_id: EntityId,
    memory: String,
) {
    let npc_ids = npc_ids_at_location(state, location_id);
    let mut faction_ids = Vec::new();
    for npc_id in npc_ids {
        if let Some(index) = npc_index_by_id(state, npc_id) {
            let npc = &state.npcs[index];
            if let Some(faction_id) = npc.faction_id {
                faction_ids.push(faction_id);
                remember_npc(state, npc_id, memory.clone());
            }
        }
    }
    faction_ids.sort_unstable();
    faction_ids.dedup();
    for faction_id in faction_ids {
        remember_faction(state, faction_id, memory.clone());
    }
}

pub(crate) fn build_talk_view_for_bevy(state: &GameState) -> TalkView {
    build_talk_view(state)
}

pub(crate) fn build_conversation_view_for_bevy(
    state: &GameState,
    npc_index: usize,
) -> Option<ConversationView> {
    if npc_index >= state.npcs.len() {
        None
    } else {
        Some(build_conversation_view(state, npc_index))
    }
}

pub(crate) fn perform_conversation_choice(
    state: &mut GameState,
    npc_id: EntityId,
    choice: usize,
) -> Vec<String> {
    let Some(npc_index) = npc_index_by_id(state, npc_id) else {
        return vec!["That person can no longer be found.".to_string()];
    };
    let view = build_conversation_view(state, npc_index);
    let npc_name = view.npc.display_name();
    if !view.available {
        return view.unavailable_message.into_iter().collect::<Vec<_>>();
    }

    let quest_indices: Vec<usize> = state
        .quests
        .iter()
        .enumerate()
        .filter(|(_, quest)| quest.giver_npc_id == npc_id)
        .map(|(index, _)| index)
        .collect();
    let collecting_witness_reports = view.witness_report_choice == Some(choice);
    let collecting_knowledge_claims = view.knowledge_claim_choice == Some(choice);
    if !collecting_witness_reports
        && !collecting_knowledge_claims
        && quest_indices.is_empty()
        && view.options.len() <= 2
    {
        return vec![format!("{} has little to say.", npc_name)];
    }

    let mut messages = Vec::new();
    if collecting_witness_reports {
        let reports = state.npcs[npc_index].witness_reports.clone();
        for report in reports {
            if report.witness_npc_id != npc_id
                || !state.character.record_witness_report(report.clone())
            {
                continue;
            }
            let WitnessedEvent::EncounterDefeated {
                player_name,
                enemy_name,
                location_name,
                ..
            } = &report.event;
            let day = report.observed_at_minute / 1_440 + 1;
            let source = match &report.source {
                WitnessReportSource::DirectSight => "direct sight",
            };
            messages.push(format!(
                "{} says: 'I saw {} defeat {} at {} on day {}.' This is a report from {}.",
                npc_name, player_name, enemy_name, location_name, day, source
            ));
        }
        if messages.is_empty() {
            messages.push(format!("{} has nothing new to tell you.", npc_name));
        }
    } else if collecting_knowledge_claims {
        let claims = state.npcs[npc_index].knowledge_claims.clone();
        let source_npc_id = state.npcs[npc_index].id;
        let source_npc_content_id = state.npcs[npc_index].content_id.clone();
        let source_npc_name = state.npcs[npc_index].name.clone();
        let collected_at_minute = absolute_world_minute(&state.world);
        for claim in claims {
            if !state
                .character
                .record_knowledge_claim(CollectedKnowledgeClaim {
                    claim: claim.clone(),
                    source_npc_id,
                    source_npc_content_id: source_npc_content_id.clone(),
                    source_npc_name: source_npc_name.clone(),
                    collected_at_minute,
                })
            {
                continue;
            }
            let basis = match claim.basis {
                KnowledgeClaimBasis::DirectObservation => "direct observation",
                KnowledgeClaimBasis::Hearsay => "hearsay",
                KnowledgeClaimBasis::Inference => "personal inference",
            };
            let attribution = claim
                .attribution
                .as_deref()
                .map(|source| format!(" The account was attributed to {source}."))
                .unwrap_or_default();
            let correction = if claim.revision > 0 {
                " They correct an earlier version of this account."
            } else {
                ""
            };
            messages.push(format!(
                "{} says: '{}'. They describe this as {}.{}{}",
                npc_name, claim.statement, basis, attribution, correction
            ));
        }
        if messages.is_empty() {
            messages.push(format!("{} has no new account to share.", npc_name));
        }
    } else {
        match choice {
            0 => {
                let mut found_offer = false;
                for quest_index in quest_indices {
                    let (key, title, description, faction_id, offered, completed) = {
                        let quest = &state.quests[quest_index];
                        (
                            quest_key(quest),
                            quest.title.clone(),
                            quest.description.clone(),
                            quest.faction_id,
                            quest.offered,
                            quest.completed,
                        )
                    };
                    if state
                        .world
                        .completed_quest_ids
                        .iter()
                        .any(|known| known == &key)
                        || completed
                    {
                        continue;
                    }
                    found_offer = true;
                    if offered {
                        messages.push(format!(
                            "{} says: 'You already agreed to help with {}.'",
                            npc_name, title
                        ));
                    } else {
                        if let Some(quest) = state.quests.get_mut(quest_index) {
                            quest.offered = true;
                        }
                        quests::sync_objectives(state, quest_index);
                        messages.push(format!("{} says: '{}'", npc_name, description));
                        messages.extend(quests::objective_summary(state, quest_index));
                        remember_npc(state, npc_id, format!("offered the quest {}", title));
                        remember_faction(
                            state,
                            faction_id,
                            format!("{} offered the quest {}.", npc_name, title),
                        );
                    }
                }
                if !found_offer {
                    messages.push(format!(
                        "{} has no work for you. Whatever was asked here has already been done.",
                        npc_name
                    ));
                }
            }
            1 => {
                let mut handled = false;
                for quest_index in quest_indices {
                    let (key, title, offered, completed) = {
                        let quest = &state.quests[quest_index];
                        (
                            quest_key(quest),
                            quest.title.clone(),
                            quest.offered,
                            quest.completed,
                        )
                    };
                    if state
                        .world
                        .completed_quest_ids
                        .iter()
                        .any(|known| known == &key)
                        || completed
                    {
                        continue;
                    }
                    if !offered {
                        messages.push(format!(
                            "{} does not know what you are talking about. You have not accepted any work from them.",
                            npc_name
                        ));
                        handled = true;
                        continue;
                    }
                    handled = true;
                    if quests::try_complete(state, quest_index) {
                        messages.push(format!("Quest complete: {}", title));
                    } else {
                        messages.push(format!(
                            "{} looks at you expectantly. The work is not finished yet:",
                            npc_name
                        ));
                        messages.extend(quests::objective_summary(state, quest_index));
                        messages.push(format!("Quest: {}", title));
                    }
                }
                if !handled {
                    messages.push(format!(
                        "{} has no unfinished deed to hear about.",
                        npc_name
                    ));
                }
            }
            2 if view.memory.is_some() => {
                if let Some(memory) = view.memory {
                    messages.push(format!(
                        "{} searches your face, then recalls: {}",
                        npc_name, memory
                    ));
                }
            }
            _ => return messages,
        }
    }
    state_effects::advance_time(state, 1);
    state.character.turn += 1;
    messages.push("Time passes.".to_string());
    messages
}

#[cfg(test)]
#[path = "../../tests/unit/game/interactions.rs"]
mod tests;
