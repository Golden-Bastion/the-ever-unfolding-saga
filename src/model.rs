use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::content::{load_campaign_content, CampaignContent};
use crate::geography::local_surface::LocalSurfaceMap;
use crate::geography::routes::RouteCrossingKind;
use crate::geography::{RegionCoordinate, GEOGRAPHY_RULESET_VERSION};
use crate::spatial::{
    ExplorationSession, GridPosition, LocalMap, SpatialArea, SpatialAreaBlueprint,
    SpatialAreaConnection, SpatialActorOwnership, SpatialEntityKind, SpatialEnvironment,
    SpatialSurfaceGeneration,
};
use crate::spatial_chunks::{GlobalSpatialPosition, MILLIMETRES_PER_WORLD_UNIT};

pub type EntityId = u64;
const MAX_HISTORY_ENTRIES: usize = 500;

pub(crate) fn is_internal_memory_entry(entry: &str) -> bool {
    entry.starts_with("[authored anchor]")
        || entry.starts_with("[generated relationship]")
        || entry.starts_with("A generated faction shaped by")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WorldMode {
    New,
    Inherited,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorldGenerationMetadata {
    pub seed: u64,
    pub region_count: usize,
    pub location_count: usize,
    pub extra_edges: usize,
    /// Version of the deterministic macro-geography rules used by this world.
    /// Zero is retained for saves created before geography metadata existed.
    #[serde(default)]
    pub geography_ruleset_version: u32,
}

/// Direction in which a persistent world route can be travelled.
/// Endpoint A is always the lower numeric location ID, so directionality has
/// the same meaning regardless of the order used when constructing a route.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum RouteDirection {
    #[default]
    Bidirectional,
    AtoB,
    BtoA,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorldRoute {
    /// Stable route identity, independent of display names and map positions.
    pub id: String,
    /// Lower of the two endpoint location IDs.
    pub location_a_id: EntityId,
    /// Higher of the two endpoint location IDs.
    pub location_b_id: EntityId,
    pub direction: RouteDirection,
    /// Derived once from endpoint geography and persisted with the route.
    #[serde(default)]
    pub geography: Option<crate::geography::routes::RouteGeography>,
}

/// Persistent, user/world-authored changes associated with a generated waterbody.
///
/// Generated waterbody geometry and identity remain derived from geography.
/// This record stores only explicit changes, with property names and values
/// intentionally generic until gameplay systems define authoritative semantics.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct WaterbodyModification {
    pub waterbody_id: String,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
}

/// Sparse, world-owned deformation of one global one-metre surface vertex.
///
/// The coordinate is independent of any location, local map, or runtime chunk.
/// Elevation is an offset from deterministic generated terrain, in millimetres;
/// positive values raise the vertex and negative values excavate it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SurfaceVertexModification {
    pub x_mm: i64,
    pub z_mm: i64,
    pub elevation_delta_mm: i64,
}

impl SurfaceVertexModification {
    pub fn is_valid(&self) -> bool {
        self.x_mm.rem_euclid(MILLIMETRES_PER_WORLD_UNIT) == 0
            && self.z_mm.rem_euclid(MILLIMETRES_PER_WORLD_UNIT) == 0
            && self.elevation_delta_mm != 0
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfrastructureKind {
    Road,
    Trail,
    Ford,
    Bridge,
    Ferry,
    MountainPass,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfrastructureConstruction {
    #[default]
    Natural,
    Planned,
    UnderConstruction,
    Built,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfrastructureCondition {
    #[default]
    Operational,
    Degraded,
    Closed,
    Destroyed,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfrastructureAccess {
    #[default]
    Public,
    PermissionRequired,
    Private,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InfrastructureOwner {
    pub kind: InfrastructureOwnerKind,
    pub id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfrastructureOwnerKind {
    Faction,
    Settlement,
    Character,
    Organization,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteInfrastructureRecord {
    pub id: String,
    pub route_id: String,
    #[serde(default)]
    pub crossing_index: Option<u16>,
    pub kind: InfrastructureKind,
    #[serde(default)]
    pub construction: InfrastructureConstruction,
    #[serde(default)]
    pub condition: InfrastructureCondition,
    #[serde(default)]
    pub owner: Option<InfrastructureOwner>,
    #[serde(default)]
    pub access: InfrastructureAccess,
}

impl RouteInfrastructureRecord {
    pub fn is_available(&self) -> bool {
        let construction_allows_use = matches!(
            self.construction,
            InfrastructureConstruction::Natural | InfrastructureConstruction::Built
        );
        let requires_built = matches!(
            self.kind,
            InfrastructureKind::Road | InfrastructureKind::Bridge | InfrastructureKind::Ferry
        );
        construction_allows_use
            && (!requires_built || self.construction == InfrastructureConstruction::Built)
            && matches!(
                self.condition,
                InfrastructureCondition::Operational | InfrastructureCondition::Degraded
            )
            && self.access == InfrastructureAccess::Public
    }

    pub fn unavailable_reason(&self) -> Option<&'static str> {
        if matches!(
            self.construction,
            InfrastructureConstruction::Planned | InfrastructureConstruction::UnderConstruction
        ) {
            return Some("This infrastructure is not finished yet.");
        }
        if matches!(
            self.kind,
            InfrastructureKind::Road | InfrastructureKind::Bridge | InfrastructureKind::Ferry
        ) && self.construction != InfrastructureConstruction::Built
        {
            return Some("This infrastructure has not been constructed.");
        }
        match self.condition {
            InfrastructureCondition::Closed => {
                return Some("This infrastructure is currently closed.");
            }
            InfrastructureCondition::Destroyed => {
                return Some("This infrastructure has been destroyed.");
            }
            InfrastructureCondition::Operational | InfrastructureCondition::Degraded => {}
        }
        match self.access {
            InfrastructureAccess::PermissionRequired => {
                Some("This infrastructure requires permission to use.")
            }
            InfrastructureAccess::Private => Some("This infrastructure is private."),
            InfrastructureAccess::Public => None,
        }
    }
}

impl WorldRoute {
    pub fn new(
        id: impl Into<String>,
        first_location_id: EntityId,
        second_location_id: EntityId,
        direction: RouteDirection,
    ) -> Self {
        let (location_a_id, location_b_id, direction) = if first_location_id <= second_location_id {
            (first_location_id, second_location_id, direction)
        } else {
            let direction = match direction {
                RouteDirection::Bidirectional => RouteDirection::Bidirectional,
                RouteDirection::AtoB => RouteDirection::BtoA,
                RouteDirection::BtoA => RouteDirection::AtoB,
            };
            (second_location_id, first_location_id, direction)
        };
        Self {
            id: id.into(),
            location_a_id,
            location_b_id,
            direction,
            geography: None,
        }
    }

    pub fn connects(&self, first_location_id: EntityId, second_location_id: EntityId) -> bool {
        (self.location_a_id == first_location_id && self.location_b_id == second_location_id)
            || (self.location_a_id == second_location_id && self.location_b_id == first_location_id)
    }

    pub fn allows_travel(&self, source_id: EntityId, destination_id: EntityId) -> bool {
        if source_id == self.location_a_id && destination_id == self.location_b_id {
            return matches!(
                self.direction,
                RouteDirection::Bidirectional | RouteDirection::AtoB
            );
        }
        if source_id == self.location_b_id && destination_id == self.location_a_id {
            return matches!(
                self.direction,
                RouteDirection::Bidirectional | RouteDirection::BtoA
            );
        }
        false
    }

    pub fn destination_from(&self, source_id: EntityId) -> Option<EntityId> {
        if self.allows_travel(source_id, self.location_b_id) {
            Some(self.location_b_id)
        } else if self.allows_travel(source_id, self.location_a_id) {
            Some(self.location_a_id)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ThreatState {
    pub active: bool,
    pub source_location_id: Option<EntityId>,
    pub label: String,
    pub description: String,
}

impl ThreatState {
    pub fn activate(
        &mut self,
        source_location_id: EntityId,
        label: impl Into<String>,
        description: impl Into<String>,
    ) {
        self.active = true;
        self.source_location_id = Some(source_location_id);
        self.label = label.into();
        self.description = description.into();
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocationGeographyRecord {
    pub location_id: EntityId,
    pub stable_key: String,
    pub anchor: crate::geography::MacroCoordinate,
    #[serde(default = "default_location_footprint_radius")]
    pub footprint_radius_samples: u16,
}
fn default_location_footprint_radius() -> u16 {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub id: EntityId,
    pub name: String,
    pub mode: WorldMode,
    pub next_id: EntityId,
    #[serde(default)]
    pub generation: Option<WorldGenerationMetadata>,
    #[serde(default)]
    pub geography_seed: Option<u64>,
    #[serde(default)]
    pub geography_ruleset_version: u32,
    /// Version of the physical underground elevation model used by this world.
    #[serde(default)]
    pub cave_elevation_model_version: u32,
    #[serde(default)]
    pub geography_embedding_version: u32,
    #[serde(default)]
    pub location_geography: Vec<LocationGeographyRecord>,
    pub regions: Vec<Region>,
    pub locations: Vec<Location>,
    /// Authoritative persistent connections between world locations.
    #[serde(default)]
    pub routes: Vec<WorldRoute>,
    /// Stable route IDs physically discovered by exploring local passages.
    #[serde(default)]
    pub discovered_route_ids: Vec<String>,
    /// Regions whose broad macro-geography has been surveyed by visiting them.
    #[serde(default)]
    pub surveyed_region_ids: Vec<EntityId>,
    /// One-time migration marker for the hybrid cartography rules.
    #[serde(default)]
    pub cartography_version: u8,
    /// Explicit changes to deterministically generated lakes and other waterbodies.
    #[serde(default)]
    pub waterbody_modifications: Vec<WaterbodyModification>,
    /// Sparse deformations of globally addressed one-metre surface vertices.
    #[serde(default)]
    surface_vertex_modifications: Vec<SurfaceVertexModification>,
    /// Runtime-only token used to skip unchanged chunk invalidation scans.
    #[serde(skip)]
    surface_vertex_modification_revision: u64,
    /// Persistent infrastructure state; absent from older saves by default.
    #[serde(default)]
    pub route_infrastructure: Vec<RouteInfrastructureRecord>,
    pub history: Vec<HistoryEntry>,
    /// Current two-hour world-time slot (12 slots per day).
    #[serde(default)]
    pub time_points: u32,
    /// Elapsed minutes within the current two-hour slot (0..119).
    #[serde(default)]
    pub minutes_into_time_point: u8,
    #[serde(default)]
    pub day: u32,
    #[serde(default, alias = "completed_quest_titles")]
    pub completed_quest_ids: Vec<String>,
    #[serde(default)]
    pub event_cooldowns: Vec<EventCooldown>,
    /// Authored descriptors for areas that have not necessarily been materialized.
    #[serde(default)]
    pub spatial_area_blueprints: Vec<SpatialAreaBlueprint>,
    /// Persistent physical passages connecting areas within the same location.
    #[serde(default)]
    pub spatial_area_connections: Vec<SpatialAreaConnection>,
    /// Authoritative actor-to-area ownership, independent of area residency.
    #[serde(default)]
    pub spatial_actor_ownership: Vec<SpatialActorOwnership>,
    /// Authoritative persistent spatial areas, regenerated from pinned provenance on load.
    #[serde(default)]
    pub spatial_areas: Vec<SpatialArea>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct EventCooldown {
    pub event_id: String,
    pub ready_at_turn: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Region {
    pub id: EntityId,
    pub name: String,
    pub description: String,
    pub location_ids: Vec<EntityId>,
    /// Stable signed chunk coordinate in the shared macro-geography lattice.
    /// `None` is reserved for existing worlds awaiting compatibility embedding.
    #[serde(default)]
    pub coordinate: Option<RegionCoordinate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub id: EntityId,
    pub name: String,
    pub description: String,
    pub region_id: EntityId,
    #[serde(default)]
    pub dangerous: bool,
    #[serde(default)]
    pub corpse_ids: Vec<EntityId>,
    /// Legacy adjacency data read from pre-route saves. Rebuilt from world routes
    /// after loading and omitted from new saves to avoid duplicate authority.
    #[serde(default, skip_serializing)]
    pub exits: Vec<EntityId>,
    /// Content-selected spatial layout for newly generated local maps.
    /// Existing maps remain authoritative after creation.
    #[serde(default)]
    pub spatial_layout: Option<String>,
    /// Authored or migrated physical environment classification for spatial areas.
    #[serde(default)]
    pub spatial_environment: Option<SpatialEnvironment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: EntityId,
    pub turn: u32,
    pub text: String,
    #[serde(default)]
    pub entry_type: HistoryEntryType,
    #[serde(default)]
    pub event_id: Option<String>,
    #[serde(default)]
    pub location_name: Option<String>,
    #[serde(default)]
    pub outcome: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub enum HistoryEntryType {
    #[default]
    Narrative,
    Event,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WitnessReportSource {
    DirectSight,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WitnessedEvent {
    EncounterDefeated {
        encounter_id: String,
        player_name: String,
        enemy_name: String,
        location_id: EntityId,
        location_name: String,
    },
}

/// The epistemic basis attached to an authored or acquired knowledge claim.
/// It describes how the source says they know something, not whether it is true.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeClaimBasis {
    DirectObservation,
    Hearsay,
    Inference,
}

/// A stable, content-authored assertion held by an NPC. Claims sharing a subject
/// ID address the same question and can be compared without assuming either is true.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KnowledgeClaim {
    pub id: String,
    pub subject_id: String,
    pub subject_title: String,
    pub statement: String,
    pub basis: KnowledgeClaimBasis,
    #[serde(default)]
    pub attribution: Option<String>,
    /// Original basis before this account was passed between NPCs.
    #[serde(default)]
    pub origin_basis: Option<KnowledgeClaimBasis>,
    /// Original attribution retained as a provenance breadcrumb across retellings.
    #[serde(default)]
    pub origin_attribution: Option<String>,
    /// Increasing revision for explicit corrections to an earlier account.
    #[serde(default)]
    pub revision: u32,
    /// Authored assertion that the source knowingly intends to mislead.
    /// This is simulation metadata and is never exposed as a player-facing truth label.
    #[serde(default)]
    pub deliberately_deceptive: bool,
}

/// A character's own record of a claim received from a particular NPC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CollectedKnowledgeClaim {
    pub claim: KnowledgeClaim,
    pub source_npc_id: EntityId,
    /// Stable authored NPC identity when the source is campaign content.
    #[serde(default)]
    pub source_npc_content_id: Option<String>,
    pub source_npc_name: String,
    pub collected_at_minute: u64,
}

/// An NPC's retained first-hand observation, transferable only through an
/// explicit conversation. The source records provenance, not infallibility.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WitnessReport {
    pub id: String,
    pub witness_npc_id: EntityId,
    pub witness_name: String,
    pub source: WitnessReportSource,
    pub observed_at_minute: u64,
    pub event: WitnessedEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub id: EntityId,
    pub name: String,
    pub title: String,
    /// Stable modular portrait-part IDs selected during character creation.
    #[serde(default)]
    pub appearance_parts: Vec<String>,
    /// Evidence this character has personally examined and understood.
    /// World maps retain physical discoveries separately across lives.
    #[serde(default)]
    pub known_evidence_ids: Vec<String>,
    /// Conclusions this character has deliberately recorded in the Casebook.
    #[serde(default)]
    pub known_conclusion_ids: Vec<String>,
    /// Witness accounts this character has explicitly collected from their sources.
    #[serde(default)]
    pub known_witness_reports: Vec<WitnessReport>,
    /// Claims this character explicitly collected; these are not inherited by successors.
    #[serde(default)]
    pub known_knowledge_claims: Vec<CollectedKnowledgeClaim>,
    /// Explicit equipment references; equipped items remain in inventory.
    #[serde(default)]
    pub equipped_items: Vec<EquippedItem>,
    /// The active quest this character has chosen to follow on the World Map.
    #[serde(default)]
    pub tracked_quest_id: Option<EntityId>,
    pub hp: i32,
    pub max_hp: i32,
    pub location_id: EntityId,
    /// Absolute position while the character occupies calibrated outdoor surface space.
    /// Uncalibrated interiors and underground locations retain their local representation.
    #[serde(default)]
    pub global_spatial_position: Option<GlobalSpatialPosition>,
    pub inventory: Vec<Item>,
    pub alive: bool,
    pub turn: u32,
    #[serde(default)]
    pub experience: u32,
    #[serde(default = "default_character_level")]
    pub level: u32,
    #[serde(default)]
    pub attributes: Attributes,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    pub notes: Vec<String>,
    /// Character-specific active spatial exploration session, if any.
    #[serde(default)]
    pub exploration_session: Option<ExplorationSession>,
    /// Exact continuous local-map position in tile coordinates.
    #[serde(default)]
    pub exploration_position: Option<ExplorationPosition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExplorationPosition {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Attributes {
    #[serde(default)]
    pub might: i32,
    #[serde(default)]
    pub insight: i32,
    #[serde(default)]
    pub endurance: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Condition {
    pub name: String,
    #[serde(default)]
    pub remaining: u32,
    #[serde(default)]
    pub penalty: i32,
    #[serde(default)]
    pub bonus: i32,
}

impl Condition {
    pub fn new(name: impl Into<String>, remaining: u32, penalty: i32) -> Self {
        Self {
            name: name.into(),
            remaining,
            penalty,
            bonus: 0,
        }
    }
}

fn default_character_level() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: EntityId,
    pub name: String,
    pub description: String,
}

/// Authoritative equipment reference. The item remains in inventory; this record
/// only declares that the item occupies a slot and supplies stable visual IDs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EquippedItem {
    pub item_id: EntityId,
    pub definition_id: String,
    pub slot: String,
    #[serde(default)]
    pub character_part_ids: Vec<String>,
}

/// Renderer-neutral semantic description retained when a character dies.
/// Asset paths, Bevy handles, and composed image data are deliberately excluded.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CharacterAppearanceSnapshot {
    #[serde(default)]
    pub part_ids: Vec<String>,
    #[serde(default)]
    pub condition_names: Vec<String>,
    #[serde(default)]
    pub layers: Vec<CharacterAppearanceLayerSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CharacterAppearanceLayerSnapshot {
    pub id: String,
    pub slot: String,
    pub layer: i32,
    pub placeholder_color: [u8; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Corpse {
    pub id: EntityId,
    pub former_name: String,
    pub former_title: String,
    pub location_id: EntityId,
    /// Absolute world position once this corpse has been placed in the continuous spatial world.
    /// Older saves retain their location/local-map placement until an explicit migration assigns it.
    #[serde(default)]
    pub global_spatial_position: Option<GlobalSpatialPosition>,
    pub turn_of_death: u32,
    pub inventory: Vec<Item>,
    /// Equipment state at death, retained for recovery/history rather than inherited.
    #[serde(default)]
    pub equipped_items: Vec<EquippedItem>,
    /// Stable appearance identifiers and placeholder metadata captured at death.
    #[serde(default)]
    pub appearance: CharacterAppearanceSnapshot,
    pub epitaph: String,
    #[serde(default)]
    pub scavenged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Faction {
    pub id: EntityId,
    pub name: String,
    #[serde(default)]
    pub reputation: i32,
    #[serde(default)]
    pub memory: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Npc {
    pub id: EntityId,
    pub name: String,
    pub title: String,
    pub location_id: EntityId,
    /// Absolute world position once this NPC has been placed in the continuous spatial world.
    /// Older saves retain their location/local-map placement until an explicit migration assigns it.
    #[serde(default)]
    pub global_spatial_position: Option<GlobalSpatialPosition>,
    /// Stable campaign identity; procedural NPCs have no authored content ID.
    #[serde(default)]
    pub content_id: Option<String>,
    #[serde(default)]
    pub faction_id: Option<EntityId>,
    #[serde(default)]
    pub memory: Vec<String>,
    /// Structured first-hand observations retained by this NPC.
    #[serde(default)]
    pub witness_reports: Vec<WitnessReport>,
    /// Authored and acquired claims retained by this NPC.
    #[serde(default)]
    pub knowledge_claims: Vec<KnowledgeClaim>,
    /// Last active local-world minute in which this NPC exchanged information.
    #[serde(default)]
    pub last_knowledge_exchange_minute: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuestObjectiveKind {
    #[default]
    AcquireItem,
    VisitLocation,
    DefeatEnemy,
    DiscoverEvidence,
    RecordDeduction,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct QuestObjective {
    pub kind: QuestObjectiveKind,
    pub target: String,
    #[serde(default = "default_objective_required")]
    pub required: u32,
    #[serde(default)]
    pub progress: u32,
    #[serde(default)]
    pub completed: bool,
    /// Optional presentation label; target remains the stable evidence ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_label: Option<String>,
}

fn default_objective_required() -> u32 {
    1
}

impl QuestObjective {
    pub fn new(kind: QuestObjectiveKind, target: impl Into<String>, required: u32) -> Self {
        let required = required.max(1);
        Self {
            kind,
            target: target.into(),
            required,
            progress: 0,
            completed: false,
            target_label: None,
        }
    }

    pub fn discover_evidence(evidence_id: impl Into<String>, label: impl Into<String>) -> Self {
        let mut objective = Self::new(QuestObjectiveKind::DiscoverEvidence, evidence_id, 1);
        objective.target_label = Some(label.into());
        objective
    }

    pub fn record_deduction(deduction_id: impl Into<String>, label: impl Into<String>) -> Self {
        let mut objective = Self::new(QuestObjectiveKind::RecordDeduction, deduction_id, 1);
        objective.target_label = Some(label.into());
        objective
    }

    pub fn display_label(&self) -> String {
        match self.kind {
            QuestObjectiveKind::AcquireItem => format!("Acquire {}", self.target),
            QuestObjectiveKind::VisitLocation => format!("Visit {}", self.target),
            QuestObjectiveKind::DefeatEnemy => format!(
                "Defeat {}",
                self.target_label.as_deref().unwrap_or(&self.target)
            ),
            QuestObjectiveKind::DiscoverEvidence => format!(
                "Discover {}",
                self.target_label.as_deref().unwrap_or(&self.target)
            ),
            QuestObjectiveKind::RecordDeduction => format!(
                "Conclude {}",
                self.target_label.as_deref().unwrap_or(&self.target)
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Quest {
    pub id: EntityId,
    #[serde(default)]
    pub content_id: String,
    pub title: String,
    pub description: String,
    pub target_location_id: EntityId,
    pub faction_id: EntityId,
    #[serde(default)]
    pub giver_npc_id: EntityId,
    #[serde(default)]
    pub required_item_name: String,
    #[serde(default)]
    pub reward_item_name: String,
    #[serde(default)]
    pub objectives: Vec<QuestObjective>,
    #[serde(default)]
    pub completed_by: Option<String>,
    #[serde(default)]
    pub offered: bool,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub reward_claimed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    pub world: World,
    pub character: Character,
    #[serde(default)]
    pub threat: ThreatState,
    #[serde(default)]
    pub corpses: Vec<Corpse>,
    #[serde(default)]
    pub factions: Vec<Faction>,
    #[serde(default)]
    pub npcs: Vec<Npc>,
    #[serde(default)]
    pub quests: Vec<Quest>,
    #[serde(default)]
    pub last_announced_location_id: Option<EntityId>,
    #[serde(default)]
    pub rng_state: u64,
    #[serde(skip)]
    pub campaign_content: Option<CampaignContent>,
}

fn actor_kind_order(kind: SpatialEntityKind) -> u8 {
    match kind {
        SpatialEntityKind::Npc => 0,
        SpatialEntityKind::Corpse => 1,
    }
}

impl World {
    /// Normalize persisted area metadata after legacy geography has been embedded.
    pub fn normalize_spatial_areas(&mut self) {
        let world_seed = self
            .geography_seed
            .or_else(|| self.generation.as_ref().map(|generation| generation.seed));
        let ruleset = self.geography_ruleset_version;
        let cave_model = self.cave_elevation_model_version;
        let geography = &self.location_geography;
        let area_blueprints = self
            .spatial_area_blueprints
            .iter()
            .map(|blueprint| (blueprint.id.clone(), blueprint.clone()))
            .collect::<BTreeMap<_, _>>();
        let location_metadata = self
            .locations
            .iter()
            .map(|location| {
                (
                    location.id,
                    (location.spatial_layout.clone(), location.spatial_environment),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for area in &mut self.spatial_areas {
            let owner_location_id = area.owner_location_id.or_else(|| {
                area.location_id
                    .strip_prefix("location.")
                    .and_then(|value| value.parse::<u64>().ok())
            });
            let blueprint = area_blueprints.get(&area.id);
            let (layout_hint, environment_hint) = blueprint
                .map(|blueprint| (blueprint.layout_id.as_deref(), Some(blueprint.environment)))
                .unwrap_or_else(|| {
                    owner_location_id
                        .and_then(|location_id| location_metadata.get(&location_id))
                        .map(|(layout, environment)| (layout.as_deref(), *environment))
                        .unwrap_or((None, None))
                });
            let anchor = owner_location_id.and_then(|location_id| {
                geography
                    .iter()
                    .find(|record| record.location_id == location_id)
                    .map(|record| record.anchor)
            });
            area.normalize_metadata(
                world_seed,
                ruleset,
                cave_model,
                anchor,
                layout_hint,
                environment_hint,
            );
            if let Some(blueprint) = blueprint {
                area.transform.reference_tile = Some(area.geometry.entry);
                area.transform.tile_size_mm = blueprint.tile_size_mm;
                area.transform.horizontal_offset_x_mm = blueprint.horizontal_offset_x_mm;
                area.transform.horizontal_offset_z_mm = blueprint.horizontal_offset_z_mm;
                area.transform.floor_level_offset_mm = blueprint.floor_level_offset_mm;
            }
        }
        self.spatial_areas.sort_by(|left, right| left.id.cmp(&right.id));
        // Legacy copies can exist after interrupted migrations; keep one stable
        // projection per actor before importing placements into the world registry.
        let mut assigned_actors = HashSet::new();
        for area in &mut self.spatial_areas {
            area.geometry.interactables.retain(|placement| {
                assigned_actors.insert((placement.entity_id, placement.kind))
            });
        }
    }

    /// Migrate and normalize actor ownership after area identity and transforms
    /// are available. Legacy placements seed the registry; later loads rebuild
    /// each materialized map's projection from this independent world record.
    pub fn normalize_spatial_actor_ownership(&mut self, npcs: &[Npc], corpses: &[Corpse]) {
        let live_actors = npcs
            .iter()
            .map(|npc| (npc.id, SpatialEntityKind::Npc))
            .chain(corpses.iter().map(|corpse| (corpse.id, SpatialEntityKind::Corpse)))
            .collect::<HashSet<_>>();
        self.spatial_actor_ownership.retain(|ownership| {
            live_actors.contains(&(ownership.entity_id, ownership.kind))
                && !ownership.area_id.trim().is_empty()
        });
        self.spatial_actor_ownership.sort_by(|left, right| {
            (left.entity_id, actor_kind_order(left.kind), &left.area_id).cmp(&(
                right.entity_id,
                actor_kind_order(right.kind),
                &right.area_id,
            ))
        });
        self.spatial_actor_ownership.dedup_by(|left, right| {
            left.entity_id == right.entity_id && left.kind == right.kind
        });

        let mut legacy_placements = self
            .spatial_areas
            .iter()
            .flat_map(|area| {
                area.geometry.interactables.iter().map(|placement| {
                    SpatialActorOwnership {
                        entity_id: placement.entity_id,
                        kind: placement.kind,
                        area_id: area.id.clone(),
                        position: placement.position,
                    }
                })
            })
            .filter(|placement| live_actors.contains(&(placement.entity_id, placement.kind)))
            .collect::<Vec<_>>();
        legacy_placements.sort_by(|left, right| {
            (left.entity_id, actor_kind_order(left.kind), &left.area_id).cmp(&(
                right.entity_id,
                actor_kind_order(right.kind),
                &right.area_id,
            ))
        });
        for placement in legacy_placements {
            if self
                .spatial_actor_ownership(placement.entity_id, placement.kind)
                .is_none()
            {
                self.upsert_spatial_actor_ownership(placement);
            }
        }

        let unassigned_positions = npcs
            .iter()
            .filter(|npc| self.spatial_actor_ownership(npc.id, SpatialEntityKind::Npc).is_none())
            .filter_map(|npc| {
                npc.global_spatial_position.map(|position| {
                    (npc.id, SpatialEntityKind::Npc, position)
                })
            })
            .chain(
                corpses
                    .iter()
                    .filter(|corpse| {
                        self.spatial_actor_ownership(corpse.id, SpatialEntityKind::Corpse).is_none()
                    })
                    .filter_map(|corpse| {
                        corpse.global_spatial_position.map(|position| {
                            (corpse.id, SpatialEntityKind::Corpse, position)
                        })
                    }),
            )
            .collect::<Vec<_>>();
        for (entity_id, kind, global_position) in unassigned_positions {
            let matching_area = self
                .spatial_areas
                .iter()
                .filter_map(|area| {
                    area.local_tile_at_global_position(global_position)
                        .map(|tile| (area, tile))
                })
                .min_by(|(left, _), (right, _)| left.id.cmp(&right.id));
            if let Some((area, position)) = matching_area {
                self.upsert_spatial_actor_ownership(SpatialActorOwnership {
                    entity_id,
                    kind,
                    area_id: area.id.clone(),
                    position,
                });
            }
        }

        // LocalMap.interactables remains a gameplay/rendering projection; the
        // world registry is the persistence authority for actor ownership.
        for area in &mut self.spatial_areas {
            area.geometry.interactables = self
                .spatial_actor_ownership
                .iter()
                .filter(|ownership| ownership.area_id == area.id)
                .filter(|ownership| {
                    ownership.position.x < area.geometry.width
                        && ownership.position.y < area.geometry.height
                })
                .map(|ownership| crate::spatial::SpatialEntityPlacement {
                    entity_id: ownership.entity_id,
                    kind: ownership.kind,
                    position: ownership.position,
                })
                .collect();
            area.geometry.interactables.sort_by_key(|placement| {
                (placement.entity_id, actor_kind_order(placement.kind))
            });
        }
    }

    /// Persist one actor's independent area assignment and local tile.
    pub fn upsert_spatial_actor_ownership(&mut self, ownership: SpatialActorOwnership) -> bool {
        if ownership.area_id.trim().is_empty() {
            return false;
        }
        self.spatial_actor_ownership.retain(|existing| {
            existing.entity_id != ownership.entity_id || existing.kind != ownership.kind
        });
        self.spatial_actor_ownership.push(ownership);
        self.spatial_actor_ownership.sort_by(|left, right| {
            (left.entity_id, actor_kind_order(left.kind), &left.area_id).cmp(&(
                right.entity_id,
                actor_kind_order(right.kind),
                &right.area_id,
            ))
        });
        true
    }

    pub fn spatial_actor_ownership(
        &self,
        entity_id: EntityId,
        kind: SpatialEntityKind,
    ) -> Option<&SpatialActorOwnership> {
        self.spatial_actor_ownership
            .iter()
            .find(|ownership| ownership.entity_id == entity_id && ownership.kind == kind)
    }

    /// Insert or update the default area embedded from a legacy location key.
    /// Its persistent metadata survives geometry synchronization.
    pub fn upsert_spatial_area(&mut self, map: LocalMap) {
        let area_id = SpatialArea::default_id_for_location_key(&map.location_id);
        let _ = self.upsert_spatial_area_with_id(area_id, map);
    }

    fn spatial_surface_generation(
        world_id: EntityId,
        geography_seed: Option<u64>,
        generation: Option<WorldGenerationMetadata>,
        geography_ruleset_version: u32,
        routes: &[WorldRoute],
        anchor: Option<crate::geography::MacroCoordinate>,
        area: &SpatialArea,
    ) -> Option<SpatialSurfaceGeneration> {
        if area.environment != SpatialEnvironment::Surface
            || area.geometry.layout_id.is_some()
            || area.transform.tile_size_mm
                != u32::try_from(crate::geography::local_surface::LOCAL_SURFACE_TILE_SIZE_MM)
                    .unwrap_or(4_000)
        {
            return None;
        }
        let location_id = area.owner_location_id?;
        let anchor = anchor?;
        if anchor.stratum != 0 {
            return None;
        }
        let world_seed = geography_seed
            .or_else(|| generation.map(|metadata| metadata.seed))
            .unwrap_or(world_id);
        let ruleset_version = geography_ruleset_version.max(
            generation
                .map(|metadata| metadata.geography_ruleset_version)
                .unwrap_or(0),
        );
        let surface = LocalSurfaceMap::sample_location(
            world_seed,
            ruleset_version,
            anchor,
            area.geometry.width,
            area.geometry.height,
        )?;
        let mut preferred_river_crossings = routes
            .iter()
            .iter()
            .filter(|route| {
                route.location_a_id == location_id || route.location_b_id == location_id
            })
            .flat_map(|route| {
                let from_a = route.location_a_id == location_id;
                route
                    .geography
                    .as_ref()
                    .into_iter()
                    .flat_map(move |geography| geography.resolved_travel_crossings(from_a))
            })
            .filter(|crossing| crossing.kind == RouteCrossingKind::River)
            .filter_map(|crossing| {
                let midpoint = crossing.river_banks?.midpoint()?;
                let tile = surface.tile_for_position(midpoint)?;
                Some(GridPosition {
                    x: tile.x,
                    y: tile.y,
                })
            })
            .collect::<Vec<_>>();
        preferred_river_crossings.sort_by_key(|position| (position.y, position.x));
        preferred_river_crossings.dedup();
        Some(SpatialSurfaceGeneration {
            world_seed,
            ruleset_version,
            anchor,
            preferred_river_crossings,
        })
    }

    /// Insert or update one independently identified spatial area.
    ///
    /// Multiple areas may share an owner location. Reusing an area ID for a
    /// different known owner is rejected rather than silently transferring it.
    pub fn upsert_spatial_area_with_id(
        &mut self,
        area_id: String,
        map: LocalMap,
    ) -> bool {
        if area_id.trim().is_empty() {
            return false;
        }
        let owner_location_id = map
            .location_id
            .strip_prefix("location.")
            .and_then(|value| value.parse::<u64>().ok());
        // Validate identity ownership before mutating any existing placements.
        if self
            .spatial_areas
            .iter()
            .find(|area| area.id == area_id)
            .and_then(|existing| existing.owner_location_id.zip(owner_location_id))
            .is_some_and(|(existing_owner, next_owner)| existing_owner != next_owner)
        {
            return false;
        }
        let actor_placements = map.interactables.clone();
        let assigned_actors = actor_placements
            .iter()
            .map(|placement| (placement.entity_id, placement.kind))
            .collect::<HashSet<_>>();
        for previous_area in &mut self.spatial_areas {
            if previous_area.id != area_id {
                previous_area.geometry.interactables.retain(|placement| {
                    !assigned_actors.contains(&(placement.entity_id, placement.kind))
                });
            }
        }
        let blueprint = self.spatial_area_blueprint_by_id(&area_id).cloned();
        let (layout_hint, environment_hint) = blueprint
            .as_ref()
            .map(|blueprint| (blueprint.layout_id.clone(), Some(blueprint.environment)))
            .or_else(|| {
                owner_location_id
                    .and_then(|location_id| self.location_by_id(location_id))
                    .map(|location| {
                        (location.spatial_layout.clone(), location.spatial_environment)
                    })
            })
            .unwrap_or((None, None));
        let anchor = owner_location_id.and_then(|location_id| {
            self.location_geography
                .iter()
                .find(|record| record.location_id == location_id)
                .map(|record| record.anchor)
        });
        let world_seed = self
            .geography_seed
            .or_else(|| self.generation.as_ref().map(|generation| generation.seed));
        let ruleset = self.geography_ruleset_version;
        let cave_model = self.cave_elevation_model_version;

        if let Some(existing) = self
            .spatial_areas
            .iter_mut()
            .find(|area| area.id == area_id)
        {
            if existing
                .owner_location_id
                .zip(owner_location_id)
                .is_some_and(|(existing_owner, next_owner)| existing_owner != next_owner)
            {
                return false;
            }
            let generation_changed = existing.refresh_generation_from_map(&map);
            existing.geometry = map;
            existing.normalize_metadata(
                world_seed,
                ruleset,
                cave_model,
                anchor,
                layout_hint.as_deref(),
                environment_hint,
            );
            if generation_changed || !existing.generation.has_surface_generation() {
                let surface_generation = Self::spatial_surface_generation(
                    self.id,
                    self.geography_seed,
                    self.generation,
                    self.geography_ruleset_version,
                    &self.routes,
                    anchor,
                    existing,
                );
                existing.generation.set_surface_generation(surface_generation);
            }
            if let Some(blueprint) = blueprint.as_ref() {
                existing.transform.reference_tile = Some(existing.geometry.entry);
                existing.transform.tile_size_mm = blueprint.tile_size_mm;
                existing.transform.horizontal_offset_x_mm = blueprint.horizontal_offset_x_mm;
                existing.transform.horizontal_offset_z_mm = blueprint.horizontal_offset_z_mm;
                existing.transform.floor_level_offset_mm = blueprint.floor_level_offset_mm;
            }
        } else {
            let mut area = SpatialArea::from_local_map_with_id(area_id.clone(), map);
            area.normalize_metadata(
                world_seed,
                ruleset,
                cave_model,
                anchor,
                layout_hint.as_deref(),
                environment_hint,
            );
            let surface_generation = Self::spatial_surface_generation(
                self.id,
                self.geography_seed,
                self.generation,
                self.geography_ruleset_version,
                &self.routes,
                anchor,
                &area,
            );
            area.generation.set_surface_generation(surface_generation);
            if let Some(blueprint) = blueprint.as_ref() {
                area.transform.reference_tile =
                    Some(blueprint.entry_position.unwrap_or(area.geometry.entry));
                area.transform.tile_size_mm = blueprint.tile_size_mm;
                area.transform.horizontal_offset_x_mm = blueprint.horizontal_offset_x_mm;
                area.transform.horizontal_offset_z_mm = blueprint.horizontal_offset_z_mm;
                area.transform.floor_level_offset_mm = blueprint.floor_level_offset_mm;
            }
            self.spatial_areas.push(area);
        }
        self.spatial_areas.sort_by(|left, right| left.id.cmp(&right.id));
        for placement in actor_placements {
            self.upsert_spatial_actor_ownership(SpatialActorOwnership {
                entity_id: placement.entity_id,
                kind: placement.kind,
                area_id: area_id.clone(),
                position: placement.position,
            });
        }
        true
    }

    pub fn upsert_spatial_area_blueprint(&mut self, blueprint: SpatialAreaBlueprint) -> bool {
        let owner_key = format!("location.{}", blueprint.owner_location_id);
        let expected_id =
            SpatialArea::id_for_location_and_key(&owner_key, &blueprint.local_key);
        if blueprint.id.trim().is_empty()
            || blueprint.local_key.trim().is_empty()
            || blueprint.id != expected_id
            || blueprint.width == 0
            || blueprint.height == 0
            || blueprint.tile_size_mm == 0
            || blueprint.environment == SpatialEnvironment::Uncalibrated
            || (blueprint.environment == SpatialEnvironment::Surface
                && blueprint.layout_id.is_none()
                && blueprint.tile_size_mm == 4_000
                && (blueprint.horizontal_offset_x_mm != 0
                    || blueprint.horizontal_offset_z_mm != 0
                    || blueprint.floor_level_offset_mm != 0))
            || blueprint.entry_position.is_some_and(|entry| {
                entry.x >= blueprint.width || entry.y >= blueprint.height
            })
            || self.location_by_id(blueprint.owner_location_id).is_none()
            || self.spatial_area_blueprints.iter().any(|existing| {
                existing.id != blueprint.id
                    && existing.owner_location_id == blueprint.owner_location_id
                    && existing.local_key == blueprint.local_key
            })
        {
            return false;
        }
        if let Some(existing) = self
            .spatial_area_blueprints
            .iter_mut()
            .find(|existing| existing.id == blueprint.id)
        {
            if existing.owner_location_id != blueprint.owner_location_id {
                return false;
            }
            *existing = blueprint;
        } else {
            self.spatial_area_blueprints.push(blueprint);
        }
        self.spatial_area_blueprints.sort_by(|a, b| a.id.cmp(&b.id));
        true
    }

    pub fn spatial_area_id_is_owned_by(
        &self,
        area_id: &str,
        owner_location_id: EntityId,
    ) -> bool {
        self.spatial_area_by_id(area_id)
            .is_some_and(|area| area.owner_location_id == Some(owner_location_id))
            || self
                .spatial_area_blueprint_by_id(area_id)
                .is_some_and(|area| area.owner_location_id == owner_location_id)
            || area_id
                == SpatialArea::default_id_for_location_key(&format!("location.{owner_location_id}"))
    }

    pub fn upsert_spatial_area_connection(&mut self, connection: SpatialAreaConnection) -> bool {
        let ignored_exit_prefix = format!("spatial-area-connection.{}.", connection.id);
        if connection.id.trim().is_empty()
            || connection.source_exit_id.trim().is_empty()
            || connection.destination_exit_id.trim().is_empty()
            || connection.source_area_id == connection.destination_area_id
            || self.location_by_id(connection.owner_location_id).is_none()
            || !self.spatial_area_id_is_owned_by(
                &connection.source_area_id,
                connection.owner_location_id,
            )
            || !self.spatial_area_id_is_owned_by(
                &connection.destination_area_id,
                connection.owner_location_id,
            )
            || !self.spatial_area_endpoint_is_valid(
                &connection.source_area_id,
                connection.owner_location_id,
                connection.source_position,
                Some(&ignored_exit_prefix),
            )
            || !self.spatial_area_endpoint_is_valid(
                &connection.destination_area_id,
                connection.owner_location_id,
                connection.destination_position,
                Some(&ignored_exit_prefix),
            )
        {
            return false;
        }
        if let Some(existing) = self
            .spatial_area_connections
            .iter_mut()
            .find(|existing| existing.id == connection.id)
        {
            if existing.owner_location_id != connection.owner_location_id {
                return false;
            }
            *existing = connection;
        } else {
            self.spatial_area_connections.push(connection);
        }
        self.spatial_area_connections.sort_by(|a, b| a.id.cmp(&b.id));
        true
    }

    fn spatial_area_endpoint_is_valid(
        &self,
        area_id: &str,
        owner_location_id: EntityId,
        position: crate::spatial::GridPosition,
        ignored_exit_id: Option<&str>,
    ) -> bool {
        if let Some(area) = self
            .spatial_area_by_id(area_id)
            .filter(|area| area.owner_location_id == Some(owner_location_id))
        {
            return area
                .geometry
                .area_connection_position_is_valid(position, ignored_exit_id);
        }
        if let Some(blueprint) = self
            .spatial_area_blueprint_by_id(area_id)
            .filter(|area| area.owner_location_id == owner_location_id)
        {
            return position.x < blueprint.width && position.y < blueprint.height;
        }
        area_id
            == SpatialArea::default_id_for_location_key(&format!("location.{owner_location_id}"))
    }

    pub fn spatial_area_blueprint_by_id(&self, area_id: &str) -> Option<&SpatialAreaBlueprint> {
        self.spatial_area_blueprints.iter().find(|area| area.id == area_id)
    }

    pub fn spatial_area_connections_from(&self, area_id: &str) -> impl Iterator<Item = (&SpatialAreaConnection, bool)> {
        self.spatial_area_connections.iter().filter_map(move |connection| {
            if connection.source_area_id == area_id {
                Some((connection, false))
            } else if connection.bidirectional && connection.destination_area_id == area_id {
                Some((connection, true))
            } else {
                None
            }
        })
    }

    pub fn spatial_area_by_id(&self, area_id: &str) -> Option<&SpatialArea> {
        self.spatial_areas.iter().find(|area| area.id == area_id)
    }

    pub fn spatial_area_by_id_mut(&mut self, area_id: &str) -> Option<&mut SpatialArea> {
        self.spatial_areas.iter_mut().find(|area| area.id == area_id)
    }

    /// Return the canonical entry area for a location. A legacy location's
    /// default area wins; otherwise the first stable owned area is selected.
    pub fn primary_spatial_area_id(&self, location_id: EntityId) -> String {
        let default_id =
            SpatialArea::default_id_for_location_key(&format!("location.{location_id}"));
        if self.spatial_area_id_is_owned_by(&default_id, location_id) {
            return default_id;
        }
        self.spatial_areas
            .iter()
            .filter(|area| area.owner_location_id == Some(location_id))
            .map(|area| area.id.clone())
            .chain(
                self.spatial_area_blueprints
                    .iter()
                    .filter(|area| area.owner_location_id == location_id)
                    .map(|area| area.id.clone()),
            )
            .min()
            .unwrap_or(default_id)
    }

    /// Resolve an actor's persistent area assignment.
    ///
    /// The registered area remains authoritative while it contains the actor's
    /// physical position. When the actor leaves that area, global coordinates
    /// choose the new materialized area; narrative location never ranks spatial
    /// candidates. Location ownership is only the legacy fallback when no
    /// persisted placement or calibrated physical match exists.
    pub fn spatial_area_id_for_actor(
        &self,
        location_id: EntityId,
        actor_id: EntityId,
        kind: SpatialEntityKind,
        global_position: Option<GlobalSpatialPosition>,
    ) -> String {
        let ownership = self.spatial_actor_ownership(actor_id, kind);
        if let Some(ownership) = ownership {
            if let Some(position) = global_position {
                if self
                    .spatial_area_by_id(&ownership.area_id)
                    .is_some_and(|area| area.local_tile_at_global_position(position).is_some())
                {
                    return ownership.area_id.clone();
                }
                if let Some(area) = self
                    .spatial_areas
                    .iter()
                    .filter(|area| area.local_tile_at_global_position(position).is_some())
                    .min_by(|left, right| left.id.cmp(&right.id))
                {
                    return area.id.clone();
                }
            }
            return ownership.area_id.clone();
        }
        if let Some(position) = global_position {
            if let Some(area) = self
                .spatial_areas
                .iter()
                .filter(|area| area.local_tile_at_global_position(position).is_some())
                .min_by(|left, right| left.id.cmp(&right.id))
            {
                return area.id.clone();
            }
        }
        self.primary_spatial_area_id(location_id)
    }

    pub fn new(name: &str, mode: WorldMode) -> Self {
        Self {
            id: 1,
            name: name.to_string(),
            mode,
            next_id: 2,
            generation: None,
            geography_seed: None,
            geography_ruleset_version: 0,
            cave_elevation_model_version: crate::geography::cave_elevation::CAVE_ELEVATION_MODEL_VERSION,
            geography_embedding_version: 0,
            location_geography: Vec::new(),
            regions: Vec::new(),
            locations: Vec::new(),
            routes: Vec::new(),
            discovered_route_ids: Vec::new(),
            surveyed_region_ids: Vec::new(),
            cartography_version: 1,
            waterbody_modifications: Vec::new(),
            surface_vertex_modifications: Vec::new(),
            surface_vertex_modification_revision: 0,
            route_infrastructure: Vec::new(),
            history: Vec::new(),
            time_points: 3,
            minutes_into_time_point: 0,
            day: 1,
            completed_quest_ids: Vec::new(),
            event_cooldowns: Vec::new(),
            spatial_area_blueprints: Vec::new(),
            spatial_area_connections: Vec::new(),
            spatial_actor_ownership: Vec::new(),
            spatial_areas: Vec::new(),
        }
    }

    /// Set one generic persisted property on a generated waterbody.
    ///
    /// Returns false for empty identifiers/property names or when the value is
    /// unchanged. Records are kept in stable waterbody-ID order.
    pub fn set_waterbody_property(
        &mut self,
        waterbody_id: impl Into<String>,
        property: impl Into<String>,
        value: impl Into<String>,
    ) -> bool {
        let waterbody_id = waterbody_id.into();
        let property = property.into();
        let value = value.into();
        if waterbody_id.trim().is_empty() || property.trim().is_empty() {
            return false;
        }

        let index = match self
            .waterbody_modifications
            .iter()
            .position(|record| record.waterbody_id == waterbody_id)
        {
            Some(index) => index,
            None => {
                self.waterbody_modifications.push(WaterbodyModification {
                    waterbody_id: waterbody_id.clone(),
                    properties: BTreeMap::new(),
                });
                self.waterbody_modifications
                    .sort_by(|left, right| left.waterbody_id.cmp(&right.waterbody_id));
                self.waterbody_modifications
                    .iter()
                    .position(|record| record.waterbody_id == waterbody_id)
                    .expect("inserted waterbody modification should exist")
            }
        };

        let record = &mut self.waterbody_modifications[index];
        if record.properties.get(&property) == Some(&value) {
            return false;
        }
        record.properties.insert(property, value);
        true
    }

    pub fn waterbody_modification(&self, waterbody_id: &str) -> Option<&WaterbodyModification> {
        self.waterbody_modifications
            .iter()
            .find(|record| record.waterbody_id == waterbody_id)
    }

    /// Set the deformation at an absolute one-metre surface vertex.
    ///
    /// Coordinates must lie on the global one-metre vertex lattice. Setting a
    /// zero delta removes the record; unchanged values are idempotent. Records
    /// remain sorted by global X/Z so reconstruction can use binary search.
    pub fn set_surface_vertex_elevation_delta(
        &mut self,
        x_mm: i64,
        z_mm: i64,
        elevation_delta_mm: i64,
    ) -> bool {
        if x_mm.rem_euclid(MILLIMETRES_PER_WORLD_UNIT) != 0
            || z_mm.rem_euclid(MILLIMETRES_PER_WORLD_UNIT) != 0
        {
            return false;
        }

        let key = (x_mm, z_mm);
        match self
            .surface_vertex_modifications
            .binary_search_by_key(&key, |modification| (modification.x_mm, modification.z_mm))
        {
            Ok(index) if elevation_delta_mm == 0 => {
                self.surface_vertex_modifications.remove(index);
            }
            Ok(index) => {
                let modification = &mut self.surface_vertex_modifications[index];
                if modification.elevation_delta_mm == elevation_delta_mm {
                    return false;
                }
                modification.elevation_delta_mm = elevation_delta_mm;
            }
            Err(_) if elevation_delta_mm == 0 => return false,
            Err(index) => self.surface_vertex_modifications.insert(
                index,
                SurfaceVertexModification {
                    x_mm,
                    z_mm,
                    elevation_delta_mm,
                },
            ),
        }

        self.surface_vertex_modification_revision =
            self.surface_vertex_modification_revision.wrapping_add(1);
        true
    }

    pub fn surface_vertex_modifications(&self) -> &[SurfaceVertexModification] {
        &self.surface_vertex_modifications
    }

    /// Runtime-only cache invalidation token; loaded worlds start with fresh caches.
    pub const fn surface_vertex_modification_revision(&self) -> u64 {
        self.surface_vertex_modification_revision
    }

    pub fn surface_vertex_elevation_delta(&self, x_mm: i64, z_mm: i64) -> Option<i64> {
        self.surface_vertex_modifications
            .binary_search_by_key(&(x_mm, z_mm), |modification| {
                (modification.x_mm, modification.z_mm)
            })
            .ok()
            .map(|index| self.surface_vertex_modifications[index].elevation_delta_mm)
    }

    /// Sanitize legacy or hand-edited records once on load, keeping the last
    /// record for duplicate coordinates and removing off-lattice/zero entries.
    pub(crate) fn normalize_surface_vertex_modifications(&mut self) {
        let mut normalized = BTreeMap::new();
        for modification in self.surface_vertex_modifications.drain(..) {
            if modification.is_valid() {
                normalized.insert(
                    (modification.x_mm, modification.z_mm),
                    modification.elevation_delta_mm,
                );
            }
        }
        self.surface_vertex_modifications = normalized
            .into_iter()
            .map(
                |((x_mm, z_mm), elevation_delta_mm)| SurfaceVertexModification {
                    x_mm,
                    z_mm,
                    elevation_delta_mm,
                },
            )
            .collect();
    }

    pub fn allocate_id(&mut self) -> EntityId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Insert a route after validating its identity and both endpoints.
    /// Routes are sorted by stable ID to keep traversal deterministic.
    pub fn add_route(&mut self, route: WorldRoute) -> bool {
        if route.id.trim().is_empty()
            || route.location_a_id == route.location_b_id
            || self.routes.iter().any(|existing| existing.id == route.id)
            || self.location_by_id(route.location_a_id).is_none()
            || self.location_by_id(route.location_b_id).is_none()
        {
            return false;
        }
        self.routes.push(route);
        self.routes.sort_by(|left, right| left.id.cmp(&right.id));
        self.rebuild_location_exit_cache();
        if self.geography_seed.is_some() {
            crate::geography::routes::ensure_world_route_geography(self);
        }
        true
    }

    pub fn remove_route(&mut self, route_id: &str) -> bool {
        let original_len = self.routes.len();
        self.routes.retain(|route| route.id != route_id);
        let removed = self.routes.len() != original_len;
        if removed {
            self.discovered_route_ids.retain(|id| id != route_id);
            self.route_infrastructure
                .retain(|record| record.route_id != route_id);
            self.rebuild_location_exit_cache();
        }
        removed
    }

    pub fn remove_routes_between(
        &mut self,
        first_location_id: EntityId,
        second_location_id: EntityId,
    ) -> usize {
        let original_len = self.routes.len();
        self.routes
            .retain(|route| !route.connects(first_location_id, second_location_id));
        let removed = original_len - self.routes.len();
        if removed > 0 {
            let remaining_route_ids = self
                .routes
                .iter()
                .map(|route| route.id.clone())
                .collect::<Vec<_>>();
            self.discovered_route_ids
                .retain(|id| remaining_route_ids.contains(id));
            self.route_infrastructure
                .retain(|record| remaining_route_ids.contains(&record.route_id));
            self.rebuild_location_exit_cache();
        }
        removed
    }

    /// Record a route as known after its physical passage has been uncovered or used.
    pub fn mark_route_discovered(&mut self, route_id: impl Into<String>) -> bool {
        let route_id = route_id.into();
        if self.route_by_id(&route_id).is_none()
            || self
                .discovered_route_ids
                .iter()
                .any(|known| known == &route_id)
        {
            return false;
        }
        self.discovered_route_ids.push(route_id);
        self.discovered_route_ids.sort();
        true
    }

    /// Whether a route is known, including legacy maps whose exit tile was already revealed.
    pub fn is_route_discovered(&self, route_id: &str) -> bool {
        if self.route_by_id(route_id).is_none() {
            return false;
        }
        self.discovered_route_ids
            .iter()
            .any(|known| known == route_id)
            || self.spatial_areas.iter().any(|map| {
                map.exits.iter().any(|exit| {
                    exit.route_id.as_deref() == Some(route_id)
                        && map.is_tile_discovered(exit.position)
                })
            })
    }

    /// Record that the broad geography of a region is known to the world.
    pub fn mark_region_surveyed(&mut self, region_id: EntityId) -> bool {
        if self.regions.iter().all(|region| region.id != region_id)
            || self.surveyed_region_ids.contains(&region_id)
        {
            return false;
        }
        self.surveyed_region_ids.push(region_id);
        self.surveyed_region_ids.sort_unstable();
        true
    }

    pub fn is_region_surveyed(&self, region_id: EntityId) -> bool {
        self.surveyed_region_ids.contains(&region_id)
    }

    pub fn route_by_id(&self, route_id: &str) -> Option<&WorldRoute> {
        self.routes.iter().find(|route| route.id == route_id)
    }

    pub fn infrastructure_by_id(
        &self,
        infrastructure_id: &str,
    ) -> Option<&RouteInfrastructureRecord> {
        self.route_infrastructure
            .iter()
            .find(|record| record.id == infrastructure_id)
    }

    pub fn infrastructure_for_route<'a>(
        &'a self,
        route_id: &'a str,
    ) -> impl Iterator<Item = &'a RouteInfrastructureRecord> + 'a {
        self.route_infrastructure
            .iter()
            .filter(move |record| record.route_id == route_id)
    }

    pub fn add_route_infrastructure(&mut self, record: RouteInfrastructureRecord) -> bool {
        if record.id.trim().is_empty()
            || record.route_id.trim().is_empty()
            || self.infrastructure_by_id(&record.id).is_some()
        {
            return false;
        }
        let Some(route) = self.route_by_id(&record.route_id) else {
            return false;
        };
        let expected_crossing = match record.kind {
            InfrastructureKind::Road | InfrastructureKind::Trail => {
                if record.crossing_index.is_some() {
                    return false;
                }
                None
            }
            InfrastructureKind::Ford | InfrastructureKind::Bridge => {
                Some(crate::geography::routes::RouteCrossingKind::River)
            }
            InfrastructureKind::Ferry => Some(crate::geography::routes::RouteCrossingKind::Lake),
            InfrastructureKind::MountainPass => {
                Some(crate::geography::routes::RouteCrossingKind::MountainPass)
            }
        };
        if expected_crossing.is_none()
            && self.route_infrastructure.iter().any(|existing| {
                existing.route_id == record.route_id
                    && existing.crossing_index.is_none()
                    && existing.kind == record.kind
            })
        {
            return false;
        }
        if let Some(expected_kind) = expected_crossing {
            let Some(index) = record.crossing_index.map(usize::from) else {
                return false;
            };
            let Some(crossing) = route
                .geography
                .as_ref()
                .and_then(|geography| geography.crossings.get(index))
            else {
                return false;
            };
            if crossing.kind != expected_kind {
                return false;
            }
            let requirement_matches = match record.kind {
                InfrastructureKind::Ford => matches!(
                    crossing.infrastructure,
                    crate::geography::routes::RouteInfrastructure::Ford
                        | crate::geography::routes::RouteInfrastructure::FordOrBridge
                ),
                InfrastructureKind::Bridge => {
                    crossing.infrastructure == crate::geography::routes::RouteInfrastructure::Bridge
                }
                InfrastructureKind::Ferry => {
                    crossing.infrastructure == crate::geography::routes::RouteInfrastructure::Ferry
                }
                InfrastructureKind::MountainPass => {
                    crossing.infrastructure == crate::geography::routes::RouteInfrastructure::None
                }
                InfrastructureKind::Road | InfrastructureKind::Trail => false,
            };
            if !requirement_matches
                || self.route_infrastructure.iter().any(|existing| {
                    existing.route_id == record.route_id
                        && existing.crossing_index == record.crossing_index
                        && existing.kind == record.kind
                })
            {
                return false;
            }
        }
        if record
            .owner
            .as_ref()
            .is_some_and(|owner| owner.id.trim().is_empty())
        {
            return false;
        }
        self.route_infrastructure.push(record);
        self.route_infrastructure
            .sort_by(|left, right| left.id.cmp(&right.id));
        true
    }

    pub fn remove_route_infrastructure(&mut self, infrastructure_id: &str) -> bool {
        let original_len = self.route_infrastructure.len();
        self.route_infrastructure
            .retain(|record| record.id != infrastructure_id);
        self.route_infrastructure.len() != original_len
    }

    pub fn route_travel_block_reason(&self, route_id: &str) -> Option<&'static str> {
        let Some(route) = self.route_by_id(route_id) else {
            return Some("This route no longer exists.");
        };
        let geography = route.geography.as_ref();
        if let Some(reason) = geography.and_then(|item| item.travel_block_reason()) {
            return Some(reason);
        }

        if let Some(geography) = geography {
            for (index, crossing) in geography.crossings.iter().enumerate() {
                let required_kind = match crossing.infrastructure {
                    crate::geography::routes::RouteInfrastructure::Bridge => {
                        Some(InfrastructureKind::Bridge)
                    }
                    crate::geography::routes::RouteInfrastructure::Ferry => {
                        Some(InfrastructureKind::Ferry)
                    }
                    _ => None,
                };
                let Some(required_kind) = required_kind else {
                    continue;
                };
                let index = u16::try_from(index).ok();
                let record = self.route_infrastructure.iter().find(|record| {
                    let crossing_kind_matches = match required_kind {
                        InfrastructureKind::Bridge => {
                            crossing.kind == crate::geography::routes::RouteCrossingKind::River
                        }
                        InfrastructureKind::Ferry => {
                            crossing.kind == crate::geography::routes::RouteCrossingKind::Lake
                        }
                        _ => false,
                    };
                    crossing_kind_matches
                        && record.route_id == route_id
                        && record.crossing_index == index
                        && record.kind == required_kind
                });
                let Some(record) = record else {
                    return Some(match required_kind {
                        InfrastructureKind::Bridge => "This route requires a constructed bridge.",
                        InfrastructureKind::Ferry => {
                            "This route requires a constructed ferry service."
                        }
                        _ => unreachable!(),
                    });
                };
                if !record.is_available() {
                    return record.unavailable_reason().or(Some(
                        "This crossing infrastructure is not available to the traveller.",
                    ));
                }
            }
        }

        self.infrastructure_for_route(route_id)
            .find_map(RouteInfrastructureRecord::unavailable_reason)
    }

    pub fn routes_from(
        &self,
        source_id: EntityId,
    ) -> impl Iterator<Item = (&WorldRoute, EntityId)> {
        self.routes.iter().filter_map(move |route| {
            route
                .destination_from(source_id)
                .map(|destination_id| (route, destination_id))
        })
    }

    pub fn can_travel_between(&self, source_id: EntityId, destination_id: EntityId) -> bool {
        self.routes.iter().any(|route| {
            route.allows_travel(source_id, destination_id)
                && self.route_travel_block_reason(&route.id).is_none()
        })
    }

    pub fn can_travel_via_route(
        &self,
        route_id: &str,
        source_id: EntityId,
        destination_id: EntityId,
    ) -> bool {
        self.route_by_id(route_id).is_some_and(|route| {
            route.allows_travel(source_id, destination_id)
                && self.route_travel_block_reason(route_id).is_none()
        })
    }

    pub fn has_route_between(
        &self,
        first_location_id: EntityId,
        second_location_id: EntityId,
    ) -> bool {
        self.routes
            .iter()
            .any(|route| route.connects(first_location_id, second_location_id))
    }

    /// Convert legacy adjacency lists into deterministic route records, then
    /// rebuild the transient adjacency cache. No entity IDs are allocated.
    pub fn migrate_legacy_exits(&mut self) {
        use std::collections::{BTreeMap, HashSet};

        let location_ids = self
            .locations
            .iter()
            .map(|location| location.id)
            .collect::<HashSet<_>>();
        let mut pairs = BTreeMap::<(EntityId, EntityId), (bool, bool)>::new();

        for location in &self.locations {
            for target_id in &location.exits {
                if *target_id == location.id || !location_ids.contains(target_id) {
                    continue;
                }
                let (a, b, from_a) = if location.id < *target_id {
                    (location.id, *target_id, true)
                } else {
                    (*target_id, location.id, false)
                };
                let entry = pairs.entry((a, b)).or_insert((false, false));
                if from_a {
                    entry.0 = true;
                } else {
                    entry.1 = true;
                }
            }
        }

        for ((a, b), (legacy_a_to_b, legacy_b_to_a)) in pairs {
            let (mut existing_a_to_b, mut existing_b_to_a) = (false, false);
            for route in self.routes.iter().filter(|route| route.connects(a, b)) {
                existing_a_to_b |= route.allows_travel(a, b);
                existing_b_to_a |= route.allows_travel(b, a);
            }

            let missing_a_to_b = legacy_a_to_b && !existing_a_to_b;
            let missing_b_to_a = legacy_b_to_a && !existing_b_to_a;
            if !missing_a_to_b && !missing_b_to_a {
                continue;
            }

            let base_route_id = format!("route.compat.legacy.{a}.{b}");
            if let Some(route) = self
                .routes
                .iter_mut()
                .find(|route| route.id == base_route_id && route.connects(a, b))
            {
                let a_to_b = route.allows_travel(a, b) || missing_a_to_b;
                let b_to_a = route.allows_travel(b, a) || missing_b_to_a;
                route.direction = match (a_to_b, b_to_a) {
                    (true, true) => RouteDirection::Bidirectional,
                    (true, false) => RouteDirection::AtoB,
                    (false, true) => RouteDirection::BtoA,
                    (false, false) => continue,
                };
                continue;
            }

            let route_id = if self.routes.iter().any(|route| route.id == base_route_id) {
                let mut suffix = 1_u32;
                loop {
                    let candidate = format!("{base_route_id}.{suffix}");
                    if self.routes.iter().all(|route| route.id != candidate) {
                        break candidate;
                    }
                    suffix += 1;
                }
            } else {
                base_route_id
            };
            let direction = match (missing_a_to_b, missing_b_to_a) {
                (true, true) => RouteDirection::Bidirectional,
                (true, false) => RouteDirection::AtoB,
                (false, true) => RouteDirection::BtoA,
                (false, false) => continue,
            };
            self.routes.push(WorldRoute::new(route_id, a, b, direction));
        }
        self.routes.sort_by(|left, right| left.id.cmp(&right.id));
        self.rebuild_location_exit_cache();
    }

    /// Recreate the transient outgoing-neighbor view from route directionality.
    /// This is not saved; persistent connectivity lives only in world routes.
    pub fn rebuild_location_exit_cache(&mut self) {
        for location in &mut self.locations {
            location.exits.clear();
        }
        for route in &self.routes {
            let a_id = route.location_a_id;
            let b_id = route.location_b_id;
            if route.allows_travel(a_id, b_id) {
                if let Some(location) = self.locations.iter_mut().find(|item| item.id == a_id) {
                    location.exits.push(b_id);
                }
            }
            if route.allows_travel(b_id, a_id) {
                if let Some(location) = self.locations.iter_mut().find(|item| item.id == b_id) {
                    location.exits.push(a_id);
                }
            }
        }
        for location in &mut self.locations {
            location.exits.sort_unstable();
            location.exits.dedup();
        }
    }

    pub fn location_by_id(&self, id: EntityId) -> Option<&Location> {
        self.locations.iter().find(|location| location.id == id)
    }

    pub fn location_by_id_mut(&mut self, id: EntityId) -> Option<&mut Location> {
        self.locations.iter_mut().find(|location| location.id == id)
    }

    pub fn location_by_name(&self, name: &str) -> Option<&Location> {
        self.locations.iter().find(|location| location.name == name)
    }

    pub fn location_by_name_mut(&mut self, name: &str) -> Option<&mut Location> {
        self.locations
            .iter_mut()
            .find(|location| location.name == name)
    }

    pub fn location_is_dangerous(&self, id: EntityId) -> bool {
        self.location_by_id(id)
            .map(|location| location.dangerous)
            .unwrap_or(false)
    }

    pub fn record_history(&mut self, turn: u32, text: impl Into<String>) {
        let entry = HistoryEntry {
            id: self.allocate_id(),
            turn,
            text: text.into(),
            entry_type: HistoryEntryType::Narrative,
            event_id: None,
            location_name: None,
            outcome: None,
        };
        self.history.push(entry);
        self.trim_history();
    }

    pub fn record_event_history(
        &mut self,
        turn: u32,
        event_id: impl Into<String>,
        location_name: impl Into<String>,
        outcome: impl Into<String>,
    ) {
        let event_id = event_id.into();
        let location_name = location_name.into();
        let outcome = outcome.into();
        let text = outcome.clone();
        let entry = HistoryEntry {
            id: self.allocate_id(),
            turn,
            text,
            entry_type: HistoryEntryType::Event,
            event_id: Some(event_id),
            location_name: Some(location_name),
            outcome: Some(outcome),
        };
        self.history.push(entry);
        self.trim_history();
    }

    fn trim_history(&mut self) {
        if self.history.len() > MAX_HISTORY_ENTRIES {
            let excess = self.history.len() - MAX_HISTORY_ENTRIES;
            self.history.drain(0..excess);
        }
    }

    pub fn spawn_character(&mut self, name: String, title: String) -> Character {
        let location_id = self.locations.first().map(|loc| loc.id).unwrap_or(0);
        let character_id = self.allocate_id();
        Character::new(character_id, name, title, location_id)
    }
}

impl Character {
    pub fn new(id: EntityId, name: String, title: String, location_id: EntityId) -> Self {
        Self {
            id,
            name,
            title,
            appearance_parts: Vec::new(),
            known_evidence_ids: Vec::new(),
            known_conclusion_ids: Vec::new(),
            known_witness_reports: Vec::new(),
            known_knowledge_claims: Vec::new(),
            equipped_items: Vec::new(),
            tracked_quest_id: None,
            hp: 10,
            max_hp: 10,
            location_id,
            global_spatial_position: None,
            inventory: Vec::new(),
            alive: true,
            turn: 0,
            experience: 0,
            level: 1,
            attributes: Attributes {
                might: 1,
                insight: 1,
                endurance: 1,
            },
            conditions: Vec::new(),
            notes: vec!["Born into ash, with no past worth keeping.".to_string()],
            exploration_session: None,
            exploration_position: None,
        }
    }

    /// Set or clear this character's authoritative absolute global position.
    ///
    /// Returns false when the requested value is already stored.
    pub fn set_global_spatial_position(&mut self, position: Option<GlobalSpatialPosition>) -> bool {
        if self.global_spatial_position == position {
            return false;
        }
        self.global_spatial_position = position;
        true
    }

    pub fn display_name(&self) -> String {
        format!("{} the {}", self.name, self.title)
    }

    pub fn knows_evidence(&self, evidence_id: &str) -> bool {
        self.known_evidence_ids
            .iter()
            .any(|known| known == evidence_id)
    }

    /// Record one stable evidence identity for this character only.
    pub fn record_evidence(&mut self, evidence_id: impl Into<String>) -> bool {
        let evidence_id = evidence_id.into();
        if evidence_id.trim().is_empty() || self.knows_evidence(&evidence_id) {
            return false;
        }
        self.known_evidence_ids.push(evidence_id);
        true
    }

    pub fn knows_conclusion(&self, conclusion_id: &str) -> bool {
        self.known_conclusion_ids
            .iter()
            .any(|known| known == conclusion_id)
    }

    /// Record one authored conclusion for this character only.
    pub fn record_conclusion(&mut self, conclusion_id: impl Into<String>) -> bool {
        let conclusion_id = conclusion_id.into();
        if conclusion_id.trim().is_empty() || self.knows_conclusion(&conclusion_id) {
            return false;
        }
        self.known_conclusion_ids.push(conclusion_id);
        true
    }

    pub fn knows_witness_report(&self, report_id: &str) -> bool {
        self.known_witness_reports
            .iter()
            .any(|report| report.id == report_id)
    }

    /// Record one explicitly received report in this character's Casebook.
    pub fn record_witness_report(&mut self, report: WitnessReport) -> bool {
        if report.id.trim().is_empty() || self.knows_witness_report(&report.id) {
            return false;
        }
        self.known_witness_reports.push(report);
        true
    }

    pub fn knows_knowledge_claim(&self, claim_id: &str) -> bool {
        self.known_knowledge_claim_revision(claim_id).is_some()
    }

    pub fn known_knowledge_claim_revision(&self, claim_id: &str) -> Option<u32> {
        self.known_knowledge_claims
            .iter()
            .filter(|record| record.claim.id == claim_id)
            .map(|record| record.claim.revision)
            .max()
    }

    /// Record a newly received account or a later correction without erasing
    /// the character's earlier Casebook record.
    pub fn record_knowledge_claim(&mut self, record: CollectedKnowledgeClaim) -> bool {
        if record.claim.id.trim().is_empty()
            || self
                .known_knowledge_claim_revision(&record.claim.id)
                .is_some_and(|revision| revision >= record.claim.revision)
        {
            return false;
        }
        self.known_knowledge_claims.push(record);
        true
    }

    pub fn is_item_equipped(&self, item_id: EntityId) -> bool {
        self.equipped_items
            .iter()
            .any(|equipped| equipped.item_id == item_id)
    }

    /// Equip an inventory item in its authored slot. An existing item in that
    /// slot is unequipped but remains in inventory.
    pub fn equip_item(
        &mut self,
        equipped: EquippedItem,
    ) -> Result<Option<EquippedItem>, &'static str> {
        if !self
            .inventory
            .iter()
            .any(|item| item.id == equipped.item_id)
        {
            return Err("That item is not in the character's inventory.");
        }
        if equipped.definition_id.trim().is_empty()
            || equipped.slot.trim().is_empty()
            || equipped.character_part_ids.is_empty()
            || equipped
                .character_part_ids
                .iter()
                .any(|id| id.trim().is_empty())
        {
            return Err("That equipment definition is incomplete.");
        }

        let previous = self
            .equipped_items
            .iter()
            .find(|current| current.slot == equipped.slot || current.item_id == equipped.item_id)
            .cloned();
        self.equipped_items
            .retain(|current| current.slot != equipped.slot && current.item_id != equipped.item_id);
        self.equipped_items.push(equipped);
        self.equipped_items.sort_by(|left, right| {
            left.slot
                .cmp(&right.slot)
                .then_with(|| left.item_id.cmp(&right.item_id))
        });
        Ok(previous)
    }

    pub fn unequip_item(&mut self, item_id: EntityId) -> bool {
        let original_len = self.equipped_items.len();
        self.equipped_items
            .retain(|equipped| equipped.item_id != item_id);
        original_len != self.equipped_items.len()
    }

    pub fn effective_might(&self) -> i32 {
        self.attributes.might + condition_penalty(&self.conditions, "Wounded")
    }

    pub fn effective_insight(&self) -> i32 {
        self.attributes.insight + condition_penalty(&self.conditions, "Exhausted")
    }

    pub fn effective_endurance(&self) -> i32 {
        self.attributes.endurance
            + self
                .conditions
                .iter()
                .map(|condition| condition.bonus)
                .sum::<i32>()
    }

    pub fn heal(&mut self, amount: i32) {
        self.hp = (self.hp + amount).min(self.max_hp);
    }
}

impl Faction {
    pub fn new(id: EntityId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            reputation: 0,
            memory: Vec::new(),
        }
    }
}

impl Corpse {
    /// Set or clear the corpse's authoritative absolute global position.
    ///
    /// Returns false when the requested value is already stored. No local-map
    /// tile or terrain-height conversion is performed here.
    pub fn set_global_spatial_position(&mut self, position: Option<GlobalSpatialPosition>) -> bool {
        if self.global_spatial_position == position {
            return false;
        }
        self.global_spatial_position = position;
        true
    }
}

impl Npc {
    /// Set or clear the actor's authoritative absolute global position.
    ///
    /// Returns false when the requested value is already stored. No local-map
    /// tile or terrain-height conversion is performed here.
    pub fn set_global_spatial_position(&mut self, position: Option<GlobalSpatialPosition>) -> bool {
        if self.global_spatial_position == position {
            return false;
        }
        self.global_spatial_position = position;
        true
    }

    pub fn new(
        id: EntityId,
        name: impl Into<String>,
        title: impl Into<String>,
        location_id: EntityId,
        faction_id: Option<EntityId>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            title: title.into(),
            location_id,
            global_spatial_position: None,
            content_id: None,
            faction_id,
            memory: Vec::new(),
            witness_reports: Vec::new(),
            knowledge_claims: Vec::new(),
            last_knowledge_exchange_minute: 0,
        }
    }

    pub fn display_name(&self) -> String {
        format!("{} the {}", self.name, self.title)
    }
}

impl Quest {
    #[allow(clippy::too_many_arguments)] // for new()
    pub fn new(
        id: EntityId,
        content_id: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
        target_location_id: EntityId,
        faction_id: EntityId,
        giver_npc_id: EntityId,
        required_item_name: impl Into<String>,
        reward_item_name: impl Into<String>,
    ) -> Self {
        Self {
            id,
            content_id: content_id.into(),
            title: title.into(),
            description: description.into(),
            target_location_id,
            faction_id,
            giver_npc_id,
            required_item_name: required_item_name.into(),
            reward_item_name: reward_item_name.into(),
            objectives: Vec::new(),
            completed_by: None,
            offered: false,
            completed: false,
            reward_claimed: false,
        }
    }
}

fn condition_penalty(conditions: &[Condition], name: &str) -> i32 {
    conditions
        .iter()
        .filter(|condition| condition.name == name)
        .map(|condition| condition.penalty)
        .sum()
}

fn new_world_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0)
}

pub fn create_new_state(
    world_name: &str,
    mode: WorldMode,
    character_name: String,
    title: String,
) -> GameState {
    let content = load_campaign_content();
    let config = crate::procedural::WorldGenerationConfig::default();
    let seed = new_world_seed();
    let mut world = crate::procedural::generate_world(world_name, seed, config);
    world.mode = mode;
    world.generation = Some(WorldGenerationMetadata {
        seed,
        region_count: config.region_count,
        location_count: config.location_count,
        extra_edges: config.extra_edges,
        geography_ruleset_version: GEOGRAPHY_RULESET_VERSION,
    });
    world.geography_seed = Some(seed);
    world.geography_ruleset_version = GEOGRAPHY_RULESET_VERSION;
    crate::procedural::place_authored_content(&mut world, &content);
    world.record_history(0, "A new world stirs beneath ash and ruin.");
    let mut character = world.spawn_character(character_name, title);
    character.appearance_parts =
        crate::character_appearance::default_character_appearance_ids(&content.character_parts);
    world.record_history(
        0,
        format!("{} entered the world.", character.display_name()),
    );
    GameState {
        world,
        character,
        threat: ThreatState::default(),
        corpses: Vec::new(),
        factions: Vec::new(),
        npcs: Vec::new(),
        quests: Vec::new(),
        last_announced_location_id: None,
        rng_state: crate::rng::DeterministicRng::new(seed ^ 0xA5A5_5A5A_1234_5678).state(),
        campaign_content: Some(content),
    }
}

pub fn create_inherited_state(
    state: &GameState,
    character_name: String,
    title: String,
) -> GameState {
    let mut world = state.world.clone();
    world.mode = WorldMode::Inherited;
    let content = state
        .campaign_content
        .clone()
        .unwrap_or_else(load_campaign_content);
    content.seed_world(&mut world);
    let mut character = world.spawn_character(character_name, title);
    character.appearance_parts = state.character.appearance_parts.clone();
    let turn = world.history.last().map(|entry| entry.turn).unwrap_or(0);
    world.record_history(
        turn,
        format!("{} inherited the world.", character.display_name()),
    );
    let mut inherited_factions = state.factions.clone();
    for faction in &mut inherited_factions {
        faction.reputation = 0;
    }
    GameState {
        world,
        character,
        threat: ThreatState::default(),
        corpses: state.corpses.clone(),
        factions: inherited_factions,
        npcs: state.npcs.clone(),
        quests: Vec::new(),
        last_announced_location_id: None,
        rng_state: state.rng_state,
        campaign_content: Some(content),
    }
}

#[cfg(test)]
#[path = "../tests/unit/model.rs"]
mod tests;
