//! Versioned physical elevations for deterministic underground geography.
//!
//! Vertical strata identify topology only. This model independently assigns
//! physical depth to each underground layer; it deliberately does not use the
//! 16-metre spatial chunk edge as a cave-floor interval.

use super::{coordinate_seed, terrain, MacroCoordinate, MACRO_SAMPLE_SPACING_MM};
use crate::spatial_chunks::GlobalSpatialPosition;

/// Version of the deterministic cave-depth model.
pub const CAVE_ELEVATION_MODEL_VERSION: u32 = 1;

/// Minimum vertical separation between adjacent cave levels (12 metres).
pub const MIN_CAVE_LAYER_DEPTH_MM: i64 = 12_000;

/// Maximum vertical separation between adjacent cave levels (48 metres).
pub const MAX_CAVE_LAYER_DEPTH_MM: i64 = 48_000;

/// Maximum supported underground stratum depth. This bounds deterministic
/// evaluation time and prevents malformed saves from requesting billions of layers.
pub const MAX_CAVE_STRATUM_DEPTH: u32 = 1_024;

/// Whether this build can evaluate a persisted cave-elevation model version.
pub const fn supports_model_version(version: u32) -> bool {
    version == CAVE_ELEVATION_MODEL_VERSION
}

/// Return the deterministic physical depth of one cave layer below its upper
/// boundary. The value varies by horizontal coordinate and layer identity.
pub fn layer_depth_mm(
    world_seed: u64,
    ruleset_version: u32,
    x: i64,
    y: i64,
    lower_stratum: i32,
) -> Option<i64> {
    layer_depth_mm_with_version(
        world_seed,
        ruleset_version,
        CAVE_ELEVATION_MODEL_VERSION,
        x,
        y,
        lower_stratum,
    )
}

/// Version-explicit form used by persisted worlds.
pub fn layer_depth_mm_with_version(
    world_seed: u64,
    ruleset_version: u32,
    model_version: u32,
    x: i64,
    y: i64,
    lower_stratum: i32,
) -> Option<i64> {
    if !supports_model_version(model_version) || lower_stratum >= 0 || lower_stratum == i32::MIN {
        return None;
    }
    let layer = lower_stratum.unsigned_abs();
    if layer > MAX_CAVE_STRATUM_DEPTH {
        return None;
    }

    let coordinate = MacroCoordinate::in_stratum(x, y, lower_stratum);
    let seed = coordinate_seed(
        world_seed,
        ruleset_version ^ model_version.rotate_left(11),
        coordinate,
    );
    let span = (MAX_CAVE_LAYER_DEPTH_MM - MIN_CAVE_LAYER_DEPTH_MM) as u64 + 1;
    Some(MIN_CAVE_LAYER_DEPTH_MM + (seed % span) as i64)
}

/// Return the cumulative depth below the generated surface for one cave stratum.
pub fn depth_below_surface_mm(
    world_seed: u64,
    ruleset_version: u32,
    coordinate: MacroCoordinate,
) -> Option<i64> {
    depth_below_surface_mm_with_version(
        world_seed,
        ruleset_version,
        CAVE_ELEVATION_MODEL_VERSION,
        coordinate,
    )
}

/// Version-explicit form used by persisted worlds.
pub fn depth_below_surface_mm_with_version(
    world_seed: u64,
    ruleset_version: u32,
    model_version: u32,
    coordinate: MacroCoordinate,
) -> Option<i64> {
    if !supports_model_version(model_version)
        || coordinate.stratum > 0
        || coordinate.stratum == i32::MIN
    {
        return None;
    }
    if coordinate.stratum == 0 {
        return Some(0);
    }

    let mut depth_mm = 0_i64;
    for layer in 1..=coordinate.stratum.unsigned_abs() {
        let lower_stratum = -(i32::try_from(layer).ok()?);
        depth_mm = depth_mm.checked_add(layer_depth_mm_with_version(
            world_seed,
            ruleset_version,
            model_version,
            coordinate.x,
            coordinate.y,
            lower_stratum,
        )?)?;
    }
    Some(depth_mm)
}

/// Resolve a surface or underground macro coordinate to an absolute physical
/// position. X/Z identify the macro-cell centre; Y is the generated surface
/// elevation minus the versioned cumulative cave depth.
pub fn position_for_macro_coordinate(
    world_seed: u64,
    ruleset_version: u32,
    coordinate: MacroCoordinate,
) -> Option<GlobalSpatialPosition> {
    position_for_macro_coordinate_with_version(
        world_seed,
        ruleset_version,
        CAVE_ELEVATION_MODEL_VERSION,
        coordinate,
    )
}

/// Version-explicit form used by persisted worlds.
pub fn position_for_macro_coordinate_with_version(
    world_seed: u64,
    ruleset_version: u32,
    model_version: u32,
    coordinate: MacroCoordinate,
) -> Option<GlobalSpatialPosition> {
    let surface = terrain::sample_surface(
        world_seed,
        ruleset_version,
        MacroCoordinate::new(coordinate.x, coordinate.y),
    )?;
    let surface_y_mm = terrain::surface_height_above_sea_level_mm(surface.elevation_q16())?;
    let depth_mm = depth_below_surface_mm_with_version(
        world_seed,
        ruleset_version,
        model_version,
        coordinate,
    )?;

    let half_cell = MACRO_SAMPLE_SPACING_MM / 2;
    Some(GlobalSpatialPosition {
        x_mm: coordinate
            .x
            .checked_mul(MACRO_SAMPLE_SPACING_MM)?
            .checked_add(half_cell)?,
        y_mm: surface_y_mm.checked_sub(depth_mm)?,
        z_mm: coordinate
            .y
            .checked_mul(MACRO_SAMPLE_SPACING_MM)?
            .checked_add(half_cell)?,
    })
}
