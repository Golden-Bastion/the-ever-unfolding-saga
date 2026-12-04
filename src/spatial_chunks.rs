//! Renderer-independent global spatial coordinates and technical chunk addressing.
//!
//! Spatial chunks are fixed 16-metre cubes used as generation/loading partitions.
//! They are not natural regions, named locations, maps, simulation domains, or
//! player-facing boundaries. Persistent world state remains owned by its domain
//! model and is reconstructed into runtime chunks.

use serde::{Deserialize, Serialize};

/// Canonical physical scale: one world unit is one metre.
pub const MILLIMETRES_PER_WORLD_UNIT: i64 = 1_000;

/// Edge length of a base spatial chunk, expressed in canonical world units.
pub const SPATIAL_CHUNK_EDGE_WORLD_UNITS: i64 = 16;

/// Edge length of a base spatial chunk in millimetres.
pub const SPATIAL_CHUNK_EDGE_MM: i64 = SPATIAL_CHUNK_EDGE_WORLD_UNITS * MILLIMETRES_PER_WORLD_UNIT;

/// Version of the spatial chunk addressing/layout contract.
pub const SPATIAL_CHUNK_LAYOUT_VERSION: u32 = 1;

/// Maximum per-axis local offset that can be converted to f32 world units while
/// retaining millimetre-scale resolution. Larger offsets require re-origining.
pub const MAX_F32_LOCAL_OFFSET_MM: u64 = 8_000_000;

/// A nearby origin for simulation, physics, or rendering coordinates.
///
/// Origins are runtime coordinate frames, not persistent world identities. Moving
/// the origin changes local coordinates but never changes global positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpatialOrigin {
    global_position: GlobalSpatialPosition,
}

impl SpatialOrigin {
    pub const fn new(global_position: GlobalSpatialPosition) -> Self {
        Self { global_position }
    }

    pub const fn global_position(self) -> GlobalSpatialPosition {
        self.global_position
    }

    /// Express a global position as an exact millimetre offset from this origin.
    ///
    /// Returns None when the difference cannot fit in signed 64-bit millimetres.
    pub fn to_local(self, global: GlobalSpatialPosition) -> Option<LocalSpatialPosition> {
        Some(LocalSpatialPosition {
            x_mm: global.x_mm.checked_sub(self.global_position.x_mm)?,
            y_mm: global.y_mm.checked_sub(self.global_position.y_mm)?,
            z_mm: global.z_mm.checked_sub(self.global_position.z_mm)?,
        })
    }

    /// Reconstruct the authoritative global position from an exact local offset.
    pub fn to_global(self, local: LocalSpatialPosition) -> Option<GlobalSpatialPosition> {
        Some(GlobalSpatialPosition {
            x_mm: self.global_position.x_mm.checked_add(local.x_mm)?,
            y_mm: self.global_position.y_mm.checked_add(local.y_mm)?,
            z_mm: self.global_position.z_mm.checked_add(local.z_mm)?,
        })
    }
}

/// Exact position relative to a nearby spatial origin, in millimetres.
///
/// Keep this representation for coordinate arithmetic and identity-preserving
/// rebasing. Convert to floating-point world units only at the physics/rendering
/// boundary and only while the local offset remains within the documented range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct LocalSpatialPosition {
    pub x_mm: i64,
    pub y_mm: i64,
    pub z_mm: i64,
}

impl LocalSpatialPosition {
    pub const ORIGIN: Self = Self {
        x_mm: 0,
        y_mm: 0,
        z_mm: 0,
    };

    pub const fn from_millimetres(x_mm: i64, y_mm: i64, z_mm: i64) -> Self {
        Self { x_mm, y_mm, z_mm }
    }

    /// Convert to Bevy-compatible metres while preserving at least millimetre
    /// resolution on each axis. Rebase first when any axis exceeds eight kilometres.
    pub fn to_world_units_f32(self) -> Option<[f32; 3]> {
        let within_precision_range = [
            self.x_mm.unsigned_abs(),
            self.y_mm.unsigned_abs(),
            self.z_mm.unsigned_abs(),
        ]
        .into_iter()
        .all(|offset| offset <= MAX_F32_LOCAL_OFFSET_MM);

        if !within_precision_range {
            return None;
        }

        Some([
            self.x_mm as f32 / MILLIMETRES_PER_WORLD_UNIT as f32,
            self.y_mm as f32 / MILLIMETRES_PER_WORLD_UNIT as f32,
            self.z_mm as f32 / MILLIMETRES_PER_WORLD_UNIT as f32,
        ])
    }
}

/// Authoritative global position in signed millimetres.
///
/// X and Z are the horizontal axes; Y is vertical. Integer millimetres avoid
/// precision drift in global coordinates. Convert to nearby floating-point
/// coordinates only after choosing a local origin for physics or rendering.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GlobalSpatialPosition {
    pub x_mm: i64,
    pub y_mm: i64,
    pub z_mm: i64,
}

impl GlobalSpatialPosition {
    pub const ORIGIN: Self = Self {
        x_mm: 0,
        y_mm: 0,
        z_mm: 0,
    };

    pub const fn from_millimetres(x_mm: i64, y_mm: i64, z_mm: i64) -> Self {
        Self { x_mm, y_mm, z_mm }
    }

    /// Resolve this position into a chunk coordinate and a chunk-local offset.
    pub fn chunk_address(self) -> SpatialChunkAddress {
        SpatialChunkAddress::from_world_position(self)
    }
}

/// Signed global coordinate of a spatial chunk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpatialChunkCoordinate {
    pub x: i64,
    pub y: i64,
    pub z: i64,
}

impl SpatialChunkCoordinate {
    pub const ORIGIN: Self = Self { x: 0, y: 0, z: 0 };

    /// Return the chunk containing a global position.
    pub fn from_world_position(position: GlobalSpatialPosition) -> Self {
        SpatialChunkAddress::from_world_position(position).chunk
    }

    /// Return the global position of this chunk's minimum corner.
    ///
    /// The origin may be outside the representable global-position range for a
    /// chunk containing the lowest signed coordinate; the address round-trip
    /// remains valid because its local offset is included before conversion.
    pub fn origin(self) -> Option<GlobalSpatialPosition> {
        Some(GlobalSpatialPosition {
            x_mm: checked_chunk_origin(self.x)?,
            y_mm: checked_chunk_origin(self.y)?,
            z_mm: checked_chunk_origin(self.z)?,
        })
    }

    /// Convert a chunk-local millimetre offset into a global position.
    ///
    /// Returns None if any local component lies outside the chunk's half-open bounds
    /// or if the resulting global position exceeds the signed 64-bit range.
    pub fn position_at(self, local: LocalSpatialPosition) -> Option<GlobalSpatialPosition> {
        SpatialChunkAddress {
            chunk: self,
            offset: SpatialChunkOffset {
                x_mm: u16::try_from(local.x_mm).ok()?,
                y_mm: u16::try_from(local.y_mm).ok()?,
                z_mm: u16::try_from(local.z_mm).ok()?,
            },
        }
        .world_position()
    }

    /// Return an adjacent chunk coordinate, or None on signed-coordinate overflow.
    pub fn checked_offset(self, dx: i64, dy: i64, dz: i64) -> Option<Self> {
        Some(Self {
            x: self.x.checked_add(dx)?,
            y: self.y.checked_add(dy)?,
            z: self.z.checked_add(dz)?,
        })
    }
}

/// Non-negative millimetre offset from a chunk's minimum corner.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpatialChunkOffset {
    pub x_mm: u16,
    pub y_mm: u16,
    pub z_mm: u16,
}

impl SpatialChunkOffset {
    pub fn is_within_chunk(self) -> bool {
        let edge = SPATIAL_CHUNK_EDGE_MM as u16;
        self.x_mm < edge && self.y_mm < edge && self.z_mm < edge
    }
}

/// Lossless decomposition of a global position into a chunk and local offset.
///
/// Each offset is in the half-open interval [0, SPATIAL_CHUNK_EDGE_MM). Euclidean
/// division is used on every axis so negative positions map consistently.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpatialChunkAddress {
    pub chunk: SpatialChunkCoordinate,
    pub offset: SpatialChunkOffset,
}

impl SpatialChunkAddress {
    pub fn from_world_position(position: GlobalSpatialPosition) -> Self {
        let (chunk_x, local_x) = split_axis(position.x_mm);
        let (chunk_y, local_y) = split_axis(position.y_mm);
        let (chunk_z, local_z) = split_axis(position.z_mm);

        Self {
            chunk: SpatialChunkCoordinate {
                x: chunk_x,
                y: chunk_y,
                z: chunk_z,
            },
            offset: SpatialChunkOffset {
                x_mm: local_x,
                y_mm: local_y,
                z_mm: local_z,
            },
        }
    }

    /// Reconstruct the exact global position, rejecting malformed offsets or
    /// chunk coordinates whose resulting position exceeds the global range.
    pub fn world_position(self) -> Option<GlobalSpatialPosition> {
        if !self.offset.is_within_chunk() {
            return None;
        }

        Some(GlobalSpatialPosition {
            x_mm: combine_axis(self.chunk.x, self.offset.x_mm)?,
            y_mm: combine_axis(self.chunk.y, self.offset.y_mm)?,
            z_mm: combine_axis(self.chunk.z, self.offset.z_mm)?,
        })
    }

    /// Return this address's exact chunk-local position in millimetres.
    pub const fn local_position(self) -> LocalSpatialPosition {
        LocalSpatialPosition {
            x_mm: self.offset.x_mm as i64,
            y_mm: self.offset.y_mm as i64,
            z_mm: self.offset.z_mm as i64,
        }
    }
}

fn split_axis(position_mm: i64) -> (i64, u16) {
    let edge = SPATIAL_CHUNK_EDGE_MM;
    (
        position_mm.div_euclid(edge),
        position_mm.rem_euclid(edge) as u16,
    )
}

fn checked_chunk_origin(chunk: i64) -> Option<i64> {
    i64::try_from(i128::from(chunk) * i128::from(SPATIAL_CHUNK_EDGE_MM)).ok()
}

fn combine_axis(chunk: i64, offset_mm: u16) -> Option<i64> {
    let position = i128::from(chunk) * i128::from(SPATIAL_CHUNK_EDGE_MM) + i128::from(offset_mm);
    i64::try_from(position).ok()
}


#[cfg(test)]
#[path = "../tests/unit/spatial_chunks.rs"]
mod tests;
