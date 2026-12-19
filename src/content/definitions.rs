use crate::model::{KnowledgeClaim, KnowledgeClaimBasis};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignContent {
    pub version: u32,
    pub world: WorldContent,
    /// Authored conclusions that characters can record manually from learned evidence.
    #[serde(default)]
    pub deductions: Vec<DeductionContent>,
    #[serde(default)]
    pub factions: Vec<FactionContent>,
    #[serde(default)]
    pub npcs: Vec<NpcContent>,
    /// Reusable portrait layers supplied by campaign content and mods.
    #[serde(default)]
    pub character_parts: Vec<CharacterPartContent>,
    #[serde(default)]
    pub quests: Vec<QuestContent>,
    #[serde(default)]
    pub encounters: Vec<EncounterContent>,
    #[serde(default)]
    pub atmospheres: Vec<LocationAtmosphere>,
    #[serde(default)]
    pub item_visuals: Vec<ItemVisualContent>,
    /// Stable item-to-slot mappings for explicit character appearance layers.
    #[serde(default)]
    pub equipment_items: Vec<EquipmentItemContent>,
    #[serde(default)]
    pub events: Vec<EventContent>,
    #[serde(skip)]
    pub loaded_mods: Vec<ModManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldContent {
    pub region: RegionContent,
    pub locations: Vec<LocationContent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionContent {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoredExitPlacementContent {
    pub side: crate::spatial::MapExitSide,
    /// Normalized position along the playable edge axis (0 = first tile, 65535 = last).
    pub offset_q16: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationContent {
    pub id: String,
    pub name: String,
    pub description: String,
    pub dangerous: bool,
    /// Broad environmental preference used for deterministic macro placement.
    #[serde(default)]
    pub archetype: Option<crate::geography::locations::LocationArchetype>,
    #[serde(default)]
    pub exits: Vec<String>,
    /// Legacy side-only local-map edge preferences keyed by destination content ID.
    /// `exit_placements` takes precedence when both fields contain the same destination.
    #[serde(default)]
    pub exit_sides: HashMap<String, crate::spatial::MapExitSide>,
    /// Exact normalized local-map edge anchors keyed by destination content ID.
    /// These take precedence over side-only `exit_sides` entries.
    #[serde(default)]
    pub exit_placements: HashMap<String, AuthoredExitPlacementContent>,
    #[serde(default)]
    pub scene_art: Option<String>,
    /// Runtime-loaded image reference, resolved from data/assets or a mod asset directory.
    #[serde(default)]
    pub scene_image: Option<String>,
    /// Optional built-in local-map layout identifier.
    #[serde(default)]
    pub spatial_layout: Option<String>,
    /// Explicit physical environment; omitted values are inferred only where safe.
    #[serde(default)]
    pub spatial_environment: Option<crate::spatial::SpatialEnvironment>,
    /// Additional independently generated local areas owned by this location.
    #[serde(default)]
    pub spatial_areas: Vec<SpatialAreaContent>,
    /// Explicit physical passages between this location's local areas.
    #[serde(default)]
    pub spatial_area_connections: Vec<SpatialAreaConnectionContent>,
    /// Optional macro-geographic anchor and footprint for authored placement.
    #[serde(default)]
    pub geography: Option<LocationGeographyContent>,
    /// Stable, authored discoveries placed on newly generated local maps.
    #[serde(default)]
    pub spatial_discoveries: Vec<SpatialDiscoveryContent>,
}

impl LocationContent {
    /// Resolve an authored outgoing passage preference, preferring a normalized
    /// edge anchor while retaining side-only content as a legacy fallback.
    pub fn exit_preference(
        &self,
        destination_content_id: &str,
    ) -> Option<(crate::spatial::MapExitSide, Option<u16>)> {
        self.exit_placements
            .get(destination_content_id)
            .map(|placement| (placement.side, Some(placement.offset_q16)))
            .or_else(|| {
                self.exit_sides
                    .get(destination_content_id)
                    .copied()
                    .map(|side| (side, None))
            })
    }
}

/// Content-authored definition of an additional persistent spatial area.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialAreaContent {
    /// Stable identifier local to the owning location.
    pub id: String,
    pub environment: crate::spatial::SpatialEnvironment,
    #[serde(default)]
    pub layout_id: Option<String>,
    pub width: u16,
    pub height: u16,
    pub tile_size_mm: u32,
    #[serde(default)]
    pub horizontal_offset_x_mm: i64,
    #[serde(default)]
    pub horizontal_offset_z_mm: i64,
    #[serde(default)]
    pub floor_level_offset_mm: i64,
    #[serde(default)]
    pub entry_position: Option<crate::spatial::GridPosition>,
}

/// Content-authored passage between two local area IDs in the same location.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialAreaConnectionContent {
    pub id: String,
    pub source_area_id: String,
    pub source_exit_id: String,
    pub source_position: crate::spatial::GridPosition,
    pub destination_area_id: String,
    pub destination_exit_id: String,
    pub destination_position: crate::spatial::GridPosition,
    #[serde(default)]
    pub bidirectional: bool,
    /// Optional global millimetre centreline bends; omitted paths are generated directly.
    #[serde(default)]
    pub waypoints: Vec<crate::spatial_chunks::GlobalSpatialPosition>,
}

/// Optional authored macro-geographic placement for a location.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocationGeographyContent {
    /// Exact global surface coordinate; omitted for deterministic region placement.
    #[serde(default)]
    pub anchor: Option<crate::geography::MacroCoordinate>,
    /// Macro-sample radius; defaults to four samples.
    #[serde(default)]
    pub footprint_radius_samples: Option<u16>,
}

/// An authored, examinable discovery in one location's local spatial map.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialDiscoveryContent {
    pub id: String,
    pub title: String,
    pub description: String,
    /// Every listed evidence ID must be known by the current character.
    #[serde(default)]
    pub requires_evidence: Vec<String>,
    /// When non-empty, at least one listed evidence ID must be known.
    #[serde(default)]
    pub requires_any_evidence: Vec<String>,
    /// Every listed conclusion must have been recorded by the current character.
    #[serde(default)]
    pub requires_conclusions: Vec<String>,
}

/// An authored conclusion that the player must explicitly record in the Casebook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeductionContent {
    pub id: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub requires_evidence: Vec<String>,
    #[serde(default)]
    pub requires_any_evidence: Vec<String>,
    #[serde(default)]
    pub requires_conclusions: Vec<String>,
    /// Every listed authored claim must be known by the current character.
    #[serde(default)]
    pub requires_claims: Vec<String>,
    /// When non-empty, at least one listed authored claim must be known.
    #[serde(default)]
    pub requires_any_claims: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactionContent {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcContent {
    pub id: String,
    pub name: String,
    pub title: String,
    pub location_name: String,
    #[serde(default)]
    pub faction_name: Option<String>,
    #[serde(default)]
    pub memory: Vec<String>,
    #[serde(default)]
    pub portrait: Option<String>,
    /// Optional profile tags used to constrain weighted portrait-part selection.
    #[serde(default)]
    pub appearance_tags: Vec<String>,
    /// Authored accounts this NPC may share through an explicit conversation.
    #[serde(default)]
    pub knowledge_claims: Vec<KnowledgeClaim>,
}

/// Controls how a reusable character part enters a spatial composition.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterPartSelection {
    /// Weighted deterministic appearance selection for players/NPCs.
    #[default]
    Appearance,
    /// Automatically selected only while its exact condition selectors match.
    Condition,
    /// Never randomized; selected only by an authoritative explicit ID list.
    Explicit,
    /// Spatial-only anatomy: player IDs are explicit; NPCs use weighted deterministic selection.
    SpatialAppearance,
}

/// A reusable portrait or spatial character layer selected by its declared mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterPartContent {
    pub id: String,
    pub slot: String,
    #[serde(default)]
    pub selection: CharacterPartSelection,
    /// PNG asset path resolved through the mod-aware asset loader for portraits.
    /// Empty only for SpatialAppearance entries, which are excluded from portraits.
    pub asset: String,
    /// Optional directional animation atlas used by the spatial character compositor.
    /// Portrait-only parts remain valid when this is absent.
    #[serde(default)]
    pub spatial_asset: Option<String>,
    /// Optional RGBA placeholder colour used until a spatial atlas is authored.
    /// The renderer can also derive a restrained default colour from the slot.
    #[serde(default)]
    pub spatial_placeholder_color: Option<[u8; 4]>,
    /// Exact authoritative character-condition names that enable this spatial overlay.
    #[serde(default)]
    pub requires_conditions: Vec<String>,
    /// Exact authoritative character-condition names that suppress this spatial overlay.
    #[serde(default)]
    pub excludes_conditions: Vec<String>,
    #[serde(default = "default_character_part_weight")]
    pub weight: u32,
    #[serde(default)]
    pub layer: i32,
    #[serde(default)]
    pub requires_tags: Vec<String>,
    #[serde(default)]
    pub excludes_tags: Vec<String>,
}

fn default_character_part_weight() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestContent {
    pub id: String,
    pub title: String,
    pub description: String,
    pub location_name: String,
    pub faction_name: String,
    pub giver_npc_name: String,
    pub required_item_name: String,
    pub reward_item_name: String,
    /// Stable evidence IDs that must be understood to complete this quest.
    #[serde(default)]
    pub required_evidence_ids: Vec<String>,
    /// Stable conclusion IDs the character must manually record in the Casebook.
    #[serde(default)]
    pub required_deduction_ids: Vec<String>,
}

/// A weighted encounter profile that can be selected when its world conditions match.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncounterContent {
    /// Stable profile identity. Older content may omit it and remains a single
    /// legacy profile for its named location.
    #[serde(default)]
    pub id: Option<String>,
    /// Stable authored location ID. Omitted by older mods, which match by name.
    #[serde(default)]
    pub location_id: Option<String>,
    /// Optional quest identity used to credit any eligible profile for that quest.
    #[serde(default)]
    pub quest_id: Option<String>,
    /// Profiles in the same group are weighted alternatives; separate groups spawn independently.
    /// Omitted groups use the legacy-compatible single default group.
    #[serde(default)]
    pub spawn_group: Option<String>,
    /// Optional local behaviour profile; omission preserves base profiles in mods.
    #[serde(default)]
    pub behaviour: Option<crate::spatial::EncounterBehaviour>,
    pub location_name: String,
    pub enemy_name: String,
    pub enemy_hp: i32,
    pub enemy_power: i32,
    pub trophy_item_name: String,
    pub description: String,
    #[serde(default = "default_encounter_weight")]
    pub weight: u32,
    #[serde(default)]
    pub chance_percent: Option<u8>,
    #[serde(default)]
    pub conditions: Option<EncounterSpawnConditions>,
}

fn default_encounter_weight() -> u32 {
    1
}

/// World-state requirements for selecting an encounter profile.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EncounterSpawnConditions {
    #[serde(default)]
    pub night: Option<bool>,
    #[serde(default)]
    pub dangerous: Option<bool>,
    #[serde(default)]
    pub min_day: Option<u32>,
    #[serde(default)]
    pub max_day: Option<u32>,
    #[serde(default)]
    pub required_completed_quest_id: Option<String>,
    #[serde(default)]
    pub required_condition_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationAtmosphere {
    pub location_name: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemVisualContent {
    pub item_name: String,
    pub art: String,
}

/// Authoritative equipment identity and the explicit character layers it applies.
/// Item names are used only to associate existing runtime reward definitions;
/// equipped saves retain this stable ID and the selected part IDs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquipmentItemContent {
    pub id: String,
    pub item_name: String,
    pub slot: String,
    pub character_part_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EventConditionContent {
    #[serde(default)]
    pub night: Option<bool>,
    #[serde(default)]
    pub dangerous: Option<bool>,
    #[serde(default)]
    pub min_day: Option<u32>,
    #[serde(default)]
    pub max_day: Option<u32>,
    #[serde(default)]
    pub locations: Vec<String>,
    #[serde(default)]
    pub prior_event_id: Option<String>,
    #[serde(default)]
    pub faction_name: Option<String>,
    #[serde(default)]
    pub min_reputation: Option<i32>,
    #[serde(default)]
    pub max_reputation: Option<i32>,
    #[serde(default)]
    pub required_item_name: Option<String>,
    #[serde(default)]
    pub required_condition_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventEffectContent {
    Message {
        text: String,
    },
    History {
        text: String,
    },
    Pause,
    Heal {
        amount: i32,
    },
    Damage {
        amount: i32,
    },
    AddCondition {
        name: String,
        remaining: u32,
        #[serde(default)]
        penalty: i32,
        #[serde(default)]
        bonus: i32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventContent {
    pub id: String,
    pub trigger: String,
    #[serde(default)]
    pub weight: u32,
    #[serde(default)]
    pub chance_percent: Option<u8>,
    #[serde(default)]
    pub cooldown_turns: Option<u32>,
    #[serde(default)]
    pub conditions: Option<EventConditionContent>,
    pub effects: Vec<EventEffectContent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub content_file: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ContentLoadReport {
    pub content: CampaignContent,
    pub loaded_mods: Vec<ModManifest>,
    pub warnings: Vec<String>,
}

impl CampaignContent {
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.version != 1 {
            issues.push(format!(
                "content version {} is not recognized",
                self.version
            ));
        }

        validate_unique_ids(
            "location",
            self.world.locations.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );
        validate_unique_ids(
            "faction",
            self.factions.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );
        validate_unique_ids(
            "npc",
            self.npcs.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );
        validate_unique_ids(
            "investigation node",
            self.world
                .locations
                .iter()
                .flat_map(|location| location.spatial_discoveries.iter())
                .map(|discovery| discovery.id.as_str())
                .chain(
                    self.deductions
                        .iter()
                        .map(|deduction| deduction.id.as_str()),
                ),
            &mut issues,
        );
        let evidence_ids = self
            .world
            .locations
            .iter()
            .flat_map(|location| location.spatial_discoveries.iter())
            .map(|discovery| discovery.id.clone())
            .collect::<HashSet<_>>();
        let knowledge_claim_ids = self
            .npcs
            .iter()
            .flat_map(|npc| npc.knowledge_claims.iter())
            .map(|claim| claim.id.clone())
            .collect::<HashSet<_>>();
        let deduction_ids = self
            .deductions
            .iter()
            .map(|deduction| deduction.id.clone())
            .collect::<HashSet<_>>();
        let mut investigation_graph = HashMap::new();
        for discovery in self
            .world
            .locations
            .iter()
            .flat_map(|location| location.spatial_discoveries.iter())
        {
            investigation_graph.insert(
                discovery.id.clone(),
                discovery
                    .requires_evidence
                    .iter()
                    .chain(discovery.requires_any_evidence.iter())
                    .chain(discovery.requires_conclusions.iter())
                    .cloned()
                    .collect::<Vec<_>>(),
            );
        }
        for deduction in &self.deductions {
            investigation_graph.insert(
                deduction.id.clone(),
                deduction
                    .requires_evidence
                    .iter()
                    .chain(deduction.requires_any_evidence.iter())
                    .chain(deduction.requires_conclusions.iter())
                    .cloned()
                    .collect::<Vec<_>>(),
            );
        }

        for location in &self.world.locations {
            let mut area_ids = HashSet::new();
            area_ids.insert("default".to_string());
            let mut default_area_declared = false;
            for area in &location.spatial_areas {
                if area.id.trim().is_empty() {
                    issues.push(format!(
                        "location {} has a spatial area with an empty id",
                        location.id
                    ));
                } else if area.id == "default" {
                    if default_area_declared {
                        issues.push(format!(
                            "location {} declares spatial area id default more than once",
                            location.id
                        ));
                    }
                    default_area_declared = true;
                } else if !area_ids.insert(area.id.clone()) {
                    issues.push(format!(
                        "location {} declares spatial area id {} more than once",
                        location.id, area.id
                    ));
                }
                if area.environment == crate::spatial::SpatialEnvironment::Uncalibrated {
                    issues.push(format!(
                        "spatial area {} in location {} must declare a calibrated environment",
                        area.id, location.id
                    ));
                }
                if area.width == 0 || area.height == 0 || area.tile_size_mm == 0 {
                    issues.push(format!(
                        "spatial area {} in location {} must have non-zero dimensions and tile size",
                        area.id, location.id
                    ));
                }
                if area.environment == crate::spatial::SpatialEnvironment::Surface
                    && area.layout_id.is_none()
                    && area.tile_size_mm == 4_000
                    && area.floor_level_offset_mm != 0
                {
                    issues.push(format!(
                        "continuous surface area {} in location {} cannot override the sampled terrain floor",
                        area.id, location.id
                    ));
                }
                if area
                    .entry_position
                    .is_some_and(|entry| entry.x >= area.width || entry.y >= area.height)
                {
                    issues.push(format!(
                        "spatial area {} in location {} has an entry position outside its bounds",
                        area.id, location.id
                    ));
                }
                if area
                    .layout_id
                    .as_ref()
                    .is_some_and(|layout| layout.trim().is_empty())
                {
                    issues.push(format!(
                        "spatial area {} in location {} has an empty layout id",
                        area.id, location.id
                    ));
                }
            }
            let mut connection_ids = HashSet::new();
            let mut endpoint_ids = HashSet::new();
            for connection in &location.spatial_area_connections {
                if connection.id.trim().is_empty() || !connection_ids.insert(connection.id.as_str())
                {
                    issues.push(format!(
                        "location {} has an empty or duplicate spatial area connection id {}",
                        location.id, connection.id
                    ));
                }
                if connection.source_area_id == connection.destination_area_id {
                    issues.push(format!(
                        "spatial area connection {} in location {} connects an area to itself",
                        connection.id, location.id
                    ));
                }
                if !area_ids.contains(&connection.source_area_id) {
                    issues.push(format!(
                        "spatial area connection {} in location {} references unknown source area {}",
                        connection.id, location.id, connection.source_area_id
                    ));
                }
                if !area_ids.contains(&connection.destination_area_id) {
                    issues.push(format!(
                        "spatial area connection {} in location {} references unknown destination area {}",
                        connection.id, location.id, connection.destination_area_id
                    ));
                }
                if connection.source_exit_id.trim().is_empty()
                    || !endpoint_ids.insert((
                        connection.source_area_id.as_str(),
                        connection.source_exit_id.as_str(),
                    ))
                {
                    issues.push(format!(
                        "spatial area connection {} in location {} has an empty or duplicate source exit id",
                        connection.id, location.id
                    ));
                }
                if connection.destination_exit_id.trim().is_empty()
                    || !endpoint_ids.insert((
                        connection.destination_area_id.as_str(),
                        connection.destination_exit_id.as_str(),
                    ))
                {
                    issues.push(format!(
                        "spatial area connection {} in location {} has an empty or duplicate destination exit id",
                        connection.id, location.id
                    ));
                }
                for (area_id, position) in [
                    (
                        connection.source_area_id.as_str(),
                        connection.source_position,
                    ),
                    (
                        connection.destination_area_id.as_str(),
                        connection.destination_position,
                    ),
                ] {
                    if let Some(area) = location
                        .spatial_areas
                        .iter()
                        .find(|area| area.id == area_id)
                    {
                        if position.x >= area.width || position.y >= area.height {
                            issues.push(format!(
                                "spatial area connection {} in location {} places an endpoint outside area {}",
                                connection.id, location.id, area_id
                            ));
                        }
                    }
                }
            }
            for target_id in location
                .exit_sides
                .keys()
                .chain(location.exit_placements.keys())
            {
                if target_id.trim().is_empty() {
                    issues.push(format!(
                        "location {} has a passage placement with an empty destination ID",
                        location.id
                    ));
                } else if !location.exits.iter().any(|exit| exit == target_id) {
                    issues.push(format!(
                        "location {} assigns a passage placement to {} but does not declare that exit",
                        location.id, target_id
                    ));
                }
            }
            for discovery in &location.spatial_discoveries {
                validate_investigation_prerequisites(
                    "spatial discovery",
                    &discovery.id,
                    InvestigationPrerequisites {
                        required_evidence: &discovery.requires_evidence,
                        any_evidence: &discovery.requires_any_evidence,
                        required_conclusions: &discovery.requires_conclusions,
                    },
                    &evidence_ids,
                    &deduction_ids,
                    &mut issues,
                );
                if discovery.id.trim().is_empty() {
                    issues.push(format!(
                        "location {} has a spatial discovery with an empty id",
                        location.id
                    ));
                }
                if discovery.title.trim().is_empty() {
                    issues.push(format!(
                        "spatial discovery {} in location {} has an empty title",
                        discovery.id, location.id
                    ));
                }
                if discovery.description.trim().is_empty() {
                    issues.push(format!(
                        "spatial discovery {} in location {} has an empty description",
                        discovery.id, location.id
                    ));
                }
            }
        }

        for deduction in &self.deductions {
            validate_investigation_prerequisites(
                "deduction",
                &deduction.id,
                InvestigationPrerequisites {
                    required_evidence: &deduction.requires_evidence,
                    any_evidence: &deduction.requires_any_evidence,
                    required_conclusions: &deduction.requires_conclusions,
                },
                &evidence_ids,
                &deduction_ids,
                &mut issues,
            );
            let mut seen_claims = HashSet::new();
            for claim_id in deduction
                .requires_claims
                .iter()
                .chain(deduction.requires_any_claims.iter())
            {
                if claim_id.trim().is_empty() {
                    issues.push(format!(
                        "deduction {} has an empty claim prerequisite",
                        deduction.id
                    ));
                } else if !seen_claims.insert(claim_id.as_str()) {
                    issues.push(format!(
                        "deduction {} repeats claim prerequisite {}",
                        deduction.id, claim_id
                    ));
                } else if !knowledge_claim_ids.contains(claim_id) {
                    issues.push(format!(
                        "deduction {} requires unknown knowledge claim {}",
                        deduction.id, claim_id
                    ));
                }
            }
            if deduction.id.trim().is_empty() {
                issues.push("campaign has a deduction with an empty id".to_string());
            }
            if deduction.title.trim().is_empty() {
                issues.push(format!("deduction {} has an empty title", deduction.id));
            }
            if deduction.description.trim().is_empty() {
                issues.push(format!(
                    "deduction {} has an empty description",
                    deduction.id
                ));
            }
        }

        let mut visited_investigation = HashSet::new();
        for node_id in investigation_graph.keys() {
            if has_investigation_cycle(
                node_id,
                &investigation_graph,
                &mut HashSet::new(),
                &mut visited_investigation,
            ) {
                issues.push(format!(
                    "investigation prerequisites contain a cycle involving {}",
                    node_id
                ));
                break;
            }
        }

        validate_unique_ids(
            "character part",
            self.character_parts.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );
        for part in &self.character_parts {
            if part.slot.trim().is_empty() {
                issues.push(format!("character part {} has an empty slot", part.id));
            }
            if part.weight == 0 {
                issues.push(format!("character part {} has zero weight", part.id));
            }
            for condition in part
                .requires_conditions
                .iter()
                .chain(part.excludes_conditions.iter())
            {
                if condition.trim().is_empty() {
                    issues.push(format!(
                        "character part {} has an empty condition selector",
                        part.id
                    ));
                }
            }
            if part.selection == CharacterPartSelection::Condition
                && part.requires_conditions.is_empty()
                && part.excludes_conditions.is_empty()
            {
                issues.push(format!(
                    "character part {} uses condition selection without condition selectors",
                    part.id
                ));
            }
            if part.selection != CharacterPartSelection::Condition
                && (!part.requires_conditions.is_empty() || !part.excludes_conditions.is_empty())
            {
                issues.push(format!(
                    "character part {} defines condition selectors without condition selection",
                    part.id
                ));
            }
            if part.selection != CharacterPartSelection::Appearance
                && (!part.requires_tags.is_empty() || !part.excludes_tags.is_empty())
            {
                issues.push(format!(
                    "character part {} uses appearance tags with a non-appearance selection mode",
                    part.id
                ));
            }
            if part.requires_conditions.iter().any(|required| {
                part.excludes_conditions
                    .iter()
                    .any(|excluded| required == excluded)
            }) {
                issues.push(format!(
                    "character part {} both requires and excludes the same condition",
                    part.id
                ));
            }
            if part.selection == CharacterPartSelection::SpatialAppearance {
                if !part.asset.trim().is_empty() {
                    issues.push(format!(
                        "spatial-only character part {} must not define a portrait asset",
                        part.id
                    ));
                }
            } else if !(part.selection == CharacterPartSelection::Explicit
                && part.asset.trim().is_empty())
                && !is_valid_character_part_asset(&part.asset)
            {
                issues.push(format!(
                    "character part {} has an invalid portrait PNG asset reference",
                    part.id
                ));
            }
            if part
                .spatial_asset
                .as_deref()
                .is_some_and(|asset| !is_valid_character_part_asset(asset))
            {
                issues.push(format!(
                    "character part {} has an invalid spatial PNG asset reference",
                    part.id
                ));
            }
        }
        validate_unique_ids(
            "quest",
            self.quests.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );
        validate_unique_ids(
            "item visual",
            self.item_visuals
                .iter()
                .map(|entry| entry.item_name.as_str()),
            &mut issues,
        );
        validate_unique_ids(
            "equipment item definition",
            self.equipment_items.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );
        validate_unique_ids(
            "equipment item name",
            self.equipment_items
                .iter()
                .map(|entry| entry.item_name.as_str()),
            &mut issues,
        );
        let character_parts_by_id = self
            .character_parts
            .iter()
            .map(|part| (part.id.as_str(), part))
            .collect::<HashMap<_, _>>();
        for equipment in &self.equipment_items {
            if equipment.item_name.trim().is_empty() {
                issues.push(format!(
                    "equipment item {} has an empty item name",
                    equipment.id
                ));
            }
            if equipment.slot.trim().is_empty() {
                issues.push(format!("equipment item {} has an empty slot", equipment.id));
            }
            if equipment.character_part_ids.is_empty() {
                issues.push(format!(
                    "equipment item {} has no character part mappings",
                    equipment.id
                ));
            }
            let mut seen_parts = HashSet::new();
            for part_id in &equipment.character_part_ids {
                if part_id.trim().is_empty() || !seen_parts.insert(part_id.as_str()) {
                    issues.push(format!(
                        "equipment item {} contains an empty or repeated character part ID",
                        equipment.id
                    ));
                    continue;
                }
                let Some(part) = character_parts_by_id.get(part_id.as_str()) else {
                    issues.push(format!(
                        "equipment item {} references unknown character part {}",
                        equipment.id, part_id
                    ));
                    continue;
                };
                if part.selection != CharacterPartSelection::Explicit {
                    issues.push(format!(
                        "equipment item {} must reference explicit character parts; {} is not explicit",
                        equipment.id, part_id
                    ));
                }
                if part.slot != equipment.slot {
                    issues.push(format!(
                        "equipment item {} uses slot {} but character part {} uses slot {}",
                        equipment.id, equipment.slot, part_id, part.slot
                    ));
                }
            }
        }
        validate_unique_ids(
            "event",
            self.events.iter().map(|entry| entry.id.as_str()),
            &mut issues,
        );

        let location_names: HashSet<&str> = self
            .world
            .locations
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        let faction_names: HashSet<&str> = self
            .factions
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        let npc_names: HashSet<&str> = self.npcs.iter().map(|entry| entry.name.as_str()).collect();

        for location in &self.world.locations {
            for exit in &location.exits {
                if !self.world.locations.iter().any(|other| other.id == *exit) {
                    issues.push(format!(
                        "location {} exits to unknown location id {}",
                        location.id, exit
                    ));
                }
            }
        }

        for npc in &self.npcs {
            if !location_names.contains(npc.location_name.as_str()) {
                issues.push(format!(
                    "npc {} uses unknown location {}",
                    npc.id, npc.location_name
                ));
            }
            if let Some(faction_name) = npc.faction_name.as_deref() {
                if !faction_names.contains(faction_name) {
                    issues.push(format!(
                        "npc {} uses unknown faction {}",
                        npc.id, faction_name
                    ));
                }
            }
        }

        let mut claim_subject_titles = HashMap::<&str, &str>::new();
        validate_unique_ids(
            "knowledge claim",
            self.npcs
                .iter()
                .flat_map(|npc| npc.knowledge_claims.iter().map(|claim| claim.id.as_str())),
            &mut issues,
        );
        for npc in &self.npcs {
            for claim in &npc.knowledge_claims {
                if claim.id.trim().is_empty() {
                    issues.push(format!(
                        "npc {} has a knowledge claim with an empty id",
                        npc.id
                    ));
                }
                if claim.subject_id.trim().is_empty() {
                    issues.push(format!(
                        "knowledge claim {} has an empty subject id",
                        claim.id
                    ));
                }
                if claim.subject_title.trim().is_empty() {
                    issues.push(format!(
                        "knowledge claim {} has an empty subject title",
                        claim.id
                    ));
                }
                if claim.statement.trim().is_empty() {
                    issues.push(format!(
                        "knowledge claim {} has an empty statement",
                        claim.id
                    ));
                }
                if claim.basis == KnowledgeClaimBasis::Hearsay
                    && claim
                        .attribution
                        .as_deref()
                        .is_none_or(|value| value.trim().is_empty())
                {
                    issues.push(format!(
                        "hearsay claim {} must identify who the account came from",
                        claim.id
                    ));
                }
                if claim
                    .attribution
                    .as_deref()
                    .is_some_and(|value| value.trim().is_empty())
                {
                    issues.push(format!(
                        "knowledge claim {} has an empty attribution",
                        claim.id
                    ));
                }
                if let Some(title) = claim_subject_titles.get(claim.subject_id.as_str()) {
                    if *title != claim.subject_title.as_str() {
                        issues.push(format!(
                            "knowledge claim {} uses a different title for subject {}",
                            claim.id, claim.subject_id
                        ));
                    }
                } else {
                    claim_subject_titles
                        .insert(claim.subject_id.as_str(), claim.subject_title.as_str());
                }
            }
        }

        for quest in &self.quests {
            let mut required_evidence = HashSet::new();
            for evidence_id in &quest.required_evidence_ids {
                if evidence_id.trim().is_empty() {
                    issues.push(format!(
                        "quest {} has an empty required evidence ID",
                        quest.id
                    ));
                    continue;
                }
                if !required_evidence.insert(evidence_id.as_str()) {
                    issues.push(format!(
                        "quest {} repeats required evidence {}",
                        quest.id, evidence_id
                    ));
                }
                if !evidence_ids.contains(evidence_id) {
                    issues.push(format!(
                        "quest {} requires unknown spatial evidence {}",
                        quest.id, evidence_id
                    ));
                }
            }
            let mut required_deductions = HashSet::new();
            for deduction_id in &quest.required_deduction_ids {
                if deduction_id.trim().is_empty() {
                    issues.push(format!(
                        "quest {} has an empty required deduction ID",
                        quest.id
                    ));
                    continue;
                }
                if !required_deductions.insert(deduction_id.as_str()) {
                    issues.push(format!(
                        "quest {} repeats required deduction {}",
                        quest.id, deduction_id
                    ));
                }
                if !deduction_ids.contains(deduction_id) {
                    issues.push(format!(
                        "quest {} requires unknown deduction {}",
                        quest.id, deduction_id
                    ));
                }
            }
            if !location_names.contains(quest.location_name.as_str()) {
                issues.push(format!(
                    "quest {} uses unknown location {}",
                    quest.id, quest.location_name
                ));
            }
            if !faction_names.contains(quest.faction_name.as_str()) {
                issues.push(format!(
                    "quest {} uses unknown faction {}",
                    quest.id, quest.faction_name
                ));
            }
            if !npc_names.contains(quest.giver_npc_name.as_str()) {
                issues.push(format!(
                    "quest {} uses unknown giver {}",
                    quest.id, quest.giver_npc_name
                ));
            }
        }

        validate_unique_ids(
            "encounter profile",
            self.encounters
                .iter()
                .filter_map(|entry| entry.id.as_deref()),
            &mut issues,
        );
        let location_ids = self
            .world
            .locations
            .iter()
            .map(|location| location.id.as_str())
            .collect::<HashSet<_>>();
        let quest_ids = self
            .quests
            .iter()
            .map(|quest| (quest.id.as_str(), quest.location_name.as_str()))
            .collect::<HashMap<_, _>>();
        for encounter in &self.encounters {
            if !location_names.contains(encounter.location_name.as_str()) {
                issues.push(format!(
                    "encounter {} uses unknown location {}",
                    encounter.enemy_name, encounter.location_name
                ));
            }
            if encounter
                .id
                .as_deref()
                .is_some_and(|id| id.trim().is_empty())
            {
                issues.push(format!(
                    "encounter profile for {} has an empty stable ID",
                    encounter.location_name
                ));
            }
            if let Some(location_id) = encounter.location_id.as_deref() {
                if !location_ids.contains(location_id) {
                    issues.push(format!(
                        "encounter profile {} uses unknown location ID {}",
                        encounter.id.as_deref().unwrap_or(&encounter.enemy_name),
                        location_id
                    ));
                } else if self
                    .world
                    .locations
                    .iter()
                    .find(|location| location.id == location_id)
                    .is_some_and(|location| location.name != encounter.location_name)
                {
                    issues.push(format!(
                        "encounter profile {} has a location ID/name mismatch",
                        encounter.id.as_deref().unwrap_or(&encounter.enemy_name)
                    ));
                }
            }
            if encounter.enemy_name.trim().is_empty()
                || encounter.description.trim().is_empty()
                || encounter.trophy_item_name.trim().is_empty()
                || encounter.enemy_hp <= 0
                || encounter.enemy_power < 0
            {
                issues.push(format!(
                    "encounter profile {} has an invalid name, description, reward, or combat profile",
                    encounter.id.as_deref().unwrap_or(&encounter.location_name)
                ));
            }
            if encounter.weight == 0 {
                issues.push(format!(
                    "encounter profile {} has zero weight",
                    encounter.id.as_deref().unwrap_or(&encounter.location_name)
                ));
            }
            if let Some(behaviour) = encounter.behaviour {
                if behaviour.movement == crate::spatial::EncounterMovement::Roaming
                    && (behaviour.detection_range == 0
                        || behaviour.detection_range > 32
                        || behaviour.roaming_radius == 0
                        || behaviour.roaming_radius > 32
                        || behaviour.action_interval_minutes == 0
                        || behaviour.action_interval_minutes > 120)
                {
                    issues.push(format!(
                        "roaming encounter profile {} has an invalid detection range, roaming radius, or action interval",
                        encounter.id.as_deref().unwrap_or(&encounter.location_name)
                    ));
                }
            }
            if encounter
                .spawn_group
                .as_deref()
                .is_some_and(|group| group.trim().is_empty())
            {
                issues.push(format!(
                    "encounter profile {} has an empty spawn group",
                    encounter.id.as_deref().unwrap_or(&encounter.location_name)
                ));
            }
            if encounter.chance_percent.is_some_and(|chance| chance > 100) {
                issues.push(format!(
                    "encounter profile {} has an invalid chance",
                    encounter.id.as_deref().unwrap_or(&encounter.location_name)
                ));
            }
            if let Some(quest_id) = encounter.quest_id.as_deref() {
                match quest_ids.get(quest_id) {
                    None => issues.push(format!(
                        "encounter profile {} uses unknown quest ID {}",
                        encounter.id.as_deref().unwrap_or(&encounter.location_name),
                        quest_id
                    )),
                    Some(quest_location) if *quest_location != encounter.location_name.as_str() => {
                        issues.push(format!(
                            "encounter profile {} is assigned to a quest at a different location",
                            encounter.id.as_deref().unwrap_or(&encounter.location_name)
                        ));
                    }
                    _ => {}
                }
            }
            if let Some(conditions) = &encounter.conditions {
                if let (Some(min_day), Some(max_day)) = (conditions.min_day, conditions.max_day) {
                    if min_day > max_day {
                        issues.push(format!(
                            "encounter profile {} has min_day greater than max_day",
                            encounter.id.as_deref().unwrap_or(&encounter.location_name)
                        ));
                    }
                }
                if let Some(quest_id) = conditions.required_completed_quest_id.as_deref() {
                    if !quest_ids.contains_key(quest_id) {
                        issues.push(format!(
                            "encounter profile {} requires unknown completed quest {}",
                            encounter.id.as_deref().unwrap_or(&encounter.location_name),
                            quest_id
                        ));
                    }
                }
                if conditions
                    .required_condition_name
                    .as_deref()
                    .is_some_and(|name| name.trim().is_empty())
                {
                    issues.push(format!(
                        "encounter profile {} has an empty required condition name",
                        encounter.id.as_deref().unwrap_or(&encounter.location_name)
                    ));
                }
            }
        }

        for event in &self.events {
            if event.id.trim().is_empty() {
                issues.push("event has an empty id".to_string());
            }
            if event.trigger.trim().is_empty() {
                issues.push(format!("event {} has an empty trigger", event.id));
            }
            if event.weight == 0 {
                issues.push(format!("event {} has zero weight", event.id));
            }
            if let Some(chance) = event.chance_percent {
                if chance > 100 {
                    issues.push(format!("event {} has invalid chance {}", event.id, chance));
                }
            }
            if event.effects.is_empty() {
                issues.push(format!("event {} has no effects", event.id));
            }
            if let Some(conditions) = &event.conditions {
                for location in &conditions.locations {
                    if !location_names.contains(location.as_str()) {
                        issues.push(format!(
                            "event {} uses unknown location {}",
                            event.id, location
                        ));
                    }
                }
                if let (Some(min_day), Some(max_day)) = (conditions.min_day, conditions.max_day) {
                    if min_day > max_day {
                        issues.push(format!(
                            "event {} has min_day greater than max_day",
                            event.id
                        ));
                    }
                }
                if let Some(faction_name) = conditions.faction_name.as_deref() {
                    if !faction_names.contains(faction_name) {
                        issues.push(format!(
                            "event {} uses unknown faction {}",
                            event.id, faction_name
                        ));
                    }
                }
                if (conditions.min_reputation.is_some() || conditions.max_reputation.is_some())
                    && conditions.faction_name.as_deref().is_none()
                {
                    issues.push(format!(
                        "event {} has a reputation condition without a faction_name",
                        event.id
                    ));
                }
                if let (Some(min_reputation), Some(max_reputation)) =
                    (conditions.min_reputation, conditions.max_reputation)
                {
                    if min_reputation > max_reputation {
                        issues.push(format!(
                            "event {} has min_reputation greater than max_reputation",
                            event.id
                        ));
                    }
                }
                if conditions
                    .required_item_name
                    .as_deref()
                    .map(|name| name.trim().is_empty())
                    .unwrap_or(false)
                {
                    issues.push(format!(
                        "event {} has an empty required_item_name",
                        event.id
                    ));
                }
                if conditions
                    .required_condition_name
                    .as_deref()
                    .map(|name| name.trim().is_empty())
                    .unwrap_or(false)
                {
                    issues.push(format!(
                        "event {} has an empty required_condition_name",
                        event.id
                    ));
                }
            }
        }

        for atmosphere in &self.atmospheres {
            if !location_names.contains(atmosphere.location_name.as_str()) {
                issues.push(format!(
                    "atmosphere uses unknown location {}",
                    atmosphere.location_name
                ));
            }
        }

        issues
    }

    pub fn encounter_for(&self, location_name: &str) -> Option<&EncounterContent> {
        self.encounters
            .iter()
            .find(|entry| entry.location_name == location_name)
    }

    /// All profiles authored for a stable location ID. Legacy profiles without
    /// a location ID are included by their existing location-name reference.
    pub fn encounter_profiles_for_location(
        &self,
        location_id: &str,
        location_name: &str,
    ) -> Vec<&EncounterContent> {
        self.encounters
            .iter()
            .filter(|entry| {
                entry.location_id.as_deref() == Some(location_id)
                    || (entry.location_id.is_none() && entry.location_name == location_name)
            })
            .collect()
    }

    pub fn location_art_for(&self, location_name: &str) -> Option<&str> {
        self.world
            .locations
            .iter()
            .find(|entry| entry.name == location_name)
            .and_then(|entry| entry.scene_art.as_deref())
    }

    pub fn location_scene_image_for(&self, location_name: &str) -> Option<&str> {
        self.world
            .locations
            .iter()
            .find(|entry| entry.name == location_name)
            .and_then(|entry| entry.scene_image.as_deref())
    }

    pub fn portrait_for(&self, npc_name: &str) -> Option<&str> {
        self.npcs
            .iter()
            .find(|entry| entry.name == npc_name)
            .and_then(|entry| entry.portrait.as_deref())
    }

    pub fn appearance_tags_for(&self, npc_name: &str) -> &[String] {
        self.npcs
            .iter()
            .find(|entry| entry.name == npc_name)
            .map(|entry| entry.appearance_tags.as_slice())
            .unwrap_or(&[])
    }

    pub fn item_art_for(&self, item_name: &str) -> Option<&str> {
        self.item_visuals
            .iter()
            .find(|entry| entry.item_name == item_name)
            .map(|entry| entry.art.as_str())
    }
}

#[derive(Debug, Clone, Copy)]
struct InvestigationPrerequisites<'a> {
    required_evidence: &'a [String],
    any_evidence: &'a [String],
    required_conclusions: &'a [String],
}

fn validate_investigation_prerequisites(
    kind: &str,
    id: &str,
    prerequisites: InvestigationPrerequisites<'_>,
    evidence_ids: &HashSet<String>,
    deduction_ids: &HashSet<String>,
    issues: &mut Vec<String>,
) {
    let mut seen_evidence = HashSet::new();
    for prerequisite in prerequisites
        .required_evidence
        .iter()
        .chain(prerequisites.any_evidence.iter())
    {
        if prerequisite.trim().is_empty() {
            issues.push(format!("{kind} {id} has an empty evidence prerequisite"));
            continue;
        }
        if !seen_evidence.insert(prerequisite.as_str()) {
            issues.push(format!(
                "{kind} {id} repeats evidence prerequisite {prerequisite}"
            ));
        }
        if !evidence_ids.contains(prerequisite) {
            issues.push(format!(
                "{kind} {id} requires unknown spatial evidence {prerequisite}"
            ));
        }
    }
    let mut seen_conclusions = HashSet::new();
    for prerequisite in prerequisites.required_conclusions {
        if prerequisite.trim().is_empty() {
            issues.push(format!("{kind} {id} has an empty conclusion prerequisite"));
            continue;
        }
        if !seen_conclusions.insert(prerequisite.as_str()) {
            issues.push(format!(
                "{kind} {id} repeats conclusion prerequisite {prerequisite}"
            ));
        }
        if prerequisite.as_str() == id {
            issues.push(format!("{kind} {id} cannot require itself as a conclusion"));
        } else if !deduction_ids.contains(prerequisite) {
            issues.push(format!(
                "{kind} {id} requires unknown deduction {prerequisite}"
            ));
        }
    }
}

fn has_investigation_cycle(
    evidence_id: &str,
    graph: &HashMap<String, Vec<String>>,
    visiting: &mut HashSet<String>,
    visited: &mut HashSet<String>,
) -> bool {
    if visited.contains(evidence_id) {
        return false;
    }
    if !visiting.insert(evidence_id.to_string()) {
        return true;
    }
    if let Some(prerequisites) = graph.get(evidence_id) {
        for prerequisite in prerequisites {
            if has_investigation_cycle(prerequisite, graph, visiting, visited) {
                return true;
            }
        }
    }
    visiting.remove(evidence_id);
    visited.insert(evidence_id.to_string());
    false
}

fn validate_unique_ids<'a, I>(kind: &str, ids: I, issues: &mut Vec<String>)
where
    I: Iterator<Item = &'a str>,
{
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            issues.push(format!("duplicate {} id {}", kind, id));
        }
    }
}

fn is_valid_character_part_asset(reference: &str) -> bool {
    !reference.trim().is_empty()
        && reference.ends_with(".png")
        && !reference.starts_with('/')
        && !reference.contains('\\')
        && reference
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

fn default_true() -> bool {
    true
}
