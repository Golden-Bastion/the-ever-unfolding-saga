# Content System

The content system moves campaign definitions out of gameplay code and loads them as validated runtime data.

## Base content

The base campaign is stored in `data/base_content.json`. Stable content IDs identify locations, factions, NPCs, quests, encounters, atmosphere, and events. World creation seeds game state from the loaded definitions instead of relying on large hardcoded bootstrap tables.

## Modules

The content implementation was split into three responsibilities:

- `content/definitions.rs` contains data structures and validation rules.
- `content/loader.rs` handles base/mod discovery, loading, merging, event filtering, path discovery, and loader tests.
- `content/seeding.rs` translates validated content into the initial world state.

`content.rs` remains a compatibility-facing facade for the existing loading entry point.

## Mods

Mods are discovered under `data/mods` and loaded after the base content. Content is merged using stable IDs and location keys, allowing mods to replace or extend compatible definitions without duplicating the whole campaign.

Broken mod files produce load warnings instead of crashing the game. Mod validation is performed alongside the base validation rules and can reference compatible base content where the schema allows it.

## Validation

Content loading validates duplicate IDs, broken references, event definitions, faction references, reputation ranges, and other cross-content dependencies. Invalid definitions are rejected while valid content continues loading when possible.

## Generated regional and frontier content

Generated-world bootstrap derives region profiles from the shared macro-geography rather than selecting themes independently of the environment. Each surface region samples a fixed 4×4 grid within its stable region coordinate. Biome distribution, average temperature and moisture, elevation, and mountain-ridge coverage determine the broad theme and climate; prosperity, danger, population, and resource descriptors use separate deterministic variation. Regions without usable surface samples retain a stable seeded fallback.

Location profiles use the persistent location-geography stable key, the biome at the location's global anchor, and its current route degree. The key namespaces the location-role and naming streams, so adding another location does not shift the random sequence for existing identities. Generated NPC names use the same location identity with a separate stream. These profiles remain derived data; meaningful generated names, descriptions, danger flags, factions, and NPC records are written to the existing persistent world/actor state.

When a frontier route first materializes a new location, only that location is populated. A newly created frontier region receives a geography-shaped name and description; the destination receives a context-sensitive identity and residents/faction presence where its profile supports them. Repeated discovery reuses the stable location record and does not repopulate it. Authored locations and already-materialized destinations are not rewritten. The initial new-world bootstrap still uses its existing world-wide generation pass.

The resource list is currently regional context for naming and description, not a set of spawned or collectible resource nodes. Procedural location plans, physical landmarks, hazards, discoveries, generated quests/events, and neighbor-role distribution constraints remain future work.

## Authored NPC knowledge claims

An NPC definition may include an optional `knowledge_claims` array. Each claim has a globally stable `id`, a shared `subject_id` and `subject_title`, a statement, and a basis (`direct_observation`, `hearsay`, or `inference`). Hearsay requires a non-empty attribution. Claims with the same subject ID must use the same subject title so the Casebook can compare them consistently. Claim IDs are unique across all NPCs and mods. Mod content extends or replaces claims by stable ID while preserving other claims on that NPC.

Optional `revision` is a non-negative correction sequence for a stable claim ID; a later content/mod revision may replace an earlier account without changing its identity. Optional `deliberately_deceptive` marks an authored assertion whose source knowingly intends to mislead. It is internal simulation metadata and is never presented as a player-facing truth verdict. Runtime-only `origin_basis` and `origin_attribution` fields preserve the original source's stated basis and attribution when a claim is passed between NPCs; content authors normally omit them.

Authored NPCs retain their stable content ID in runtime state; legacy saves are matched by their existing name once and backfilled. NPC-held claims are seeded into persistent NPC state, including existing saves through idempotent additive reconciliation. During active local exploration, the local communication system may transfer claims between placed NPCs through bounded, scheduled conversations; it does not broadcast by faction or search other locations. Each transmission records the immediate speaker and preserves the original claim provenance. Higher revisions replace stale NPC copies and become additional Casebook entries only when the player explicitly asks the source NPC. Casebook history remains character-owned and is not inherited. Manual deductions continue to reference stable claim IDs, so a correction updates the account associated with that identity without silently recording a conclusion for the player.


## Authored local-map layouts

A location may optionally declare a `spatial_layout` identifier. The current built-in identifiers are `shrine_chamber` (Old Shrine), `ashen_gate_causeway` (Ashen Gate), and `hollow_market_square` (Hollow Market). These select deterministic renderer-neutral terrain, props, room membership, and door topology for newly generated local maps. The standard outdoor map now defaults to 64×48 tiles; the gate and market templates require at least 64×16. The shrine chamber remains a compact 32×24 interior and can be generated from maps as small as 24×12. Unknown identifiers and layouts that do not fit the configured dimensions fall back to procedural generation. Authored layout changes do not rewrite established maps saved by a player. The local-map generator version advances when these generation defaults or layouts change, but established saved geometry remains authoritative.

## Authored local-map passage placement

A location may define an optional `exit_placements` object keyed by the stable content ID of one of its declared `exits`. Each entry contains a compass `side` (`north`, `east`, `south`, or `west`) and an `offset_q16` from `0` to `65535`. The offset follows the playable edge axis: west-to-east on north/south edges and north-to-south on east/west edges. Zero selects the first playable edge tile; `65535` selects the last. The generator resolves the anchor to the nearest safe, reachable tile on that same edge, preserving the authored side when nearby cells are occupied or blocked. Normalized anchors remain meaningful across different local-map dimensions without exposing fragile absolute tile coordinates.

The older `exit_sides` object remains supported as a side-only fallback when no `exit_placements` entry exists for the same destination. A normalized placement takes precedence when both are present. When neither is authored, the existing macro-route heading and deterministic compass-side fallback apply. Existing saved passage IDs and positions are never moved when content changes; preferences affect only newly added passages. Validation rejects preferences that reference destinations not declared in the same location's `exits` list. Older content defaults to no preferences.

The base campaign demonstrates normalized placements on Ashen Gate and retains side-only preferences on Hollow Market as a legacy-format example.

## Authored spatial discoveries

A location may define an optional `spatial_discoveries` array. Each entry has a stable `id`, a player-facing `title`, a `description`, and an optional `requires_evidence` array containing stable IDs of other spatial discoveries. These definitions become points of interest when that location's local map is first generated. Placement is deterministic for the established map seed and avoids blocked or unreachable cells, exits, and actor placements. All listed prerequisites must be known by the current character before the Examine action becomes available. An empty list keeps the older generic fallback for locations that have not received authored discoveries yet.

Evidence IDs are global across campaign locations. Content validation rejects empty, repeated, self-referential, unknown, or cyclic prerequisites. Mods may extend a location's discoveries or override an entry by stable ID; a matching ID replaces its title, description, and prerequisite list. New discovery definitions do not rewrite an already-persisted local map: an established map remains authoritative for its generated placements and evidence requirements.

The base campaign demonstrates a cross-location investigation: the scraped Ashen Gate hinge leads to newer road tracks, which lead to a disturbed Hollow Market stall and a lantern with its wick removed. That residue is then traced through the fresh soot at Old Shrine to the black altar. Each step requires the preceding evidence ID, and `quest.quiet_old_shrine` requires the final `poi.old_shrine.black_altar` finding.

The local map stores the physical `discovered` and `interacted` flags. Character understanding is separate: each character stores the evidence IDs they personally learned in `known_evidence_ids`. Examining a clue records its ID for that character. A later character may examine a site that was already interacted with in a previous life, but does not inherit the previous character's deductions. Older saves default missing prerequisite and character-knowledge fields to empty collections.

## Evidence-linked quest objectives

A quest template may define `required_evidence_ids` and `required_deduction_ids` arrays. Evidence IDs must reference authored spatial discoveries; deduction IDs must reference authored conclusions. IDs must be unique within their respective arrays. Campaign seeding adds a `DiscoverEvidence` objective for each required evidence ID and a `RecordDeduction` objective for each required deduction ID, using the authored title as its player-facing label. These objectives are appended to the quest's existing visit, item, and encounter objectives; they do not replace them. Evidence progress follows the current character's learned evidence, while deduction progress follows conclusions explicitly recorded from the Casebook. A deduction objective has no map destination because it is completed through the Casebook action rather than by visiting another location.

## Data-driven spatial encounters

Campaign content may define multiple `encounters` profiles for a location. New profiles should declare a stable `id` and stable `location_id`; `location_name` remains required for human-readable content and compatibility with older definitions. An optional `quest_id` links the selected profile to a quest's location-scoped defeat objective, so alternate enemies can advance the same authored quest. An optional `spawn_group` determines which encounter slot the profile belongs to. Profiles without this field belong to the shared default group.

Each profile defines `enemy_name`, `description`, `enemy_hp`, `enemy_power`, and `trophy_item_name`. `weight` defaults to 1 and controls selection among eligible profiles. `chance_percent` is an optional 0–100 deterministic spawn roll and defaults to 100. Optional `conditions` can constrain selection by `night`, `dangerous`, `min_day`, `max_day`, `required_completed_quest_id`, and `required_condition_name`. Content validation checks profile identity, combat values, location and quest references, location ID/name consistency, chance and weight ranges, and condition ranges.

For example:

```json
{
  "id": "encounter.old_shrine.ashen_wretch",
  "location_id": "location.old_shrine",
  "quest_id": "quest.quiet_old_shrine",
  "spawn_group": "night_watch",
  "location_name": "Old Shrine",
  "enemy_name": "Ashen Wretch",
  "enemy_hp": 12,
  "enemy_power": 3,
  "trophy_item_name": "Wretch's Token",
  "description": "A hostile figure watches the ruined altar.",
  "weight": 3,
  "chance_percent": 80,
  "conditions": {
    "dangerous": true,
    "night": true,
    "min_day": 2,
    "required_completed_quest_id": "quest.first_steps",
    "required_condition_name": "Wounded"
  }
}
```

On local-map entry, profiles are grouped by `spawn_group`. Within each group, eligible profiles are filtered by their authored conditions and deterministic chance roll, then one profile is selected by weight. A missing group uses the default group, so older content and current ungrouped campaign profiles continue to form one shared alternative pool. Each distinct group is evaluated independently, with its own deterministic selection seed; this allows multiple records to materialize on one map without consuming the general gameplay random stream.

The selected profile and group are snapshotted into the persistent local map as an encounter record, including its optional quest ID. Existing records—including defeated records—reserve their group and are never rerolled, healed, moved, or respawned by content updates. A group with no eligible profile remains unresolved and can materialize on a later map entry if its conditions become true. A map can therefore hold one encounter per spawn group, with every record assigned a distinct reachable position.

New stable-ID profiles are evaluated using their authored conditions without requiring the legacy global threat flag. Older location-name-only definitions without the new spawn metadata still deserialize with safe defaults and retain the legacy location-scoped threat gate. Mods override a profile by stable ID or, for legacy definitions without IDs, override the existing location profile while preserving its new spawn metadata. New alternative profiles should always use stable IDs.
## Optional assets

Content may reference optional ASCII portraits, location scene art, and item illustrations. Missing optional visual assets must not crash the game or make content inaccessible. Use appropriate fallbacks while preserving the intended graphics-first presentation for spatial gameplay; text-only fallback is a resilience measure, not the product’s overall identity.

## Compatibility and runtime use

Campaign content is runtime data rather than save data. Saves keep persistent world state and rehydrate the current campaign definitions when loaded. The runtime caches loaded campaign content so repeated gameplay actions do not reload files unnecessarily.

## Design direction

Keep campaign data declarative and stable-ID based. Put reusable content in data files and keep game code responsible for generic behavior rather than embedding campaign-specific definitions in control flow.


## Modular character illustrations

Campaign content may define reusable `character_parts`. The bundled campaign includes 17 starter entries: 15 portrait parts spanning body, face, hair, headgear, and accessory slots, plus two spatial-only anatomy parts for arms and legs. Every layer is a transparent 64×96 PNG aligned to a shared portrait canvas. Each part has a stable ID, slot, selection mode, selection weight, draw layer, and optional required/excluded appearance tags. Portrait parts have a mod-aware PNG asset reference; spatial-only parts deliberately have no portrait asset. NPC definitions may specify optional `appearance_tags`; the player and NPC use the same renderer-neutral weighted generator.

The generator selects zero or one compatible part per slot from a deterministic seed derived from the world generation seed and the actor's persistent entity ID. Headgear and accessory slots are optional and receive a weighted "none" outcome, so NPCs may naturally appear without either layer. The same actor therefore retains the same composition across redraws and save/load without storing Bevy handles or selected asset paths in saves. Player creation can explicitly choose none for either optional slot; that choice is stored as a stable slot-specific marker, while older saves without the marker continue to use the first available part. Mods may add parts or replace a definition by stable ID; assets are resolved through the normal mod-aware loader. The dialogue scene composites available transparent PNG layers in ascending draw order. Missing assets or empty slots are omitted; the legacy ASCII portrait is retained as a fallback when no usable NPC layer can be loaded.

The content and generator layers do not load images or depend on Bevy. A frontend composes the returned assets in their declared draw order.

### Spatial character layers

Spatial character layers extend the same stable-ID catalogue rather than introducing a parallel appearance system. Each participating layer may declare an optional `spatial_asset` reference and use the shared directional animation profile. `spatial_appearance` is a separate weighted selector for anatomy that belongs only in spatial actors; it is excluded from dialogue portraits, has no portrait PNG, and uses its optional spatial atlas or a generated placeholder. Player creation stores its selected stable IDs, while NPCs select it deterministically from a separate seed stream so adding anatomy layers does not reroll existing portrait choices. When no spatial atlas is supplied, the renderer generates a slot-shaped placeholder layer. All layers in one composition must agree on frame width/height, atlas columns/rows, direction rows, clip timing, pixel alignment, and ground baseline. The existing player animation manifest is the initial shared profile; any future profile must have an explicit stable ID and validated contract. Existing portrait-only entries remain valid and are not implicitly treated as spatial atlases. The portrait `asset` and spatial `spatial_asset` are independent references.

Composition order is deterministic: ascending draw layer, then slot, then stable part ID. The compositor uses source-over alpha blending and caches the completed atlas by the ordered stable part IDs and animation dimensions, not by actor identity or transient Bevy handles. Player selection remains explicit; NPC selection remains derived from the world seed and persistent actor ID. Active hostile appearances derive from stable encounter IDs. Missing or invalid optional spatial atlases are replaced by flat-colour geometric layers; the existing whole-character sprite remains a fallback when no usable character catalogue exists. The generated layers are aligned to the shared 32×48 frame canvas in a 6×8 directional idle/walk atlas, with all frames sharing a ground baseline. The bundled spatial-only anatomy currently separates the torso (the existing `body` slot) from independently composed arms and legs. These are functional placeholder shapes, not finished character artwork. Authoritative equipment mappings now contribute explicit stable part IDs to the same composition; inventory possession alone never creates a worn layer. Modded spatial atlases must match the complete 192×384 RGBA8 sRGB contract. The composition cache is bounded.

Character parts use one of three selection modes: `appearance` (the default, eligible for deterministic weighted appearance selection), `condition` (automatically included only when its exact `requires_conditions`/`excludes_conditions` selectors match authoritative character conditions), or `explicit` (never randomized and included only when its stable ID is supplied by an authoritative selection source). Condition selectors are valid only for `condition` parts. Condition overlays do not alter portrait generation or calculate injury outcomes. A condition overlay is removed automatically when its enabling condition is absent. Explicit selection is the only equipment/held-item layer source. A campaign or mod may define an `equipment_items` entry with a stable definition ID, exact existing item name, slot, and one or more `character_part_ids`. Each referenced part must exist, use the `explicit` selection mode, and declare the same slot. An explicit spatial equipment part may omit its portrait asset and instead use a `spatial_asset` or the slot's flat-colour placeholder. Equipment definitions merge by stable ID across mods; duplicate IDs or item names, unknown part IDs, randomized parts, and slot mismatches fail content validation.

Runtime equipment records point to the existing inventory item instance ID and retain the equipment definition ID, slot, and explicit character-part IDs. Equip/unequip never creates or deletes an inventory item; equipping a new item in an occupied slot unequips the previous item but leaves it in the pack. The item instance must still exist in that character's inventory. The renderer consumes only the saved equipped records and their explicit IDs; it does not infer gear from an item's name, description, visual art, or mere inventory presence. This increment establishes equipment appearance and slot ownership, not equipment-derived combat/stat bonuses.

Death transfers inventory and equipped references into the corpse once, then snapshots the former character's part IDs, active condition names, and resolved layer IDs/slots/draw order/placeholder colours. Saves contain stable semantic data only, never Bevy handles, image bytes, or composed atlases. Corpse rendering resolves available current assets by stable ID and keeps the saved geometric fallback when a part or its mod asset is unavailable. Recovering an item returns it as inventory, not automatically equipped on the successor. Older character and corpse records default missing equipment/snapshot fields to empty values without a save-envelope migration. The current corpse treatment is static and subdued; a dedicated authored downed-pose animation remains presentation work. See the [equipment system](equipment.md) for the full ownership and persistence contract.

Gameplay owns condition state, equipment state, injury, damage, death, and persistent aftermath. Final authored character/equipment/condition assets are tracked separately in [the non-blocking visual asset backlog](https://github.com/Golden-Bastion/the-ever-unfolding-saga/issues/561).
