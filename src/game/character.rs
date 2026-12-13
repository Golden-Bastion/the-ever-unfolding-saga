use crate::model::{GameState, KnowledgeClaimBasis, WitnessReportSource, WitnessedEvent};
use crate::presentation::{
    AttributesView, CharacterSheetView, CharacterView, ConditionView, DeductionView, EvidenceView,
    FactionView, WitnessReportView,
};

pub(crate) fn gain_experience(state: &mut GameState, amount: u32) {
    state.character.experience += amount;
    loop {
        let threshold = state.character.level * 50;
        if state.character.experience < threshold {
            break;
        }
        state.character.experience -= threshold;
        state.character.level += 1;
    }
}

pub(crate) fn build_character_sheet_view(state: &GameState) -> CharacterSheetView {
    let character = &state.character;
    CharacterSheetView {
        character: CharacterView {
            name: character.name.clone(),
            title: character.title.clone(),
            hp: character.hp,
            max_hp: character.max_hp,
        },
        level: character.level,
        experience: character.experience,
        next_level_experience: character.level * 50,
        attributes: AttributesView {
            might: character.attributes.might,
            insight: character.attributes.insight,
            endurance: character.attributes.endurance,
            effective_might: character.effective_might(),
            effective_insight: character.effective_insight(),
            effective_endurance: character.effective_endurance(),
        },
        conditions: character
            .conditions
            .iter()
            .map(|condition| ConditionView {
                name: condition.name.clone(),
                remaining: condition.remaining,
                penalty: condition.penalty,
                bonus: condition.bonus,
            })
            .collect(),
        factions: state
            .factions
            .iter()
            .map(|faction| FactionView {
                name: faction.name.clone(),
                reputation: faction.reputation,
                memories: faction
                    .memory
                    .iter()
                    .filter(|entry| !crate::model::is_internal_memory_entry(entry))
                    .cloned()
                    .collect(),
            })
            .collect(),
        evidence: character
            .known_evidence_ids
            .iter()
            .map(|evidence_id| {
                let definition = state.campaign_content.as_ref().and_then(|content| {
                    content
                        .world
                        .locations
                        .iter()
                        .flat_map(|location| location.spatial_discoveries.iter())
                        .find(|discovery| discovery.id == *evidence_id)
                });
                EvidenceView {
                    id: evidence_id.clone(),
                    title: definition
                        .map(|discovery| discovery.title.clone())
                        .unwrap_or_else(|| evidence_id.clone()),
                    description: definition
                        .map(|discovery| discovery.description.clone())
                        .unwrap_or_default(),
                }
            })
            .collect(),
        known_conclusions: character
            .known_conclusion_ids
            .iter()
            .map(|conclusion_id| {
                let definition = state.campaign_content.as_ref().and_then(|content| {
                    content
                        .deductions
                        .iter()
                        .find(|deduction| deduction.id == *conclusion_id)
                });
                EvidenceView {
                    id: conclusion_id.clone(),
                    title: definition
                        .map(|deduction| deduction.title.clone())
                        .unwrap_or_else(|| conclusion_id.clone()),
                    description: definition
                        .map(|deduction| deduction.description.clone())
                        .unwrap_or_default(),
                }
            })
            .collect(),
        available_deductions: available_deductions(state),
        witness_reports: character
            .known_witness_reports
            .iter()
            .map(|report| {
                let summary = match &report.event {
                    WitnessedEvent::EncounterDefeated {
                        player_name,
                        enemy_name,
                        location_name,
                        ..
                    } => format!("{player_name} defeated {enemy_name} at {location_name}."),
                };
                let source_label = match &report.source {
                    WitnessReportSource::DirectSight => "Direct sight",
                };
                WitnessReportView {
                    id: report.id.clone(),
                    witness_name: report.witness_name.clone(),
                    summary,
                    source_label: source_label.to_string(),
                    observed_day: (report.observed_at_minute / 1_440 + 1) as u32,
                }
            })
            .collect(),
        knowledge_claims: {
            let mut claims = character.known_knowledge_claims.iter().collect::<Vec<_>>();
            claims.sort_by(|a, b| {
                a.claim
                    .subject_id
                    .cmp(&b.claim.subject_id)
                    .then_with(|| a.claim.id.cmp(&b.claim.id))
                    .then_with(|| a.claim.revision.cmp(&b.claim.revision))
            });
            claims
                .into_iter()
                .map(|record| {
                    let basis_label = match record.claim.basis {
                        KnowledgeClaimBasis::DirectObservation => "Direct observation",
                        KnowledgeClaimBasis::Hearsay => "Hearsay",
                        KnowledgeClaimBasis::Inference => "Personal inference",
                    };
                    let basis_label = record.claim.origin_basis.map_or_else(
                        || basis_label.to_string(),
                        |origin| {
                            let original = match origin {
                                KnowledgeClaimBasis::DirectObservation => "direct observation",
                                KnowledgeClaimBasis::Hearsay => "hearsay",
                                KnowledgeClaimBasis::Inference => "personal inference",
                            };
                            format!("Hearsay (originally {original})")
                        },
                    );
                    crate::presentation::KnowledgeClaimView {
                        id: record.claim.id.clone(),
                        subject_id: record.claim.subject_id.clone(),
                        subject_title: record.claim.subject_title.clone(),
                        statement: record.claim.statement.clone(),
                        basis_label,
                        attribution: record.claim.attribution.as_ref().and_then(|current| {
                            let original = record
                                .claim
                                .origin_attribution
                                .as_ref()
                                .filter(|origin| *origin != current);
                            if current == &record.source_npc_name {
                                original.map(|origin| format!("Originally attributed to {origin}"))
                            } else {
                                Some(
                                    original
                                        .map(|origin| {
                                            format!("{current}; originally attributed to {origin}")
                                        })
                                        .unwrap_or_else(|| current.clone()),
                                )
                            }
                        }),
                        source_npc_name: record.source_npc_name.clone(),
                        collected_day: (record.collected_at_minute / 1_440 + 1) as u32,
                        revision: record.claim.revision,
                    }
                })
                .collect()
        },
        notes: character.notes.clone(),
    }
}

fn deduction_is_available_to(
    deduction: &crate::content::definitions::DeductionContent,
    character: &crate::model::Character,
) -> bool {
    !character.knows_conclusion(&deduction.id)
        && deduction
            .requires_evidence
            .iter()
            .all(|required| character.knows_evidence(required))
        && (deduction.requires_any_evidence.is_empty()
            || deduction
                .requires_any_evidence
                .iter()
                .any(|required| character.knows_evidence(required)))
        && deduction
            .requires_conclusions
            .iter()
            .all(|required| character.knows_conclusion(required))
        && deduction
            .requires_claims
            .iter()
            .all(|required| character.knows_knowledge_claim(required))
        && (deduction.requires_any_claims.is_empty()
            || deduction
                .requires_any_claims
                .iter()
                .any(|required| character.knows_knowledge_claim(required)))
}

fn available_deductions(state: &GameState) -> Vec<DeductionView> {
    let Some(content) = state.campaign_content.as_ref() else {
        return Vec::new();
    };
    content
        .deductions
        .iter()
        .filter(|deduction| deduction_is_available_to(deduction, &state.character))
        .map(|deduction| {
            let mut supporting_ids = deduction.requires_evidence.clone();
            supporting_ids.extend(
                deduction
                    .requires_any_evidence
                    .iter()
                    .filter(|required| state.character.knows_evidence(required))
                    .cloned(),
            );
            supporting_ids.extend(deduction.requires_conclusions.clone());
            supporting_ids.extend(deduction.requires_claims.clone());
            supporting_ids.extend(
                deduction
                    .requires_any_claims
                    .iter()
                    .filter(|required| state.character.knows_knowledge_claim(required))
                    .cloned(),
            );
            let supporting_findings = supporting_ids
                .iter()
                .map(|id| {
                    content
                        .world
                        .locations
                        .iter()
                        .flat_map(|location| location.spatial_discoveries.iter())
                        .find(|evidence| evidence.id == *id)
                        .map(|evidence| evidence.title.clone())
                        .or_else(|| {
                            content
                                .deductions
                                .iter()
                                .find(|conclusion| conclusion.id == *id)
                                .map(|conclusion| conclusion.title.clone())
                        })
                        .or_else(|| {
                            content
                                .npcs
                                .iter()
                                .flat_map(|npc| npc.knowledge_claims.iter())
                                .find(|claim| claim.id == *id)
                                .map(|claim| {
                                    format!("{}: {}", claim.subject_title, claim.statement)
                                })
                        })
                        .unwrap_or_else(|| id.clone())
                })
                .collect();
            DeductionView {
                id: deduction.id.clone(),
                title: deduction.title.clone(),
                description: deduction.description.clone(),
                supporting_findings,
            }
        })
        .collect()
}

/// Record a conclusion only when its authored prerequisites are currently known.
/// The act is character-owned and immediately synchronizes matching quest goals.
pub(crate) fn record_deduction(state: &mut GameState, deduction_id: &str) -> bool {
    let Some(deduction) = state
        .campaign_content
        .as_ref()
        .and_then(|content| {
            content
                .deductions
                .iter()
                .find(|entry| entry.id == deduction_id)
        })
        .cloned()
    else {
        return false;
    };
    if !deduction_is_available_to(&deduction, &state.character) {
        return false;
    }

    let character_name = state.character.display_name();
    let turn = state.character.turn;
    if !state.character.record_conclusion(deduction.id.clone()) {
        return false;
    }
    state.world.record_history(
        turn,
        format!(
            "{} connected the evidence and recorded the conclusion '{}'.",
            character_name, deduction.title
        ),
    );
    crate::game::quests::sync_active_quests(state);
    true
}

#[cfg(test)]
#[path = "../../tests/unit/game/character.rs"]
mod tests;
