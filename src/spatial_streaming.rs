//! Renderer-neutral surface chunk geometry and bounded 3D chunk selection.
//!
//! This is a reconstruction/planning layer, not a residency manager. Persistent
//! world state remains authoritative; callers may rebuild these transient
//! products whenever a chunk becomes relevant.

use crate::geography::local_surface::{
    LocalSurfaceMap, SurfaceWaterFeature, LOCAL_SURFACE_TILE_SIZE_MM,
};
use crate::geography::climate::Biome;
use crate::geography::MacroCoordinate;
use crate::geography::rivers::RiverWidthClass;
use crate::spatial_chunks::{
    GlobalSpatialPosition, SpatialChunkCoordinate, SPATIAL_CHUNK_EDGE_MM,
};

/// Number of one-metre horizontal intervals in a 16-metre surface chunk.
pub const SURFACE_CHUNK_INTERVALS: u16 = 16;
/// Number of heightfield vertices along one edge, including both boundaries.
pub const SURFACE_CHUNK_VERTICES_PER_EDGE: u16 = SURFACE_CHUNK_INTERVALS + 1;
/// Number of vertices in one complete surface heightfield.
pub const SURFACE_CHUNK_VERTEX_COUNT: usize =
    SURFACE_CHUNK_VERTICES_PER_EDGE as usize * SURFACE_CHUNK_VERTICES_PER_EDGE as usize;

/// Horizontal address of a surface heightfield chunk.
///
/// Heightfields are surface geometry, so their address uses global X/Z chunk
/// coordinates. The sampled elevation remains an absolute global Y value.
/// Volumetric geometry continues to use the full 3D SpatialChunkCoordinate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SurfaceChunkCoordinate {
    pub x: i64,
    pub z: i64,
}

impl SurfaceChunkCoordinate {
    pub fn from_global_position(position: GlobalSpatialPosition) -> Self {
        Self {
            x: position.x_mm.div_euclid(SPATIAL_CHUNK_EDGE_MM),
            z: position.z_mm.div_euclid(SPATIAL_CHUNK_EDGE_MM),
        }
    }

    pub fn origin_xz_mm(self) -> Option<(i64, i64)> {
        Some((
            i64::try_from(i128::from(self.x) * i128::from(SPATIAL_CHUNK_EDGE_MM)).ok()?,
            i64::try_from(i128::from(self.z) * i128::from(SPATIAL_CHUNK_EDGE_MM)).ok()?,
        ))
    }
}

/// One one-metre sample on a renderer-neutral outdoor heightfield.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceHeightfieldVertex {
    /// Chunk-local horizontal position in millimetres, inclusive 0..=16,000.
    pub x_mm: u16,
    pub z_mm: u16,
    /// Absolute height above sea level. None means ocean bathymetry is unknown.
    pub elevation_mm: Option<i64>,
    pub biome: Biome,
    pub water: SurfaceWaterFeature,
    pub river_width: Option<RiverWidthClass>,
}

/// A deterministic 17 × 17 heightfield for one 16 × 16 metre outdoor chunk.
///
/// The grid includes shared boundary vertices. Adjacent chunks therefore sample
/// the same global positions and can produce identical seam heights regardless
/// of generation order. Ocean vertices are retained as classified samples but
/// do not participate in land triangles until bathymetry is calibrated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceHeightfieldChunk {
    pub coordinate: SurfaceChunkCoordinate,
    pub vertices: Vec<SurfaceHeightfieldVertex>,
    /// Counter-clockwise local vertex indices for fully calibrated land cells.
    pub triangles: Vec<[u16; 3]>,
}

impl SurfaceHeightfieldChunk {
    /// Reconstruct a heightfield from an existing bounded local surface projection.
    ///
    /// The source map must cover the complete horizontal chunk, including its
    /// boundary. This intentionally avoids clamping or fabricating edge samples.
    pub fn from_local_surface_map(
        surface: &LocalSurfaceMap,
        coordinate: SurfaceChunkCoordinate,
    ) -> Option<Self> {
        let (origin_x_mm, origin_z_mm) = coordinate.origin_xz_mm()?;
        let mut vertices = Vec::with_capacity(SURFACE_CHUNK_VERTEX_COUNT);

        for row in 0..=SURFACE_CHUNK_INTERVALS {
            for column in 0..=SURFACE_CHUNK_INTERVALS {
                let local_x_mm = u16::try_from(
                    i64::from(column)
                        * (SPATIAL_CHUNK_EDGE_MM / i64::from(SURFACE_CHUNK_INTERVALS)),
                )
                .ok()?;
                let local_z_mm = u16::try_from(
                    i64::from(row)
                        * (SPATIAL_CHUNK_EDGE_MM / i64::from(SURFACE_CHUNK_INTERVALS)),
                )
                .ok()?;
                let global = GlobalSpatialPosition::from_millimetres(
                    origin_x_mm.checked_add(i64::from(local_x_mm))?,
                    0,
                    origin_z_mm.checked_add(i64::from(local_z_mm))?,
                );
                let (map_x_mm, map_z_mm) = surface.map_offset_mm_at_global_position(global)?;
                let sample = surface.sample_at_map_offset_mm(map_x_mm, map_z_mm)?;
                vertices.push(SurfaceHeightfieldVertex {
                    x_mm: local_x_mm,
                    z_mm: local_z_mm,
                    elevation_mm: sample.height_above_sea_level_mm(),
                    biome: sample.biome(),
                    water: sample.water(),
                    river_width: sample.river_width(),
                });
            }
        }

        let mut triangles = Vec::with_capacity(
            usize::from(SURFACE_CHUNK_INTERVALS) * usize::from(SURFACE_CHUNK_INTERVALS) * 2,
        );
        let edge = usize::from(SURFACE_CHUNK_VERTICES_PER_EDGE);
        for row in 0..usize::from(SURFACE_CHUNK_INTERVALS) {
            for column in 0..usize::from(SURFACE_CHUNK_INTERVALS) {
                let top_left = u16::try_from(row * edge + column).ok()?;
                let top_right = top_left.checked_add(1)?;
                let bottom_left = u16::try_from((row + 1) * edge + column).ok()?;
                let bottom_right = bottom_left.checked_add(1)?;
                let corners = [top_left, top_right, bottom_left, bottom_right];
                if corners.iter().all(|index| {
                    let vertex = &vertices[usize::from(*index)];
                    vertex.elevation_mm.is_some() && vertex.water == SurfaceWaterFeature::Land
                }) {
                    triangles.push([top_left, bottom_left, top_right]);
                    triangles.push([top_right, bottom_left, bottom_right]);
                }
            }
        }

        Some(Self {
            coordinate,
            vertices,
            triangles,
        })
    }

    pub fn estimated_payload_bytes(&self) -> usize {
        self.vertices
            .len()
            .saturating_mul(std::mem::size_of::<SurfaceHeightfieldVertex>())
            .saturating_add(
                self.triangles
                    .len()
                    .saturating_mul(std::mem::size_of::<[u16; 3]>()),
            )
    }
}

/// Which level of spatial residency a chunk request represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChunkLoadTier {
    /// Near-field geometry and runtime structures needed for immediate play.
    Active,
    /// Predictively prepared chunks outside the active simulation neighbourhood.
    Prefetch,
}

/// A deterministic request emitted by the bounded chunk planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkLoadRequest {
    pub coordinate: SpatialChunkCoordinate,
    pub tier: ChunkLoadTier,
    pub distance_squared: u32,
}

/// Explicit bounds for one streaming-planner invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkStreamingConfig {
    pub active_radius: u8,
    pub prefetch_radius: u8,
    pub max_loaded_chunks: usize,
}

impl ChunkStreamingConfig {
    pub const MAX_RADIUS: u8 = 8;

    pub fn validate(self) -> Result<Self, ChunkStreamingError> {
        if self.active_radius > self.prefetch_radius
            || self.prefetch_radius > Self::MAX_RADIUS
        {
            return Err(ChunkStreamingError::InvalidRadius);
        }
        let active_edge = usize::from(self.active_radius) * 2 + 1;
        let minimum_capacity = active_edge.saturating_pow(3);
        if self.max_loaded_chunks < minimum_capacity {
            return Err(ChunkStreamingError::InsufficientActiveCapacity {
                required: minimum_capacity,
                supplied: self.max_loaded_chunks,
            });
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkStreamingError {
    InvalidRadius,
    InsufficientActiveCapacity { required: usize, supplied: usize },
    CoordinateOverflow,
}

/// Bounded, deterministic residency candidates around the player's current chunk.
///
/// The planner deliberately does not load assets, create entities, or mutate
/// world state. Runtime systems own those operations and may apply independent
/// simulation and rendering relevance policies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkStreamingPlan {
    pub origin: SpatialChunkCoordinate,
    pub requests: Vec<ChunkLoadRequest>,
    pub omitted_prefetch_chunks: usize,
}

impl ChunkStreamingPlan {
    pub fn around(
        position: GlobalSpatialPosition,
        config: ChunkStreamingConfig,
    ) -> Result<Self, ChunkStreamingError> {
        let config = config.validate()?;
        let origin = position.chunk_address().chunk;
        let radius = i64::from(config.prefetch_radius);
        let active_radius = i64::from(config.active_radius);
        let mut requests = Vec::new();

        for dy in -radius..=radius {
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let coordinate = origin
                        .checked_offset(dx, dy, dz)
                        .ok_or(ChunkStreamingError::CoordinateOverflow)?;
                    let distance_squared = (dx * dx + dy * dy + dz * dz) as u32;
                    let tier = if dx.abs() <= active_radius
                        && dy.abs() <= active_radius
                        && dz.abs() <= active_radius
                    {
                        ChunkLoadTier::Active
                    } else {
                        ChunkLoadTier::Prefetch
                    };
                    requests.push(ChunkLoadRequest {
                        coordinate,
                        tier,
                        distance_squared,
                    });
                }
            }
        }

        requests.sort_by_key(|request| {
            (
                request.tier,
                request.distance_squared,
                request.coordinate.x,
                request.coordinate.y,
                request.coordinate.z,
            )
        });
        let omitted_prefetch_chunks = requests
            .len()
            .saturating_sub(config.max_loaded_chunks);
        requests.truncate(config.max_loaded_chunks);

        Ok(Self {
            origin,
            requests,
            omitted_prefetch_chunks,
        })
    }

    pub fn active_count(&self) -> usize {
        self.requests
            .iter()
            .filter(|request| request.tier == ChunkLoadTier::Active)
            .count()
    }
}

#[cfg(test)]
#[path = "../tests/unit/spatial_streaming.rs"]
mod tests;
