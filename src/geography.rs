//! Renderer-independent macro-geography coordinates and deterministic sampling keys.
//!
//! A region partition is a fixed 256 × 256 set of 32-metre surface sample cells.
//! Global sample coordinates are signed so expansion works in every direction
//! from the world origin. Vertical strata keep underground geography addressable
//! without assigning them a physical depth. Terrain, mountains, coast,
//! climate, watershed, river, depression, waterbody, and hydrology submodules build
//! deterministic surface and underground geography fields on this contract.

use serde::{Deserialize, Serialize};

use crate::spatial_chunks::GlobalSpatialPosition;

pub mod cave_elevation;
pub mod caves;
pub mod climate;
pub mod coast;
pub mod depressions;
pub mod frontier;
pub mod geology;
pub mod hydrology;
pub mod local_surface;
pub mod locations;
pub mod mountains;
pub mod river_geometry;
pub mod rivers;
pub mod routes;
pub mod terrain;
pub mod underground;
pub mod vertical;
pub mod waterbodies;
pub mod watershed;

/// Number of macro-geography samples along each side of a region partition.
pub const REGION_SAMPLE_RESOLUTION: u16 = 256;

/// Horizontal spacing represented by one macro-geography sample cell.
pub const MACRO_SAMPLE_SPACING_MM: i64 = 32_000;

/// Physical width and depth of one 256 × 256 macro-geography region partition.
pub const REGION_SPAN_MM: i64 = REGION_SAMPLE_RESOLUTION as i64 * MACRO_SAMPLE_SPACING_MM;

/// Version of the independent macro-geography-to-metric coordinate mapping.
pub const MACRO_SPATIAL_SCALE_VERSION: u32 = 1;

/// Version of the normalized surface-elevation-to-physical-height mapping.
pub const SURFACE_ELEVATION_SCALE_VERSION: u32 = 1;

/// Physical height represented by normalized surface elevation +1.0.
pub const SURFACE_ELEVATION_MAX_MM: i64 = 5_000_000;

/// Version of the deterministic macro-geography coordinate/sampling contract.
pub const GEOGRAPHY_RULESET_VERSION: u32 = 2;

/// A signed coordinate identifying one region-sized chunk and vertical stratum.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct RegionCoordinate {
    pub x: i64,
    pub y: i64,
    /// Zero is the surface; negative values identify underground strata.
    pub stratum: i32,
}

impl RegionCoordinate {
    pub const ORIGIN: Self = Self {
        x: 0,
        y: 0,
        stratum: 0,
    };

    /// Construct a coordinate on the surface stratum.
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y, stratum: 0 }
    }

    /// Construct a coordinate on an explicit vertical geography stratum.
    pub const fn in_stratum(x: i64, y: i64, stratum: i32) -> Self {
        Self { x, y, stratum }
    }

    /// Return the lower horizontal corner of this surface macro-geography partition.
    ///
    /// A partition spans 256 × 32 metres on X/Z. Underground strata have no
    /// calibrated physical depth, so this conversion is surface-only.
    pub fn surface_origin(self) -> Option<GlobalSpatialPosition> {
        if self.stratum != 0 {
            return None;
        }

        Some(GlobalSpatialPosition {
            x_mm: i64::try_from(i128::from(self.x) * i128::from(REGION_SPAN_MM)).ok()?,
            y_mm: 0,
            z_mm: i64::try_from(i128::from(self.y) * i128::from(REGION_SPAN_MM)).ok()?,
        })
    }

    /// Convert a region-local sample position into the global sample lattice.
    ///
    /// Returns no coordinate for local positions outside the 256 × 256 chunk
    /// or when the global coordinate would overflow the signed coordinate type.
    pub fn global_sample(self, local_x: u16, local_y: u16) -> Option<MacroCoordinate> {
        if local_x >= REGION_SAMPLE_RESOLUTION || local_y >= REGION_SAMPLE_RESOLUTION {
            return None;
        }

        let resolution = i64::from(REGION_SAMPLE_RESOLUTION);
        Some(MacroCoordinate {
            x: self
                .x
                .checked_mul(resolution)?
                .checked_add(i64::from(local_x))?,
            y: self
                .y
                .checked_mul(resolution)?
                .checked_add(i64::from(local_y))?,
            stratum: self.stratum,
        })
    }
}

/// A signed coordinate in the shared global macro-geography sample lattice.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct MacroCoordinate {
    pub x: i64,
    pub y: i64,
    /// Vertical geography layer, matching the owning region's stratum.
    pub stratum: i32,
}

impl MacroCoordinate {
    pub const ORIGIN: Self = Self {
        x: 0,
        y: 0,
        stratum: 0,
    };

    /// Construct a coordinate on the surface stratum.
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y, stratum: 0 }
    }

    /// Construct a coordinate on an explicit vertical geography stratum.
    pub const fn in_stratum(x: i64, y: i64, stratum: i32) -> Self {
        Self { x, y, stratum }
    }

    /// Return this sample centre with physical height derived from normalized
    /// Q16 surface elevation. Negative ocean values and underground strata have no result.
    pub fn surface_position_at_elevation(
        self,
        elevation_q16: i32,
    ) -> Option<GlobalSpatialPosition> {
        let mut position = self.surface_reference_position()?;
        position.y_mm = terrain::surface_height_above_sea_level_mm(elevation_q16)?;
        Some(position)
    }

    /// Return the centre of this surface sample's 32-metre cell at the
    /// horizontal reference plane (Y = 0).
    ///
    /// The macro sample coordinate maps X to global X and macro Y to global Z.
    /// Use `surface_position_at_elevation` when a calibrated surface height is available.
    /// Underground strata are layer identifiers, not metre-based depth values.
    pub fn surface_reference_position(self) -> Option<GlobalSpatialPosition> {
        if self.stratum != 0 {
            return None;
        }

        let half_cell = i128::from(MACRO_SAMPLE_SPACING_MM / 2);
        Some(GlobalSpatialPosition {
            x_mm: i64::try_from(
                i128::from(self.x) * i128::from(MACRO_SAMPLE_SPACING_MM) + half_cell,
            )
            .ok()?,
            y_mm: 0,
            z_mm: i64::try_from(
                i128::from(self.y) * i128::from(MACRO_SAMPLE_SPACING_MM) + half_cell,
            )
            .ok()?,
        })
    }

    /// Resolve this global sample into its owning region chunk and local index.
    ///
    /// Euclidean division is intentional: negative coordinates map to negative
    /// region chunks with non-negative local sample indices.
    pub fn region_and_local(self) -> (RegionCoordinate, u16, u16) {
        let resolution = i64::from(REGION_SAMPLE_RESOLUTION);
        let region = RegionCoordinate {
            x: self.x.div_euclid(resolution),
            y: self.y.div_euclid(resolution),
            stratum: self.stratum,
        };
        let local_x = self.x.rem_euclid(resolution) as u16;
        let local_y = self.y.rem_euclid(resolution) as u16;
        (region, local_x, local_y)
    }
}

/// Exact horizontal macro-cell address for one global surface position.
///
/// The integer sample coordinate identifies the 32 × 32 metre cell containing
/// the position. Offsets are measured from that cell's lower X/Z corner and
/// always lie in [0, MACRO_SAMPLE_SPACING_MM). The original physical height is
/// retained but is not used to select the macro cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MacroSpatialAddress {
    pub sample: MacroCoordinate,
    pub offset_x_mm: u16,
    pub offset_z_mm: u16,
    pub height_mm: i64,
}

impl MacroSpatialAddress {
    /// Address a global position on the surface macro-geography grid.
    ///
    /// Euclidean division gives consistent cells and non-negative offsets for
    /// negative positions. Vertical height is preserved independently.
    pub fn from_surface_position(position: GlobalSpatialPosition) -> Self {
        Self {
            sample: MacroCoordinate::new(
                position.x_mm.div_euclid(MACRO_SAMPLE_SPACING_MM),
                position.z_mm.div_euclid(MACRO_SAMPLE_SPACING_MM),
            ),
            offset_x_mm: position.x_mm.rem_euclid(MACRO_SAMPLE_SPACING_MM) as u16,
            offset_z_mm: position.z_mm.rem_euclid(MACRO_SAMPLE_SPACING_MM) as u16,
            height_mm: position.y_mm,
        }
    }

    /// Reconstruct the exact global position, rejecting malformed offsets or
    /// an underground sample coordinate with no established physical depth.
    pub fn global_position(self) -> Option<GlobalSpatialPosition> {
        if self.sample.stratum != 0
            || i64::from(self.offset_x_mm) >= MACRO_SAMPLE_SPACING_MM
            || i64::from(self.offset_z_mm) >= MACRO_SAMPLE_SPACING_MM
        {
            return None;
        }

        Some(GlobalSpatialPosition {
            x_mm: i64::try_from(
                i128::from(self.sample.x) * i128::from(MACRO_SAMPLE_SPACING_MM)
                    + i128::from(self.offset_x_mm),
            )
            .ok()?,
            y_mm: self.height_mm,
            z_mm: i64::try_from(
                i128::from(self.sample.y) * i128::from(MACRO_SAMPLE_SPACING_MM)
                    + i128::from(self.offset_z_mm),
            )
            .ok()?,
        })
    }
}

/// Derive a stable, order-independent seed for a macro-geography sample.
///
/// The seed depends only on the world seed, geography ruleset version, and
/// signed global sample coordinate including stratum. It does not depend on
/// generation order, runtime entity IDs, or mutable display names. This is a
/// deterministic non-cryptographic mixer, not a security primitive.
pub fn coordinate_seed(world_seed: u64, ruleset_version: u32, coordinate: MacroCoordinate) -> u64 {
    let mut value = mix64(world_seed ^ 0x6D61_6372_6F5F_6765);
    value = mix64(value ^ u64::from(ruleset_version).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    value = mix64(value ^ (coordinate.x as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    value = mix64(value ^ (coordinate.y as u64).wrapping_mul(0x94D0_49BB_1331_11EB));
    mix64(value ^ (coordinate.stratum as u32 as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93))
}

fn mix64(value: u64) -> u64 {
    let mut value = value;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
#[path = "../tests/unit/geography.rs"]
mod tests;
