use std::collections::HashSet;

use crate::content::CampaignContent;
use crate::model::{EntityId, Faction, GameState, Npc, World};
use crate::procedural_characteristics::{
    generate_world_characteristics, Climate, LocationCharacteristics, LocationKind,
    RegionCharacteristics, RegionTheme,
};

const GIVEN_NAMES: &[&str] = &[
    "Aren", "Bryn", "Cala", "Dain", "Eira", "Fenn", "Garr", "Hale", "Iven", "Jora", "Kest", "Lysa",
    "Maren", "Neris", "Orin", "Pella", "Quin", "Rhea", "Soren", "Talia", "Ulric", "Vera", "Wren",
    "Ysolde",
];

const FAMILY_NAMES: &[&str] = &[
    "Vale", "Ash", "Morrow", "Fen", "Stone", "Rook", "Vane", "Harrow", "Thorne", "Wick", "Grim",
    "Hearth", "Briar", "Cairn", "Dusk", "Flint", "Gale", "Marsh", "Pike", "Reeve", "Sable", "Ward",
    "Wren", "Yew",
];

const SETTLEMENT_TERMS: &[&str] = &["Haven", "Watch", "Crossing", "Hold", "Rest", "Market"];
const RUIN_TERMS: &[&str] = &["Ruins", "Remains", "Hollow", "Fall", "Vestige"];
const WILDERNESS_TERMS: &[&str] = &["Wilds", "Grove", "Reach", "Thicket", "Expanse"];
const MINE_TERMS: &[&str] = &["Mine", "Deep", "Pit", "Quarry", "Works"];
const SHRINE_TERMS: &[&str] = &["Shrine", "Sanctum", "Chapel", "Wayside"];
const CROSSROADS_TERMS: &[&str] = &["Fork", "Crossing", "Junction", "Ways", "Roadmeet"];
const NAME_ADJECTIVES: &[&str] = &[
    "Ashen",
    "Black",
    "Bleak",
    "Broken",
    "Cinder",
    "Drowned",
    "Fallen",
    "Frosted",
    "Gloam",
    "Grey",
    "Harrowed",
    "Hollow",
    "Iron",
    "Last",
    "Lost",
    "Mournful",
    "Pale",
    "Quiet",
    "Raven",
    "Red",
    "Sable",
    "Shattered",
    "Silent",
    "Sundered",
    "Thorned",
    "Veiled",
    "Wandering",
    "Worn",
    "Winter",
    "Wyrd",
    "Grim",
    "Forgotten",
];
const NAME_NOUNS: &[&str] = &[
    "Bastion", "Bell", "Briar", "Cairn", "Chapel", "Crown", "Cross", "Dusk", "Ember", "Fallow",
    "Ferry", "Ford", "Gate", "Grave", "Hearth", "Lantern", "March", "Mire", "Oath", "Pilgrim",
    "Raven", "Reach", "Saint", "Spire", "Stone", "Thorn", "Veil", "Watch", "Warden", "Wolf",
    "Hollow", "Ash",
];

/// Populate a generated world with deterministic, context-driven locations,
/// factions, and NPCs. Authored entities are left untouched and names are
/// selected to avoid colliding with authored content.
pub fn populate_generated_entities(
    state: &mut GameState,
    content: &CampaignContent,
) -> (usize, usize) {
    if state.world.generation.is_none() {
        return (0, 0);
    }

    let characteristics = generate_world_characteristics(&state.world);
    let generated_location_names =
        rename_generated_locations(&mut state.world, &characteristics, content);

    let faction_start = state.factions.len();
    let generated_factions = generate_factions(
        &mut state.world,
        &mut state.factions,
        &characteristics,
        content,
    );
    let mut generated_npcs = generate_npcs(
        &mut state.world,
        &state.factions,
        &mut state.npcs,
        &characteristics,
        &generated_location_names,
        content,
    );
    generated_npcs += ensure_generated_faction_representatives(state, content, &generated_factions);

    assert_eq!(
        state.factions.len() - faction_start,
        generated_factions.len()
    );
    (generated_factions.len(), generated_npcs)
}

/// Populate only a newly materialized frontier location. Its region and location
/// profiles use persistent geography keys, so frontier discovery order cannot
/// reroll established neighbours or duplicate inhabitants on re-entry.
pub(crate) fn populate_frontier_location(
    state: &mut GameState,
    content: &CampaignContent,
    location_id: EntityId,
) -> (usize, usize) {
    if state.world.generation.is_none() {
        return (0, 0);
    }
    let Some(location) = state.world.location_by_id(location_id).cloned() else {
        return (0, 0);
    };
    let Some(geography) = state
        .world
        .location_geography
        .iter()
        .find(|record| record.location_id == location_id)
        .cloned()
    else {
        return (0, 0);
    };
    if !geography.stable_key.starts_with("location.frontier.")
        || !location.name.ends_with("Frontier Approach")
    {
        return (0, 0);
    }
    let Some(region) = state
        .world
        .regions
        .iter()
        .find(|region| region.id == location.region_id)
        .cloned()
    else {
        return (0, 0);
    };
    let Some(region_characteristics) =
        crate::procedural_characteristics::generate_region_characteristics_for(
            &state.world,
            region.id,
        )
    else {
        return (0, 0);
    };
    let Some(location_characteristics) =
        crate::procedural_characteristics::generate_location_characteristics_for(
            &state.world,
            location_id,
            &region_characteristics,
        )
    else {
        return (0, 0);
    };

    let world_seed = state
        .world
        .geography_seed
        .or_else(|| {
            state
                .world
                .generation
                .as_ref()
                .map(|generation| generation.seed)
        })
        .unwrap_or(state.world.id);
    if region.name.starts_with("Frontier Region (") {
        if let Some(coordinate) = region.coordinate {
            let mut name = frontier_region_name(&region_characteristics, coordinate, world_seed);
            if state
                .world
                .regions
                .iter()
                .any(|existing| existing.id != region.id && existing.name == name)
            {
                let suffix = crate::procedural_characteristics::stable_key_seed(
                    world_seed,
                    &geography.stable_key,
                    FRONTIER_REGION_NAME_CHANNEL,
                );
                name = format!("{name} {:04X}", suffix as u16);
            }
            let description = format!(
                "A {} {} region shaped by its terrain and climate. Its known regional resources include {}.",
                climate_label(region_characteristics.climate),
                theme_label(region_characteristics.theme),
                region_characteristics.resources.join(", ")
            );
            if let Some(runtime_region) = state
                .world
                .regions
                .iter_mut()
                .find(|candidate| candidate.id == region.id)
            {
                runtime_region.name = name;
                runtime_region.description = description;
            }
        }
    }

    let name_seed = crate::procedural_characteristics::stable_key_seed(
        world_seed,
        &geography.stable_key,
        FRONTIER_LOCATION_NAME_CHANNEL,
    );
    let base = location_base_name(
        location_characteristics.kind,
        region_characteristics.theme,
        region_characteristics.climate,
    );
    let term = term_for(
        location_characteristics.kind,
        name_seed as usize % term_pool_len(location_characteristics.kind),
    );
    let epithet_seed = crate::procedural_characteristics::stable_key_seed(
        world_seed,
        &geography.stable_key,
        LOCATION_EPITHET_CHANNEL,
    );
    let adjective = NAME_ADJECTIVES[epithet_seed as usize % NAME_ADJECTIVES.len()];
    let noun = NAME_NOUNS[(epithet_seed >> 32) as usize % NAME_NOUNS.len()];
    let mut candidate = format!("{base} {term} of the {adjective} {noun}");
    if state
        .world
        .locations
        .iter()
        .any(|existing| existing.id != location_id && existing.name == candidate)
    {
        candidate = format!("{candidate} {:04X}", name_seed as u16);
    }
    let description = generated_location_description(
        &location_characteristics,
        &region_characteristics,
        &candidate,
    );
    if let Some(runtime_location) = state.world.location_by_id_mut(location_id) {
        runtime_location.name = candidate;
        runtime_location.description = description;
        runtime_location.dangerous = location_characteristics.danger >= 60;
    }

    let region_profiles = crate::procedural_characteristics::WorldCharacteristics {
        regions: vec![region_characteristics],
        locations: vec![location_characteristics.clone()],
    };
    let generated_factions = generate_factions(
        &mut state.world,
        &mut state.factions,
        &region_profiles,
        content,
    );
    let generated_location_ids = HashSet::from([location_id]);
    let mut generated_npcs = generate_npcs(
        &mut state.world,
        &state.factions,
        &mut state.npcs,
        &region_profiles,
        &generated_location_ids,
        content,
    );
    let mut reserved_names = state
        .npcs
        .iter()
        .map(|npc| npc.name.clone())
        .chain(content.npcs.iter().map(|npc| npc.name.clone()))
        .collect::<HashSet<_>>();
    for (faction_id, _) in &generated_factions {
        if state
            .npcs
            .iter()
            .any(|npc| npc.faction_id == Some(*faction_id))
        {
            continue;
        }
        let Some(faction_name) = state
            .factions
            .iter()
            .find(|faction| faction.id == *faction_id)
            .map(|faction| faction.name.clone())
        else {
            continue;
        };
        add_faction_representative(
            state,
            &mut reserved_names,
            *faction_id,
            faction_name,
            location_id,
        );
        generated_npcs += 1;
    }

    (generated_factions.len(), generated_npcs)
}

const FRONTIER_REGION_NAME_CHANNEL: u64 = 0x4652_4F4E_5452_0001;
const FRONTIER_LOCATION_NAME_CHANNEL: u64 = 0x4652_4F4E_544C_0001;
const NPC_NAME_CHANNEL: u64 = 0x4E50_435F_4E41_4D45;
const REGION_EPITHET_CHANNEL: u64 = 0x5245_4749_4F4E_4550;
const LOCATION_EPITHET_CHANNEL: u64 = 0x4C4F_4341_5445_4550;

fn frontier_region_name(
    region: &RegionCharacteristics,
    coordinate: crate::geography::RegionCoordinate,
    world_seed: u64,
) -> String {
    let key = format!(
        "region.{}.{}.{}",
        coordinate.x, coordinate.y, coordinate.stratum
    );
    let epithet_seed = crate::procedural_characteristics::stable_key_seed(
        world_seed,
        &key,
        REGION_EPITHET_CHANNEL,
    );
    let base = match region.theme {
        RegionTheme::Frontier => "Greyward March",
        RegionTheme::Woodland => "Blackroot Reach",
        RegionTheme::Highlands => "Stonevein Heights",
        RegionTheme::Marsh => "Fenward Mire",
        RegionTheme::Wastes => "Ashen Expanse",
        RegionTheme::Coast => "Saltmere Coast",
    };
    let adjective = NAME_ADJECTIVES[epithet_seed as usize % NAME_ADJECTIVES.len()];
    let noun = NAME_NOUNS[(epithet_seed >> 32) as usize % NAME_NOUNS.len()];
    format!("{base} of the {adjective} {noun}")
}

fn rename_generated_locations(
    world: &mut World,
    characteristics: &crate::procedural_characteristics::WorldCharacteristics,
    content: &CampaignContent,
) -> HashSet<EntityId> {
    let authored_names = content
        .world
        .locations
        .iter()
        .map(|location| location.name.as_str())
        .collect::<HashSet<_>>();
    let used_names = world
        .locations
        .iter()
        .map(|location| location.name.clone())
        .collect::<HashSet<_>>();
    let seed = world
        .geography_seed
        .or_else(|| world.generation.as_ref().map(|generation| generation.seed))
        .unwrap_or(world.id);

    let mut generated_ids = HashSet::new();
    let mut reserved = used_names;
    for location in world.locations.iter_mut() {
        if !location.name.starts_with("Generated Site ")
            || authored_names.contains(location.name.as_str())
        {
            continue;
        }
        let Some(location_characteristics) = characteristics
            .locations
            .iter()
            .find(|entry| entry.location_id == location.id)
        else {
            continue;
        };
        let Some(region) =
            characteristics.region_characteristics(location_characteristics.region_id)
        else {
            continue;
        };
        let base = location_base_name(location_characteristics.kind, region.theme, region.climate);
        let fallback_key = format!("location.runtime.{}", location.id);
        let stable_key = world
            .location_geography
            .iter()
            .find(|record| record.location_id == location.id)
            .map(|record| record.stable_key.as_str())
            .unwrap_or(fallback_key.as_str());
        let name_seed = crate::procedural_characteristics::stable_key_seed(
            seed,
            stable_key,
            FRONTIER_LOCATION_NAME_CHANNEL,
        );
        let term = term_for(
            location_characteristics.kind,
            name_seed as usize % term_pool_len(location_characteristics.kind),
        );
        let epithet_seed = crate::procedural_characteristics::stable_key_seed(
            seed,
            stable_key,
            LOCATION_EPITHET_CHANNEL,
        );
        let adjective = NAME_ADJECTIVES[epithet_seed as usize % NAME_ADJECTIVES.len()];
        let noun = NAME_NOUNS[(epithet_seed >> 32) as usize % NAME_NOUNS.len()];
        let base_candidate = format!("{base} {term} of the {adjective} {noun}");
        let mut suffix = name_seed as u16;
        let mut candidate = base_candidate.clone();
        while reserved.contains(&candidate) || authored_names.contains(candidate.as_str()) {
            candidate = format!("{base_candidate} {:04X}", suffix);
            suffix = suffix.wrapping_add(1);
        }
        location.name = candidate.clone();
        if location.description == "An unexplored place shaped by the world seed." {
            location.description =
                generated_location_description(location_characteristics, region, &candidate);
        }
        reserved.insert(candidate);
        generated_ids.insert(location.id);
    }
    generated_ids
}

fn generate_factions(
    world: &mut World,
    factions: &mut Vec<Faction>,
    characteristics: &crate::procedural_characteristics::WorldCharacteristics,
    content: &CampaignContent,
) -> Vec<(EntityId, EntityId)> {
    let existing = factions
        .iter()
        .map(|faction| faction.name.clone())
        .chain(content.factions.iter().map(|faction| faction.name.clone()))
        .collect::<HashSet<_>>();
    let mut reserved = existing;
    let mut added = Vec::new();

    for region in &characteristics.regions {
        let should_generate = region.population >= 200 || region.prosperity >= 45;
        if !should_generate {
            continue;
        }
        let Some(world_region) = world
            .regions
            .iter()
            .find(|candidate| candidate.id == region.region_id)
        else {
            continue;
        };
        let base = faction_base_name(
            region.theme,
            region.climate,
            region.resources.first().map(String::as_str),
        );
        let name = format!("{} of {}", base, world_region.name);
        if reserved.contains(&name) {
            continue;
        }
        let id = world.allocate_id();
        let mut faction = Faction::new(id, name.clone());
        faction.memory.push(format!(
            "A generated faction shaped by a {} {} region with {} prosperity and {} danger.",
            climate_label(region.climate),
            theme_label(region.theme),
            region.prosperity,
            region.danger
        ));
        factions.push(faction);
        reserved.insert(name);
        added.push((id, region.region_id));
    }
    added
}

fn generate_npcs(
    world: &mut World,
    factions: &[Faction],
    npcs: &mut Vec<Npc>,
    characteristics: &crate::procedural_characteristics::WorldCharacteristics,
    generated_location_ids: &HashSet<EntityId>,
    content: &CampaignContent,
) -> usize {
    let authored_names = content
        .npcs
        .iter()
        .map(|npc| npc.name.clone())
        .collect::<HashSet<_>>();
    let mut reserved = npcs
        .iter()
        .map(|npc| npc.name.clone())
        .chain(authored_names.iter().cloned())
        .collect::<HashSet<_>>();
    let seed = world
        .geography_seed
        .or_else(|| world.generation.as_ref().map(|generation| generation.seed))
        .unwrap_or(world.id);
    let mut generated = 0;

    for location in &characteristics.locations {
        if !generated_location_ids.contains(&location.location_id) || location.population == 0 {
            continue;
        }
        let npc_count = npc_count_for(location);
        let faction_id = factions
            .iter()
            .find(|faction| faction_location_context(faction, world, location.region_id))
            .map(|faction| faction.id);
        if faction_id.is_none()
            && !matches!(
                location.kind,
                LocationKind::Settlement
                    | LocationKind::Crossroads
                    | LocationKind::Mine
                    | LocationKind::Shrine
            )
        {
            continue;
        }
        for slot in 0..npc_count {
            let fallback_key = format!("location.runtime.{}", location.location_id);
            let stable_key = world
                .location_geography
                .iter()
                .find(|record| record.location_id == location.location_id)
                .map(|record| record.stable_key.as_str())
                .unwrap_or(fallback_key.as_str());
            let location_seed = crate::procedural_characteristics::stable_key_seed(
                seed,
                stable_key,
                NPC_NAME_CHANNEL,
            );
            let index = location_seed.wrapping_add((slot as u64).wrapping_mul(31)) as usize;
            let given = GIVEN_NAMES[index % GIVEN_NAMES.len()];
            let family = FAMILY_NAMES[(index / GIVEN_NAMES.len()) % FAMILY_NAMES.len()];
            let mut name = format!("{given} {family}");
            let mut suffix = 2;
            while reserved.contains(&name) {
                name = format!("{given} {family} {suffix}");
                suffix += 1;
            }
            let title = npc_title(location.kind, slot);
            let id = world.allocate_id();
            let mut npc = Npc::new(id, name.clone(), title, location.location_id, faction_id);
            npc.memory.push(format!(
                "Lives in a {} shaped by {} conditions and local resources.",
                location_kind_label(location.kind),
                location_tags(location)
            ));
            npcs.push(npc);
            reserved.insert(name);
            generated += 1;
        }
    }
    generated
}

fn ensure_generated_faction_representatives(
    state: &mut GameState,
    content: &CampaignContent,
    newly_generated_factions: &[(EntityId, EntityId)],
) -> usize {
    let mut added = 0;
    let mut reserved = state
        .npcs
        .iter()
        .map(|npc| npc.name.clone())
        .chain(content.npcs.iter().map(|npc| npc.name.clone()))
        .collect::<HashSet<_>>();

    for &(faction_id, region_id) in newly_generated_factions {
        let already_has_member = state
            .npcs
            .iter()
            .any(|npc| npc.faction_id == Some(faction_id));
        if already_has_member {
            continue;
        }
        let Some(location_id) = state
            .world
            .locations
            .iter()
            .find(|location| location.region_id == region_id)
            .map(|location| location.id)
        else {
            continue;
        };
        let Some(faction_name) = state
            .factions
            .iter()
            .find(|faction| faction.id == faction_id)
            .map(|faction| faction.name.clone())
        else {
            continue;
        };
        add_faction_representative(state, &mut reserved, faction_id, faction_name, location_id);
        added += 1;
    }

    let existing_generated_factions = state
        .factions
        .iter()
        .filter(|faction| {
            faction
                .memory
                .iter()
                .any(|entry| entry.starts_with("A generated faction shaped by"))
                && !newly_generated_factions
                    .iter()
                    .any(|(faction_id, _)| *faction_id == faction.id)
        })
        .map(|faction| (faction.id, faction.name.clone()))
        .collect::<Vec<_>>();

    for (faction_id, faction_name) in existing_generated_factions {
        if state
            .npcs
            .iter()
            .any(|npc| npc.faction_id == Some(faction_id))
        {
            continue;
        }
        let Some(region_id) = state
            .world
            .regions
            .iter()
            .find(|region| faction_name.ends_with(&format!("of {}", region.name)))
            .map(|region| region.id)
        else {
            continue;
        };
        let Some(location_id) = state
            .world
            .locations
            .iter()
            .find(|location| location.region_id == region_id)
            .map(|location| location.id)
        else {
            continue;
        };
        add_faction_representative(state, &mut reserved, faction_id, faction_name, location_id);
        added += 1;
    }

    added
}

fn add_faction_representative(
    state: &mut GameState,
    reserved: &mut HashSet<String>,
    faction_id: EntityId,
    faction_name: String,
    location_id: EntityId,
) {
    let mut name = format!("Envoy of {faction_name}");
    let mut suffix = 2;
    while reserved.contains(&name) {
        name = format!("Envoy of {faction_name} {suffix}");
        suffix += 1;
    }
    let id = state.world.allocate_id();
    let mut npc = Npc::new(
        id,
        name.clone(),
        "Faction Representative",
        location_id,
        Some(faction_id),
    );
    npc.memory.push(format!(
        "Represents {faction_name} and speaks for its interests in the region."
    ));
    state.npcs.push(npc);
    reserved.insert(name);
}

fn faction_location_context(faction: &Faction, world: &World, region_id: EntityId) -> bool {
    world
        .regions
        .iter()
        .find(|region| region.id == region_id)
        .map(|region| faction.name.contains(&region.name))
        .unwrap_or(false)
}

fn npc_count_for(location: &LocationCharacteristics) -> usize {
    match location.kind {
        LocationKind::Settlement => {
            if location.population >= 120 {
                3
            } else {
                2
            }
        }
        LocationKind::Crossroads | LocationKind::Mine => 1,
        LocationKind::Shrine => usize::from(location.population >= 5),
        LocationKind::Ruin | LocationKind::Wilderness => usize::from(location.population >= 5),
    }
}

fn npc_title(kind: LocationKind, slot: usize) -> String {
    match kind {
        LocationKind::Settlement => ["Steward", "Trader", "Guard"][slot % 3].to_string(),
        LocationKind::Crossroads => "Waykeeper".to_string(),
        LocationKind::Mine => "Prospector".to_string(),
        LocationKind::Shrine => "Caretaker".to_string(),
        LocationKind::Ruin => "Scavenger".to_string(),
        LocationKind::Wilderness => "Wanderer".to_string(),
    }
}

fn location_base_name(kind: LocationKind, theme: RegionTheme, climate: Climate) -> String {
    match kind {
        LocationKind::Settlement => settlement_prefix(theme, climate).to_string(),
        LocationKind::Ruin => ruin_prefix(theme).to_string(),
        LocationKind::Wilderness => wilderness_prefix(theme).to_string(),
        LocationKind::Mine => mine_prefix(theme).to_string(),
        LocationKind::Shrine => shrine_prefix(theme).to_string(),
        LocationKind::Crossroads => crossroads_prefix(theme).to_string(),
    }
}

fn settlement_prefix(theme: RegionTheme, climate: Climate) -> &'static str {
    match (theme, climate) {
        (RegionTheme::Coast, _) => "Salt",
        (RegionTheme::Marsh, _) => "Fen",
        (RegionTheme::Highlands, _) => "Stone",
        (RegionTheme::Woodland, _) => "Green",
        (RegionTheme::Wastes, _) => "Ash",
        (RegionTheme::Frontier, Climate::Cold) => "Frost",
        _ => "Ember",
    }
}

fn ruin_prefix(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Coast => "Tide",
        RegionTheme::Marsh => "Drowned",
        RegionTheme::Highlands => "Broken",
        RegionTheme::Woodland => "Overgrown",
        RegionTheme::Wastes => "Ashen",
        RegionTheme::Frontier => "Fallen",
    }
}

fn wilderness_prefix(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Coast => "Salt",
        RegionTheme::Marsh => "Sinking",
        RegionTheme::Highlands => "High",
        RegionTheme::Woodland => "Blackroot",
        RegionTheme::Wastes => "Grey",
        RegionTheme::Frontier => "Lonely",
    }
}

fn mine_prefix(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Highlands => "Iron",
        RegionTheme::Wastes => "Cinder",
        _ => "Old",
    }
}

fn shrine_prefix(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Woodland => "Green",
        RegionTheme::Marsh => "Fen",
        RegionTheme::Coast => "Tide",
        _ => "Ash",
    }
}

fn crossroads_prefix(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Coast => "Saltroad",
        RegionTheme::Highlands => "Highroad",
        RegionTheme::Woodland => "Greenway",
        RegionTheme::Marsh => "Fenway",
        RegionTheme::Wastes => "Cinderway",
        RegionTheme::Frontier => "Oldroad",
    }
}

fn term_pool_len(kind: LocationKind) -> usize {
    match kind {
        LocationKind::Settlement => SETTLEMENT_TERMS.len(),
        LocationKind::Ruin => RUIN_TERMS.len(),
        LocationKind::Wilderness => WILDERNESS_TERMS.len(),
        LocationKind::Mine => MINE_TERMS.len(),
        LocationKind::Shrine => SHRINE_TERMS.len(),
        LocationKind::Crossroads => CROSSROADS_TERMS.len(),
    }
}

fn term_for(kind: LocationKind, index: usize) -> &'static str {
    let terms = match kind {
        LocationKind::Settlement => SETTLEMENT_TERMS,
        LocationKind::Ruin => RUIN_TERMS,
        LocationKind::Wilderness => WILDERNESS_TERMS,
        LocationKind::Mine => MINE_TERMS,
        LocationKind::Shrine => SHRINE_TERMS,
        LocationKind::Crossroads => CROSSROADS_TERMS,
    };
    terms[index % terms.len()]
}

fn faction_base_name(theme: RegionTheme, climate: Climate, resource: Option<&str>) -> &'static str {
    match (theme, climate, resource) {
        (RegionTheme::Coast, _, Some("fish")) => "Fisherfolk League",
        (RegionTheme::Highlands, _, Some("ore")) => "Stonebound Company",
        (RegionTheme::Woodland, _, Some("timber")) => "Greenwood Circle",
        (RegionTheme::Marsh, _, _) => "Fen Covenant",
        (RegionTheme::Wastes, _, _) => "Ashen Remnant",
        (RegionTheme::Frontier, Climate::Cold, _) => "Frost Marchers",
        (RegionTheme::Frontier, _, _) => "March Wardens",
        _ => "Roadward Compact",
    }
}

fn generated_location_description(
    location: &LocationCharacteristics,
    region: &RegionCharacteristics,
    name: &str,
) -> String {
    format!(
        "{name} lies in the {} {}. It is a {} place with {} local population; the surrounding region is known for {}.",
        climate_label(region.climate),
        theme_label(region.theme),
        location_kind_label(location.kind),
        location.population,
        location.resources.join(", ")
    )
}

fn location_tags(location: &LocationCharacteristics) -> String {
    if location.tags.is_empty() {
        "quiet local character".to_string()
    } else {
        location.tags.join(", ")
    }
}

fn location_kind_label(kind: LocationKind) -> &'static str {
    match kind {
        LocationKind::Settlement => "settled",
        LocationKind::Ruin => "ruined",
        LocationKind::Wilderness => "wild",
        LocationKind::Mine => "industrial",
        LocationKind::Shrine => "sacred",
        LocationKind::Crossroads => "transitional",
    }
}

fn theme_label(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Frontier => "frontier",
        RegionTheme::Woodland => "woodland",
        RegionTheme::Highlands => "highland",
        RegionTheme::Marsh => "marsh",
        RegionTheme::Wastes => "waste",
        RegionTheme::Coast => "coastal",
    }
}

fn climate_label(climate: Climate) -> &'static str {
    match climate {
        Climate::Cold => "cold",
        Climate::Temperate => "temperate",
        Climate::Arid => "arid",
        Climate::Wet => "wet",
    }
}

trait WorldCharacteristicsExt {
    fn region_characteristics(&self, region_id: EntityId) -> Option<&RegionCharacteristics>;
}

impl WorldCharacteristicsExt for crate::procedural_characteristics::WorldCharacteristics {
    fn region_characteristics(&self, region_id: EntityId) -> Option<&RegionCharacteristics> {
        self.regions
            .iter()
            .find(|region| region.region_id == region_id)
    }
}

#[cfg(test)]
#[path = "../tests/unit/procedural_entities.rs"]
mod tests;
