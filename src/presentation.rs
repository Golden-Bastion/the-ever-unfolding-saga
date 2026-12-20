//! Presentation-facing data models shared by frontend renderers.
//!
//! These types intentionally contain no ratatui/crossterm types and no gameplay
//! behavior. Gameplay and screen modules can translate authoritative game state
//! into these models, while a frontend is responsible for rendering them.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CharacterView {
    pub name: String,
    pub title: String,
    pub hp: i32,
    pub max_hp: i32,
}

impl CharacterView {
    pub(crate) fn display_name(&self) -> String {
        if self.title.is_empty() {
            self.name.clone()
        } else {
            format!("{} the {}", self.name, self.title)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AttributesView {
    pub might: i32,
    pub insight: i32,
    pub endurance: i32,
    pub effective_might: i32,
    pub effective_insight: i32,
    pub effective_endurance: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConditionView {
    pub name: String,
    pub remaining: u32,
    pub penalty: i32,
    pub bonus: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EvidenceView {
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeductionView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub supporting_findings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WitnessReportView {
    pub id: String,
    pub witness_name: String,
    pub summary: String,
    pub source_label: String,
    pub observed_day: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct KnowledgeClaimView {
    pub id: String,
    pub subject_id: String,
    pub subject_title: String,
    pub statement: String,
    pub basis_label: String,
    pub attribution: Option<String>,
    pub source_npc_name: String,
    pub collected_day: u32,
    pub revision: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CharacterSheetView {
    pub character: CharacterView,
    pub level: u32,
    pub experience: u32,
    pub next_level_experience: u32,
    pub attributes: AttributesView,
    pub conditions: Vec<ConditionView>,
    pub factions: Vec<FactionView>,
    /// Evidence understood by this character, in the order it was learned.
    pub evidence: Vec<EvidenceView>,
    /// Conclusions manually recorded by this character.
    pub known_conclusions: Vec<EvidenceView>,
    /// Deductions whose prerequisites are satisfied but which have not been recorded.
    pub available_deductions: Vec<DeductionView>,
    /// Witness accounts this character explicitly collected from NPCs.
    pub witness_reports: Vec<WitnessReportView>,
    /// Claims explicitly received from NPCs, grouped by subject ID in the view.
    pub knowledge_claims: Vec<KnowledgeClaimView>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ItemView {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub equipped: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LocationView {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub region_name: String,
    pub dangerous: bool,
    pub scene_image: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum HistoryEntryViewType {
    #[default]
    Narrative,
    Event,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HistoryEntryView {
    pub day: u32,
    pub entry_type: HistoryEntryViewType,
    pub text: String,
    pub event_id: Option<String>,
    pub location_name: Option<String>,
    pub outcome: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FactionView {
    pub name: String,
    pub reputation: i32,
    pub memories: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NpcView {
    pub name: String,
    pub title: String,
    pub faction_name: Option<String>,
}

impl NpcView {
    pub(crate) fn display_name(&self) -> String {
        if self.title.is_empty() {
            self.name.clone()
        } else {
            format!("{} the {}", self.name, self.title)
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct QuestObjectiveView {
    pub label: String,
    pub progress: u32,
    pub required: u32,
    pub completed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct QuestView {
    pub id: u64,
    pub tracked: bool,
    pub title: String,
    pub description: String,
    pub objectives: Vec<QuestObjectiveView>,
    pub status: String,
    pub completed: bool,
    pub reward_claimed: bool,
    pub reward_item_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CombatantView {
    pub name: String,
    pub current_hp: i32,
    pub max_hp: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CombatView {
    pub character: CharacterView,
    pub player_condition: Option<String>,
    pub enemy: CombatantView,
    pub enemy_power: i32,
    pub location_name: String,
    pub turn: u32,
    pub events: Vec<String>,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CombatResultView {
    pub combat: CombatView,
    pub result_title: String,
    pub result_note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HistoryView {
    pub world_name: String,
    pub time: String,
    pub character: CharacterView,
    pub entries: Vec<HistoryEntryView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorldMapNodeView {
    pub location: LocationView,
    /// This node is the next destination for the character's tracked quest.
    pub tracked_objective: bool,
    pub region_id: u64,
    pub explored: bool,
    pub current: bool,
    pub reachable: bool,
    pub fast_travel_index: Option<usize>,
    pub fast_travel_steps: Option<usize>,
    /// Estimated journey duration in two-hour world-time points.
    pub fast_travel_time_points: Option<u32>,
    /// Persistent global macro-geography anchor (`MacroCoordinate.x, .y`), when
    /// this location's geography has already been embedded. Presentation-only
    /// placement data derived from the authoritative anchor; never a second
    /// source of position truth.
    pub anchor: Option<(i64, i64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorldMapDestinationView {
    pub location: LocationView,
    pub route_steps: usize,
    /// Total estimated journey duration in two-hour world-time points.
    pub travel_time_points: u32,
}

/// Broad physical feature a discovered route crosses, for map iconography only.
/// Mirrors `geography::routes::RouteCrossingKind`; never recomputed independently.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum WorldMapCrossingKind {
    #[default]
    MountainPass,
    River,
    Lake,
    Ocean,
    UnresolvedWater,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct WorldMapCrossingView {
    pub x: i64,
    pub y: i64,
    pub kind: WorldMapCrossingKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorldMapRouteView {
    /// Stable identity of the authoritative route record.
    pub id: String,
    pub from_id: u64,
    pub to_id: u64,
    pub bidirectional: bool,
    /// Persisted macro-geography path for this discovered route, as global
    /// `(MacroCoordinate.x, .y)` pairs in travel order. Empty when the route
    /// has no planned geometry yet; presentation falls back to a straight
    /// line between the two endpoint anchors.
    pub path: Vec<(i64, i64)>,
    /// Physical crossings along this route's persisted path, for map markers.
    pub crossings: Vec<WorldMapCrossingView>,
}

/// A surveyed region whose macro-geography may be sampled for map terrain.
/// Only regions containing at least one currently visible node are included,
/// so terrain is never drawn for geography the player has no reason to see.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorldMapRegionView {
    pub region_id: u64,
    /// Global macro-coordinate of this region's local (0, 0) sample.
    pub origin_x: i64,
    pub origin_y: i64,
    /// Existing bounded regional survey summary; never detailed local samples.
    pub broad_terrain: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorldMapView {
    pub current_location: Option<LocationView>,
    /// Broad geography learned by surveying the current region.
    pub current_region_overview: Vec<String>,
    pub nodes: Vec<WorldMapNodeView>,
    pub routes: Vec<WorldMapRouteView>,
    /// Previously visited destinations reachable through the explored reciprocal route graph.
    pub fast_travel_destinations: Vec<WorldMapDestinationView>,
    /// Surveyed regions eligible for geography-backed terrain presentation.
    /// Presentation must not sample macro-geography outside this set.
    pub surveyed_regions: Vec<WorldMapRegionView>,
    /// World generation seed/ruleset, for sampling geography within
    /// `surveyed_regions` only. `None` when no world generation seed is
    /// available yet (for example a freshly authored sandbox world).
    pub geography_seed: Option<u64>,
    pub geography_ruleset_version: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TalkView {
    pub npcs: Vec<NpcView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CharacterPortraitLayerView {
    pub id: String,
    pub slot: String,
    pub asset: String,
    pub layer: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CharacterPortraitView {
    pub layers: Vec<CharacterPortraitLayerView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConversationView {
    pub player: CharacterView,
    pub player_portrait: CharacterPortraitView,
    pub npc: NpcView,
    pub npc_portrait: CharacterPortraitView,
    /// Legacy ASCII portrait retained as a temporary fallback.
    pub portrait: Option<String>,
    pub memory: Option<String>,
    pub options: Vec<String>,
    /// Index of the explicit dialogue choice that collects unshared witness reports.
    pub witness_report_choice: Option<usize>,
    /// Explicit dialogue choice for collecting authored NPC-held claims.
    pub knowledge_claim_choice: Option<usize>,
    pub available: bool,
    pub unavailable_message: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InventoryView {
    pub character: CharacterView,
    pub items: Vec<ItemView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InventoryDetailView {
    pub item: ItemView,
    pub position: usize,
    pub total: usize,
    pub art: Option<String>,
    pub equipment_slot: Option<String>,
    pub equipped: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct QuestLogView {
    pub character: CharacterView,
    pub quests: Vec<QuestView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MeditationTargetView {
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MeditationView {
    pub character: CharacterView,
    pub current_time: String,
    pub safe_to_meditate: bool,
    pub unavailable_message: Option<String>,
    pub targets: Vec<MeditationTargetView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MeditationResultView {
    pub ending_time: String,
    pub portions: u32,
    pub hp_recovered: i32,
    pub exhausted_removed: bool,
    pub well_rested_applied: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ScreenView {
    pub title: String,
    pub subtitle: Option<String>,
    pub art: Option<String>,
    pub body: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeathView {
    pub screen: ScreenView,
    pub character: CharacterView,
    pub location_name: String,
    pub turn: u32,
    pub deeds: Vec<String>,
    pub faction_standing: Vec<FactionView>,
    pub dropped_items: Vec<ItemView>,
    pub memory_note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RemainsEntryView {
    pub id: u64,
    pub label: String,
    pub former_name: String,
    pub former_title: String,
    pub scavenged: bool,
    pub items: Vec<ItemView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RemainsView {
    pub location_name: String,
    pub remains: Vec<RemainsEntryView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RemainsResultView {
    pub location_name: String,
    pub former_name: String,
    pub former_title: String,
    pub items: Vec<ItemView>,
    pub hidden_item: Option<ItemView>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConsoleCandidateView {
    pub value: String,
    pub hint: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ConsoleScrollView {
    #[default]
    Follow,
    Offset(usize),
    Home,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ConsoleView {
    pub output: Vec<String>,
    pub input: String,
    pub scroll: ConsoleScrollView,
    pub completion_scroll: usize,
    pub candidates: Vec<ConsoleCandidateView>,
    pub selected: usize,
    pub autocomplete: bool,
}

#[cfg(test)]
#[path = "../tests/unit/presentation.rs"]
mod tests;
