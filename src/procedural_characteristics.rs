use crate::geography::{self, climate::Biome, MacroCoordinate, RegionCoordinate};
use crate::model::{EntityId, Location, Region, World};
use crate::rng::DeterministicRng;

const REGION_IDENTITY_CHANNEL: u64 = 0x5245_4749_4F4E_0001;
const REGION_THEME_CHANNEL: u64 = 0x5245_4749_4F4E_0002;
const REGION_PROSPERITY_CHANNEL: u64 = 0x5245_4749_4F4E_0003;
const REGION_DANGER_CHANNEL: u64 = 0x5245_4749_4F4E_0004;
const REGION_POPULATION_CHANNEL: u64 = 0x5245_4749_4F4E_0005;
const LOCATION_PROFILE_CHANNEL: u64 = 0x4C4F_4341_5445_0001;
const LOCATION_ROLE_CHANNEL: u64 = 0x4C4F_4341_5445_0002;
const LOCATION_POPULATION_CHANNEL: u64 = 0x4C4F_4341_5445_0003;
const REGION_SAMPLE_OFFSETS: [u16; 4] = [24, 88, 152, 216];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionTheme {
    Frontier,
    Woodland,
    Highlands,
    Marsh,
    Wastes,
    Coast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Climate {
    Cold,
    Temperate,
    Arid,
    Wet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationKind {
    Settlement,
    Ruin,
    Wilderness,
    Mine,
    Shrine,
    Crossroads,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionCharacteristics {
    pub region_id: EntityId,
    pub theme: RegionTheme,
    pub climate: Climate,
    pub prosperity: u8,
    pub danger: u8,
    pub population: u32,
    pub resources: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationCharacteristics {
    pub location_id: EntityId,
    pub region_id: EntityId,
    pub kind: LocationKind,
    pub danger: u8,
    pub population: u32,
    pub resources: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldCharacteristics {
    pub regions: Vec<RegionCharacteristics>,
    pub locations: Vec<LocationCharacteristics>,
}

/// Derive context from stable geography identities rather than runtime IDs or
/// vector positions. Each region and location receives its own deterministic streams.
pub fn generate_world_characteristics(world: &World) -> WorldCharacteristics {
    let regions = world
        .regions
        .iter()
        .map(|region| generate_region_characteristics(world, region))
        .collect::<Vec<_>>();

    let locations = world
        .locations
        .iter()
        .filter_map(|location| {
            let region = regions
                .iter()
                .find(|region| region.region_id == location.region_id)?;
            Some(generate_location_characteristics(world, location, region))
        })
        .collect::<Vec<_>>();

    WorldCharacteristics { regions, locations }
}

pub fn generate_region_characteristics_for(
    world: &World,
    region_id: EntityId,
) -> Option<RegionCharacteristics> {
    world
        .regions
        .iter()
        .find(|region| region.id == region_id)
        .map(|region| generate_region_characteristics(world, region))
}

pub fn generate_location_characteristics_for(
    world: &World,
    location_id: EntityId,
    region: &RegionCharacteristics,
) -> Option<LocationCharacteristics> {
    world
        .location_by_id(location_id)
        .map(|location| generate_location_characteristics(world, location, region))
}

/// Derive a namespaced deterministic stream from a persistent content key.
/// Separate channels keep adding one category from rerolling another.
pub(crate) fn stable_key_seed(world_seed: u64, key: &str, channel: u64) -> u64 {
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    mix64(world_seed ^ hash ^ channel)
}

fn world_seed(world: &World) -> u64 {
    world
        .geography_seed
        .or_else(|| world.generation.as_ref().map(|generation| generation.seed))
        .unwrap_or(world.id)
}

fn region_key(region: &Region) -> String {
    region
        .coordinate
        .map(|coordinate| {
            format!(
                "region.{}.{}.{}",
                coordinate.x, coordinate.y, coordinate.stratum
            )
        })
        .unwrap_or_else(|| format!("region.runtime.{}", region.id))
}

fn location_key(world: &World, location: &Location) -> String {
    world
        .location_geography
        .iter()
        .find(|record| record.location_id == location.id)
        .map(|record| record.stable_key.clone())
        .unwrap_or_else(|| format!("location.runtime.{}", location.id))
}

fn region_seed(world: &World, region: &Region) -> u64 {
    let seed = world_seed(world);
    if let Some(coordinate) = region.coordinate {
        let x = coordinate
            .x
            .checked_mul(i64::from(geography::REGION_SAMPLE_RESOLUTION))
            .and_then(|value| {
                value.checked_add(i64::from(geography::REGION_SAMPLE_RESOLUTION / 2))
            });
        let y = coordinate
            .y
            .checked_mul(i64::from(geography::REGION_SAMPLE_RESOLUTION))
            .and_then(|value| {
                value.checked_add(i64::from(geography::REGION_SAMPLE_RESOLUTION / 2))
            });
        if let (Some(x), Some(y)) = (x, y) {
            return geography::coordinate_seed(
                seed,
                world.geography_ruleset_version,
                MacroCoordinate {
                    x,
                    y,
                    stratum: coordinate.stratum,
                },
            ) ^ REGION_IDENTITY_CHANNEL;
        }
    }
    stable_key_seed(seed, &region_key(region), REGION_IDENTITY_CHANNEL)
}

fn generate_region_characteristics(world: &World, region: &Region) -> RegionCharacteristics {
    let seed = region_seed(world, region);
    let mut theme_rng = DeterministicRng::new(mix64(seed ^ REGION_THEME_CHANNEL));
    let sample = sample_region_geography(world, region.coordinate);
    let (theme, climate, mountain_ratio, land_ratio) = match sample {
        Some(sample) if sample.land_samples > 0 => (
            theme_from_samples(&sample),
            climate_from_averages(sample.average_temperature_q16, sample.average_moisture_q16),
            sample.mountain_samples,
            sample.land_samples,
        ),
        _ => {
            let theme = match theme_rng.gen_range(0..6) {
                0 => RegionTheme::Frontier,
                1 => RegionTheme::Woodland,
                2 => RegionTheme::Highlands,
                3 => RegionTheme::Marsh,
                4 => RegionTheme::Wastes,
                _ => RegionTheme::Coast,
            };
            (theme, climate_for(theme, &mut theme_rng), 0, 0)
        }
    };

    let land_bonus = if land_ratio > 0 {
        ((land_ratio.saturating_mul(8)) / (REGION_SAMPLE_OFFSETS.len() as u32).pow(2)).min(8) as u8
    } else {
        0
    };
    let mut prosperity_rng = DeterministicRng::new(mix64(seed ^ REGION_PROSPERITY_CHANNEL));
    let prosperity = base_prosperity(theme)
        .saturating_add(land_bonus)
        .saturating_add(prosperity_rng.gen_range(0..21) as u8)
        .min(100);
    let rugged_bonus = if land_ratio > 0 {
        mountain_ratio
            .saturating_mul(12)
            .checked_div(land_ratio)
            .unwrap_or_default()
            .min(12) as u8
    } else {
        0
    };
    let mut danger_rng = DeterministicRng::new(mix64(seed ^ REGION_DANGER_CHANNEL));
    let danger = base_danger(theme)
        .saturating_add(rugged_bonus)
        .saturating_add(danger_rng.gen_range(0..21) as u8)
        .min(100);
    let mut population_rng = DeterministicRng::new(mix64(seed ^ REGION_POPULATION_CHANNEL));
    let population = 80 + population_rng.gen_range(0..421) as u32 + u32::from(prosperity) * 4;
    let resources = region_resources(theme, climate);
    let tags = region_tags(theme, climate, prosperity, danger);

    RegionCharacteristics {
        region_id: region.id,
        theme,
        climate,
        prosperity,
        danger,
        population,
        resources,
        tags,
    }
}

#[derive(Default)]
struct RegionGeographySummary {
    biome_counts: [u32; 8],
    land_samples: u32,
    mountain_samples: u32,
    temperature_total: i64,
    moisture_total: u64,
    elevation_total: i64,
    average_temperature_q16: i32,
    average_moisture_q16: u32,
    average_elevation_q16: i32,
}

fn sample_region_geography(
    world: &World,
    coordinate: Option<RegionCoordinate>,
) -> Option<RegionGeographySummary> {
    let coordinate = coordinate?;
    if coordinate.stratum != 0 {
        return None;
    }
    let seed = world_seed(world);
    let mut summary = RegionGeographySummary::default();

    for local_x in REGION_SAMPLE_OFFSETS {
        for local_y in REGION_SAMPLE_OFFSETS {
            let Some(sample_coordinate) = coordinate.global_sample(local_x, local_y) else {
                continue;
            };
            let Some(climate) = geography::climate::sample_surface(
                seed,
                world.geography_ruleset_version,
                sample_coordinate,
            ) else {
                continue;
            };
            let Some(terrain) = geography::terrain::sample_surface(
                seed,
                world.geography_ruleset_version,
                sample_coordinate,
            ) else {
                continue;
            };
            if !terrain.is_land() {
                continue;
            }
            summary.land_samples += 1;
            summary.mountain_samples += if terrain.is_mountain_barrier() { 1 } else { 0 };
            summary.temperature_total += i64::from(climate.temperature_q16());
            summary.moisture_total += u64::from(climate.moisture_q16());
            summary.elevation_total += i64::from(terrain.elevation_q16());
            summary.biome_counts[biome_index(climate.biome())] += 1;
        }
    }

    if summary.land_samples == 0 {
        return Some(summary);
    }
    summary.average_temperature_q16 =
        (summary.temperature_total / i64::from(summary.land_samples)) as i32;
    summary.average_moisture_q16 =
        (summary.moisture_total / u64::from(summary.land_samples)) as u32;
    summary.average_elevation_q16 =
        (summary.elevation_total / i64::from(summary.land_samples)) as i32;
    Some(summary)
}

fn biome_index(biome: Biome) -> usize {
    match biome {
        Biome::Ocean => 0,
        Biome::Coast => 1,
        Biome::Desert => 2,
        Biome::Grassland => 3,
        Biome::TemperateForest => 4,
        Biome::Taiga => 5,
        Biome::Tundra => 6,
        Biome::Alpine => 7,
    }
}

fn theme_from_samples(sample: &RegionGeographySummary) -> RegionTheme {
    let land = sample.land_samples.max(1);
    let alpine = sample.biome_counts[biome_index(Biome::Alpine)];
    let desert = sample.biome_counts[biome_index(Biome::Desert)];
    let coast = sample.biome_counts[biome_index(Biome::Coast)];
    let forest = sample.biome_counts[biome_index(Biome::TemperateForest)]
        + sample.biome_counts[biome_index(Biome::Taiga)];

    if sample.mountain_samples.saturating_mul(3) >= land || alpine.saturating_mul(3) >= land {
        RegionTheme::Highlands
    } else if desert.saturating_mul(3) >= land {
        RegionTheme::Wastes
    } else if coast.saturating_mul(3) >= land {
        RegionTheme::Coast
    } else if forest.saturating_mul(3) >= land {
        RegionTheme::Woodland
    } else if sample.average_moisture_q16 >= 46_000 && sample.average_elevation_q16 <= 18_000 {
        RegionTheme::Marsh
    } else {
        RegionTheme::Frontier
    }
}

fn climate_from_averages(temperature_q16: i32, moisture_q16: u32) -> Climate {
    if temperature_q16 <= -10_000 {
        Climate::Cold
    } else if moisture_q16 <= 24_000 {
        Climate::Arid
    } else if moisture_q16 >= 45_000 {
        Climate::Wet
    } else {
        Climate::Temperate
    }
}

fn generate_location_characteristics(
    world: &World,
    location: &Location,
    region: &RegionCharacteristics,
) -> LocationCharacteristics {
    let key = location_key(world, location);
    let seed = stable_key_seed(world_seed(world), &key, LOCATION_PROFILE_CHANNEL);
    let mut role_rng = DeterministicRng::new(mix64(seed ^ LOCATION_ROLE_CHANNEL));
    let mut population_rng = DeterministicRng::new(mix64(seed ^ LOCATION_POPULATION_CHANNEL));
    let anchor = world
        .location_geography
        .iter()
        .find(|record| record.location_id == location.id)
        .map(|record| record.anchor);
    let local_biome = anchor.and_then(|coordinate| {
        geography::climate::sample_surface(
            world_seed(world),
            world.geography_ruleset_version,
            coordinate,
        )
        .map(|sample| sample.biome())
    });
    let route_degree = world
        .routes
        .iter()
        .filter(|route| route.location_a_id == location.id || route.location_b_id == location.id)
        .count();
    let kind = location_kind_for(
        region.theme,
        region.prosperity,
        region.danger,
        local_biome,
        route_degree,
        &mut role_rng,
    );
    let danger_modifier = match kind {
        LocationKind::Settlement => 0,
        LocationKind::Ruin => 12,
        LocationKind::Wilderness => 8,
        LocationKind::Mine => 4,
        LocationKind::Shrine => 6,
        LocationKind::Crossroads => 2,
    };
    let terrain_modifier = match local_biome {
        Some(Biome::Alpine | Biome::Desert | Biome::Tundra) => 5,
        Some(Biome::Coast | Biome::Grassland | Biome::TemperateForest) => 0,
        Some(Biome::Taiga) => 3,
        Some(Biome::Ocean) | None => 0,
    };
    let danger = region
        .danger
        .saturating_add(danger_modifier)
        .saturating_add(terrain_modifier)
        .min(100);
    let population = match kind {
        LocationKind::Settlement => {
            20 + population_rng.gen_range(0..121) as u32 + u32::from(region.prosperity)
        }
        LocationKind::Crossroads => {
            8 + (route_degree.min(4) as u32 * 8) + population_rng.gen_range(0..41) as u32
        }
        LocationKind::Mine => 8 + population_rng.gen_range(0..73) as u32,
        LocationKind::Shrine => population_rng.gen_range(0..31) as u32,
        LocationKind::Ruin | LocationKind::Wilderness => population_rng.gen_range(0..11) as u32,
    };
    let resources = location_resources(kind, &region.resources);
    let tags = location_tags(kind, danger, population);

    LocationCharacteristics {
        location_id: location.id,
        region_id: region.region_id,
        kind,
        danger,
        population,
        resources,
        tags,
    }
}

fn location_kind_for(
    theme: RegionTheme,
    prosperity: u8,
    danger: u8,
    biome: Option<Biome>,
    route_degree: usize,
    rng: &mut DeterministicRng,
) -> LocationKind {
    let mut weights = [12_u32, 12, 18, 5, 5, 8];
    match theme {
        RegionTheme::Frontier => {
            weights[0] += 5;
            weights[2] += 4;
            weights[5] += 4;
        }
        RegionTheme::Woodland => {
            weights[2] += 8;
            weights[4] += 14;
        }
        RegionTheme::Highlands => {
            weights[2] += 4;
            weights[3] += 28;
        }
        RegionTheme::Marsh => {
            weights[2] += 18;
            weights[5] += 5;
        }
        RegionTheme::Wastes => {
            weights[1] += 24;
            weights[2] += 12;
        }
        RegionTheme::Coast => {
            weights[0] += 7;
            weights[5] += 18;
        }
    }
    match biome {
        Some(Biome::Coast) => {
            weights[0] += 8;
            weights[5] += 16;
        }
        Some(Biome::Desert) => {
            weights[1] += 14;
            weights[2] += 8;
        }
        Some(Biome::Grassland) => {
            weights[0] += 10;
            weights[5] += 8;
        }
        Some(Biome::TemperateForest) => {
            weights[2] += 8;
            weights[4] += 10;
        }
        Some(Biome::Taiga) => {
            weights[2] += 12;
            weights[3] += 6;
        }
        Some(Biome::Tundra) => {
            weights[2] += 16;
            weights[3] += 4;
        }
        Some(Biome::Alpine) => {
            weights[3] += 18;
            weights[2] += 8;
        }
        Some(Biome::Ocean) | None => {}
    }
    weights[0] = weights[0].saturating_add(u32::from(prosperity) / 3);
    weights[5] = weights[5].saturating_add((route_degree.min(4) as u32) * 7);
    weights[1] = weights[1].saturating_add(u32::from(danger) / 5);
    weights[2] = weights[2].saturating_add(u32::from(danger) / 4);

    let total = weights.iter().sum::<u32>().max(1);
    let mut roll = rng.gen_range(0..total as usize) as u32;
    for (index, weight) in weights.into_iter().enumerate() {
        if roll < weight {
            return match index {
                0 => LocationKind::Settlement,
                1 => LocationKind::Ruin,
                2 => LocationKind::Wilderness,
                3 => LocationKind::Mine,
                4 => LocationKind::Shrine,
                _ => LocationKind::Crossroads,
            };
        }
        roll -= weight;
    }
    LocationKind::Wilderness
}

fn climate_for(theme: RegionTheme, rng: &mut DeterministicRng) -> Climate {
    match theme {
        RegionTheme::Highlands | RegionTheme::Wastes => {
            if rng.gen_range(0..4) == 0 {
                Climate::Arid
            } else {
                Climate::Cold
            }
        }
        RegionTheme::Marsh | RegionTheme::Coast => Climate::Wet,
        RegionTheme::Woodland | RegionTheme::Frontier => {
            if rng.gen_range(0..5) == 0 {
                Climate::Cold
            } else {
                Climate::Temperate
            }
        }
    }
}

fn base_prosperity(theme: RegionTheme) -> u8 {
    match theme {
        RegionTheme::Frontier => 35,
        RegionTheme::Woodland => 45,
        RegionTheme::Highlands => 40,
        RegionTheme::Marsh => 30,
        RegionTheme::Wastes => 15,
        RegionTheme::Coast => 55,
    }
}

fn base_danger(theme: RegionTheme) -> u8 {
    match theme {
        RegionTheme::Frontier => 45,
        RegionTheme::Woodland => 35,
        RegionTheme::Highlands => 50,
        RegionTheme::Marsh => 60,
        RegionTheme::Wastes => 70,
        RegionTheme::Coast => 30,
    }
}

fn region_resources(theme: RegionTheme, climate: Climate) -> Vec<String> {
    let mut resources = match theme {
        RegionTheme::Frontier => vec!["timber".to_string(), "game".to_string()],
        RegionTheme::Woodland => vec!["timber".to_string(), "herbs".to_string()],
        RegionTheme::Highlands => vec!["ore".to_string(), "stone".to_string()],
        RegionTheme::Marsh => vec!["reeds".to_string(), "herbs".to_string()],
        RegionTheme::Wastes => vec!["scrap".to_string(), "salt".to_string()],
        RegionTheme::Coast => vec!["fish".to_string(), "salt".to_string()],
    };
    if matches!(climate, Climate::Wet) && !resources.iter().any(|resource| resource == "water") {
        resources.push("water".to_string());
    }
    resources
}

fn location_resources(kind: LocationKind, region_resources: &[String]) -> Vec<String> {
    let mut resources = region_resources.iter().take(2).cloned().collect::<Vec<_>>();
    match kind {
        LocationKind::Mine => resources.push("ore".to_string()),
        LocationKind::Settlement => resources.push("supplies".to_string()),
        LocationKind::Shrine => resources.push("relics".to_string()),
        LocationKind::Ruin => resources.push("artifacts".to_string()),
        LocationKind::Wilderness | LocationKind::Crossroads => {}
    }
    resources.sort();
    resources.dedup();
    resources
}

fn region_tags(theme: RegionTheme, climate: Climate, prosperity: u8, danger: u8) -> Vec<String> {
    let mut tags = vec![
        theme_tag(theme).to_string(),
        climate_tag(climate).to_string(),
    ];
    if prosperity >= 65 {
        tags.push("prosperous".to_string());
    } else if prosperity <= 30 {
        tags.push("impoverished".to_string());
    }
    if danger >= 65 {
        tags.push("perilous".to_string());
    } else if danger <= 30 {
        tags.push("stable".to_string());
    }
    tags
}

fn location_tags(kind: LocationKind, danger: u8, population: u32) -> Vec<String> {
    let mut tags = vec![kind_tag(kind).to_string()];
    if danger >= 65 {
        tags.push("dangerous".to_string());
    }
    if population >= 100 {
        tags.push("populated".to_string());
    }
    tags
}

fn theme_tag(theme: RegionTheme) -> &'static str {
    match theme {
        RegionTheme::Frontier => "frontier",
        RegionTheme::Woodland => "woodland",
        RegionTheme::Highlands => "highlands",
        RegionTheme::Marsh => "marsh",
        RegionTheme::Wastes => "wastes",
        RegionTheme::Coast => "coast",
    }
}

fn climate_tag(climate: Climate) -> &'static str {
    match climate {
        Climate::Cold => "cold",
        Climate::Temperate => "temperate",
        Climate::Arid => "arid",
        Climate::Wet => "wet",
    }
}

fn kind_tag(kind: LocationKind) -> &'static str {
    match kind {
        LocationKind::Settlement => "settlement",
        LocationKind::Ruin => "ruin",
        LocationKind::Wilderness => "wilderness",
        LocationKind::Mine => "mine",
        LocationKind::Shrine => "shrine",
        LocationKind::Crossroads => "crossroads",
    }
}

fn mix64(value: u64) -> u64 {
    let mut value = value;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
#[path = "../tests/unit/procedural_characteristics.rs"]
mod tests;
