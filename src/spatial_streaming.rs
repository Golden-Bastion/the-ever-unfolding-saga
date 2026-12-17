//! Renderer-neutral surface geometry, spatial-area planning, and transient residency.
//!
//! Surface heightfields and bounded area/chunk plans are derived runtime data.
//! Persistent world area bases, mutable state, and actor ownership remain authoritative
//! and can reconstruct evicted runtime projections without regenerating established maps.

use std::collections::{BTreeMap, BTreeSet};

use crate::geography::climate::Biome;
use crate::geography::local_surface::{
    GlobalSurfaceSampler, LocalSurfaceMap, LocalSurfaceSample, SurfaceWaterFeature,
};
use crate::geography::rivers::RiverWidthClass;
use crate::model::SurfaceVertexModification;
use crate::spatial::{
    GridPosition, SpatialArea, SpatialAreaBlueprint, SpatialEnvironment,
};
use crate::spatial_chunks::{
    GlobalSpatialPosition, SpatialChunkCoordinate, MILLIMETRES_PER_WORLD_UNIT,
    SPATIAL_CHUNK_EDGE_MM,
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SurfaceChunkCoordinate {
    pub x: i64,
    pub z: i64,
}

impl SurfaceChunkCoordinate {
    pub fn from_global_position(position: GlobalSpatialPosition) -> Self {
        Self::from_horizontal_position(position.x_mm, position.z_mm)
    }

    pub fn from_horizontal_position(x_mm: i64, z_mm: i64) -> Self {
        Self {
            x: x_mm.div_euclid(SPATIAL_CHUNK_EDGE_MM),
            z: z_mm.div_euclid(SPATIAL_CHUNK_EDGE_MM),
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
        Self::from_local_surface_map_with_modifications(surface, coordinate, &[])
    }

    /// Reconstruct deterministic geometry and overlay sparse world-owned vertex changes.
    ///
    /// `modifications` must be sorted by global `(x_mm, z_mm)` as maintained by
    /// `World::set_surface_vertex_elevation_delta` and save-load normalization.
    pub fn from_local_surface_map_with_modifications(
        surface: &LocalSurfaceMap,
        coordinate: SurfaceChunkCoordinate,
        modifications: &[SurfaceVertexModification],
    ) -> Option<Self> {
        Self::from_surface_samples_with_modifications(
            coordinate,
            modifications,
            |global_x_mm, global_z_mm| {
                let global = GlobalSpatialPosition::from_millimetres(global_x_mm, 0, global_z_mm);
                let (map_x_mm, map_z_mm) = surface.map_offset_mm_at_global_position(global)?;
                surface.sample_at_map_offset_mm(map_x_mm, map_z_mm)
            },
        )
    }

    /// Reconstruct a heightfield directly from unbounded, deterministic world geography.
    ///
    /// Unlike the transitional local-map path, this source can complete chunks
    /// that cross or lie beyond a location's former rectangular map bounds.
    pub fn from_global_surface_sampler(
        sampler: &mut GlobalSurfaceSampler,
        coordinate: SurfaceChunkCoordinate,
    ) -> Option<Self> {
        Self::from_global_surface_sampler_with_modifications(sampler, coordinate, &[])
    }

    /// Reconstruct global terrain and overlay sparse world-owned vertex changes.
    pub fn from_global_surface_sampler_with_modifications(
        sampler: &mut GlobalSurfaceSampler,
        coordinate: SurfaceChunkCoordinate,
        modifications: &[SurfaceVertexModification],
    ) -> Option<Self> {
        Self::from_surface_samples_with_modifications(coordinate, modifications, |x_mm, z_mm| {
            sampler.sample_at_global_position(x_mm, z_mm)
        })
    }

    fn from_surface_samples_with_modifications(
        coordinate: SurfaceChunkCoordinate,
        modifications: &[SurfaceVertexModification],
        mut sample_at_global_position: impl FnMut(i64, i64) -> Option<LocalSurfaceSample>,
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
                    i64::from(row) * (SPATIAL_CHUNK_EDGE_MM / i64::from(SURFACE_CHUNK_INTERVALS)),
                )
                .ok()?;
                let global_x_mm = origin_x_mm.checked_add(i64::from(local_x_mm))?;
                let global_z_mm = origin_z_mm.checked_add(i64::from(local_z_mm))?;
                let sample = sample_at_global_position(global_x_mm, global_z_mm)?;
                let base_elevation_mm = sample.height_above_sea_level_mm();
                let elevation_delta_mm =
                    surface_vertex_elevation_delta(global_x_mm, global_z_mm, modifications);
                let elevation_mm = match (base_elevation_mm, elevation_delta_mm) {
                    (Some(base), Some(delta)) => Some(base.checked_add(delta)?),
                    (base, None) => base,
                    (None, Some(_)) => None,
                };
                vertices.push(SurfaceHeightfieldVertex {
                    x_mm: local_x_mm,
                    z_mm: local_z_mm,
                    elevation_mm,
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

/// Find a sparse vertex delta by its absolute one-metre lattice coordinate.
fn surface_vertex_elevation_delta(
    x_mm: i64,
    z_mm: i64,
    modifications: &[SurfaceVertexModification],
) -> Option<i64> {
    if x_mm.rem_euclid(MILLIMETRES_PER_WORLD_UNIT) != 0
        || z_mm.rem_euclid(MILLIMETRES_PER_WORLD_UNIT) != 0
    {
        return None;
    }
    modifications
        .binary_search_by_key(&(x_mm, z_mm), |modification| {
            (modification.x_mm, modification.z_mm)
        })
        .ok()
        .map(|index| modifications[index].elevation_delta_mm)
}

/// Explicit horizontal streaming bounds for the transitional outdoor renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceChunkStreamingConfig {
    pub active_radius: u8,
    pub prefetch_radius: u8,
    pub max_resident_chunks: usize,
}

impl SurfaceChunkStreamingConfig {
    pub const MAX_RADIUS: u8 = 8;

    pub fn validate(self) -> Result<Self, ChunkStreamingError> {
        if self.active_radius > self.prefetch_radius || self.prefetch_radius > Self::MAX_RADIUS {
            return Err(ChunkStreamingError::InvalidRadius);
        }
        let active_edge = usize::from(self.active_radius) * 2 + 1;
        let minimum_capacity = active_edge.saturating_mul(active_edge);
        if self.max_resident_chunks < minimum_capacity {
            return Err(ChunkStreamingError::InsufficientActiveCapacity {
                required: minimum_capacity,
                supplied: self.max_resident_chunks,
            });
        }
        Ok(self)
    }
}

/// Two-dimensional active/prefetch plan for calibrated outdoor surface chunks.
///
/// Surface chunks are addressed in global X/Z; vertical separation is retained
/// in the full cubic planner for volumetric environments. Ordering is stable and
/// nearer candidates are considered before farther prefetch candidates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceChunkStreamingPlan {
    pub origin: SurfaceChunkCoordinate,
    pub active: Vec<SurfaceChunkCoordinate>,
    pub prefetch: Vec<SurfaceChunkCoordinate>,
    pub omitted_prefetch_chunks: usize,
}

impl SurfaceChunkStreamingPlan {
    pub fn around(
        position: GlobalSpatialPosition,
        config: SurfaceChunkStreamingConfig,
    ) -> Result<Self, ChunkStreamingError> {
        let config = config.validate()?;
        let origin = SurfaceChunkCoordinate::from_global_position(position);
        let radius = i64::from(config.prefetch_radius);
        let active_radius = i64::from(config.active_radius);
        let mut active = Vec::new();
        let mut prefetch = Vec::new();

        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let coordinate = SurfaceChunkCoordinate {
                    x: origin
                        .x
                        .checked_add(dx)
                        .ok_or(ChunkStreamingError::CoordinateOverflow)?,
                    z: origin
                        .z
                        .checked_add(dz)
                        .ok_or(ChunkStreamingError::CoordinateOverflow)?,
                };
                if dx.abs() <= active_radius && dz.abs() <= active_radius {
                    active.push(coordinate);
                } else {
                    prefetch.push((dx * dx + dz * dz, coordinate));
                }
            }
        }
        prefetch.sort_by_key(|(distance_squared, coordinate)| {
            (*distance_squared, coordinate.z, coordinate.x)
        });
        let omitted_prefetch_chunks = prefetch
            .len()
            .saturating_add(active.len())
            .saturating_sub(config.max_resident_chunks);
        prefetch.truncate(prefetch.len().saturating_sub(omitted_prefetch_chunks));
        let prefetch = prefetch
            .into_iter()
            .map(|(_, coordinate)| coordinate)
            .collect();

        Ok(Self {
            origin,
            active,
            prefetch,
            omitted_prefetch_chunks,
        })
    }
}

/// One surface chunk retained by the runtime residency cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidentSurfaceChunk {
    pub tier: ChunkLoadTier,
    /// None when the transitional local surface does not cover the full chunk.
    /// The active legacy tile projection can still render its covered cells.
    pub geometry: Option<SurfaceHeightfieldChunk>,
    /// Stable signature of world-owned edits affecting this chunk, including shared edges.
    pub modification_signature: u64,
}

/// Result of reconciling the resident cache against a new player-centred plan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SurfaceChunkResidencyDelta {
    pub loaded: usize,
    pub evicted: usize,
    pub promoted: usize,
    pub demoted: usize,
    /// Resident heightfields rebuilt after the world's sparse deformation set changed.
    pub geometry_rebuilt: usize,
    /// Active chunks whose geometry changed and therefore require scene refresh.
    pub active_geometry_rebuilt: usize,
    pub modifications_changed: bool,
    pub plan_changed: bool,
}

/// Hash only edits intersecting this chunk's inclusive vertex bounds. Inclusive
/// edges intentionally invalidate both neighboring chunks that share a vertex.
fn surface_vertex_modification_signature(
    coordinate: SurfaceChunkCoordinate,
    modifications: &[SurfaceVertexModification],
) -> u64 {
    let Some((origin_x_mm, origin_z_mm)) = coordinate.origin_xz_mm() else {
        return 0;
    };
    let Some(max_x_mm) = origin_x_mm.checked_add(SPATIAL_CHUNK_EDGE_MM) else {
        return 0;
    };
    let Some(max_z_mm) = origin_z_mm.checked_add(SPATIAL_CHUNK_EDGE_MM) else {
        return 0;
    };

    let start = modifications.partition_point(|modification| modification.x_mm < origin_x_mm);
    let mut signature = 0xcbf2_9ce4_8422_2325_u64;
    for modification in &modifications[start..] {
        if modification.x_mm > max_x_mm {
            break;
        }
        if modification.z_mm < origin_z_mm || modification.z_mm > max_z_mm {
            continue;
        }
        for value in [
            modification.x_mm as u64,
            modification.z_mm as u64,
            modification.elevation_delta_mm as u64,
        ] {
            signature ^= value;
            signature = signature.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    signature
}

/// Transient cache of active and prefetched outdoor chunk geometry.
///
/// This cache owns no persistent gameplay facts. Eviction drops only derived
/// geometry; the source surface projection and saved local-map state remain
/// authoritative and can reconstruct the same chunk later.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurfaceChunkResidency {
    origin: Option<SurfaceChunkCoordinate>,
    chunks: BTreeMap<SurfaceChunkCoordinate, ResidentSurfaceChunk>,
    active: BTreeSet<SurfaceChunkCoordinate>,
    prefetch: BTreeSet<SurfaceChunkCoordinate>,
    omitted_prefetch_chunks: usize,
    modification_revision: Option<u64>,
}

impl SurfaceChunkResidency {
    pub fn reconcile(
        &mut self,
        surface: &LocalSurfaceMap,
        plan: &SurfaceChunkStreamingPlan,
        modifications: &[SurfaceVertexModification],
        modification_revision: u64,
    ) -> SurfaceChunkResidencyDelta {
        self.reconcile_with(
            plan,
            modifications,
            modification_revision,
            |coordinate, modifications| {
                SurfaceHeightfieldChunk::from_local_surface_map_with_modifications(
                    surface,
                    coordinate,
                    modifications,
                )
            },
        )
    }

    /// Reconcile residency using global geography rather than a bounded location map.
    pub fn reconcile_global(
        &mut self,
        sampler: &mut GlobalSurfaceSampler,
        plan: &SurfaceChunkStreamingPlan,
        modifications: &[SurfaceVertexModification],
        modification_revision: u64,
    ) -> SurfaceChunkResidencyDelta {
        self.reconcile_with(
            plan,
            modifications,
            modification_revision,
            |coordinate, modifications| {
                SurfaceHeightfieldChunk::from_global_surface_sampler_with_modifications(
                    sampler,
                    coordinate,
                    modifications,
                )
            },
        )
    }

    fn reconcile_with(
        &mut self,
        plan: &SurfaceChunkStreamingPlan,
        modifications: &[SurfaceVertexModification],
        modification_revision: u64,
        mut reconstruct: impl FnMut(
            SurfaceChunkCoordinate,
            &[SurfaceVertexModification],
        ) -> Option<SurfaceHeightfieldChunk>,
    ) -> SurfaceChunkResidencyDelta {
        let mut desired = BTreeMap::new();
        for coordinate in &plan.active {
            desired.insert(*coordinate, ChunkLoadTier::Active);
        }
        for coordinate in &plan.prefetch {
            desired.insert(*coordinate, ChunkLoadTier::Prefetch);
        }

        let next_active = plan.active.iter().copied().collect::<BTreeSet<_>>();
        let next_prefetch = plan.prefetch.iter().copied().collect::<BTreeSet<_>>();
        let old_origin = self.origin;
        let mut delta = SurfaceChunkResidencyDelta {
            modifications_changed: self.modification_revision != Some(modification_revision),
            plan_changed: old_origin != Some(plan.origin)
                || self.active != next_active
                || self.prefetch != next_prefetch
                || self.omitted_prefetch_chunks != plan.omitted_prefetch_chunks,
            ..Default::default()
        };
        if !delta.plan_changed && !delta.modifications_changed {
            return delta;
        }
        self.chunks.retain(|coordinate, _| {
            let keep = desired.contains_key(coordinate);
            if !keep {
                delta.evicted += 1;
            }
            keep
        });

        for (coordinate, tier) in desired {
            if let Some(resident) = self.chunks.get_mut(&coordinate) {
                if resident.tier != tier {
                    match tier {
                        ChunkLoadTier::Active => delta.promoted += 1,
                        ChunkLoadTier::Prefetch => delta.demoted += 1,
                    }
                    resident.tier = tier;
                }
                let modification_signature =
                    surface_vertex_modification_signature(coordinate, modifications);
                if resident.modification_signature != modification_signature {
                    resident.geometry = reconstruct(coordinate, modifications);
                    resident.modification_signature = modification_signature;
                    delta.geometry_rebuilt += 1;
                    if resident.tier == ChunkLoadTier::Active {
                        delta.active_geometry_rebuilt += 1;
                    }
                    delta.modifications_changed = true;
                }
            } else {
                self.chunks.insert(
                    coordinate,
                    ResidentSurfaceChunk {
                        tier,
                        geometry: reconstruct(coordinate, modifications),
                        modification_signature: surface_vertex_modification_signature(
                            coordinate,
                            modifications,
                        ),
                    },
                );
                delta.loaded += 1;
            }
        }

        self.origin = Some(plan.origin);
        self.active = next_active;
        self.prefetch = next_prefetch;
        self.omitted_prefetch_chunks = plan.omitted_prefetch_chunks;
        self.modification_revision = Some(modification_revision);
        delta
    }

    pub fn clear(&mut self) {
        self.origin = None;
        self.chunks.clear();
        self.active.clear();
        self.prefetch.clear();
        self.omitted_prefetch_chunks = 0;
        self.modification_revision = None;
    }

    pub fn is_active(&self, coordinate: SurfaceChunkCoordinate) -> bool {
        self.active.contains(&coordinate)
    }

    pub fn chunk(&self, coordinate: SurfaceChunkCoordinate) -> Option<&ResidentSurfaceChunk> {
        self.chunks.get(&coordinate)
    }

    /// Stable iteration over chunks currently required for immediate rendering.
    pub fn active_coordinates(&self) -> impl Iterator<Item = SurfaceChunkCoordinate> + '_ {
        self.active.iter().copied()
    }

    /// Stable iteration over all retained active and prefetched chunks.
    pub fn resident_coordinates(&self) -> impl Iterator<Item = SurfaceChunkCoordinate> + '_ {
        self.chunks.keys().copied()
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    pub fn prefetch_count(&self) -> usize {
        self.prefetch.len()
    }

    pub fn resident_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn geometry_count(&self) -> usize {
        self.chunks
            .values()
            .filter(|resident| resident.geometry.is_some())
            .count()
    }

    pub fn missing_geometry_count(&self) -> usize {
        self.chunks
            .values()
            .filter(|resident| resident.geometry.is_none())
            .count()
    }

    pub fn estimated_geometry_bytes(&self) -> usize {
        self.chunks
            .values()
            .filter_map(|resident| resident.geometry.as_ref())
            .map(SurfaceHeightfieldChunk::estimated_payload_bytes)
            .sum()
    }

    pub fn omitted_prefetch_chunks(&self) -> usize {
        self.omitted_prefetch_chunks
    }

    pub fn origin(&self) -> Option<SurfaceChunkCoordinate> {
        self.origin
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
        if self.active_radius > self.prefetch_radius || self.prefetch_radius > Self::MAX_RADIUS {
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
        let omitted_prefetch_chunks = requests.len().saturating_sub(config.max_loaded_chunks);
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

/// Stable physical bounds for one persistent authored outdoor area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialAreaDescriptor {
    pub id: String,
    pub min_x_mm: i64,
    pub max_x_mm: i64,
    pub min_z_mm: i64,
    pub max_z_mm: i64,
    /// Optional physical vertical band. Continuous surfaces are unbounded;
    /// flat interiors, caves, and authored flat-floor layouts use their floor datum.
    pub vertical_range_mm: Option<(i64, i64)>,
}

impl SpatialAreaDescriptor {
    /// Build an area extent around its global surface anchor.
    ///
    /// The dimensions are full physical extents in millimetres. Checked
    /// arithmetic rejects malformed or unrepresentable persisted geography.
    pub fn around_anchor(
        id: impl Into<String>,
        anchor: GlobalSpatialPosition,
        width_mm: i64,
        depth_mm: i64,
    ) -> Option<Self> {
        if width_mm <= 0 || depth_mm <= 0 {
            return None;
        }
        let half_width = width_mm / 2;
        let half_depth = depth_mm / 2;
        Some(Self {
            id: id.into(),
            min_x_mm: anchor.x_mm.checked_sub(half_width)?,
            max_x_mm: anchor.x_mm.checked_add(width_mm - half_width)?,
            min_z_mm: anchor.z_mm.checked_sub(half_depth)?,
            max_z_mm: anchor.z_mm.checked_add(depth_mm - half_depth)?,
            vertical_range_mm: None,
        })
    }

    /// Build physical bounds for an authored area that has not been generated
    /// yet. The supplied position is the calibrated centre of its entry tile.
    pub fn from_blueprint(
        blueprint: &SpatialAreaBlueprint,
        entry_global_position: GlobalSpatialPosition,
    ) -> Option<Self> {
        if blueprint.environment == SpatialEnvironment::Uncalibrated
            || blueprint.width == 0
            || blueprint.height == 0
            || blueprint.tile_size_mm == 0
        {
            return None;
        }
        let tile_size_mm = i64::from(blueprint.tile_size_mm);
        let entry = blueprint.entry_position.unwrap_or(GridPosition {
            x: 1,
            y: blueprint.height / 2,
        });
        if entry.x >= blueprint.width || entry.y >= blueprint.height {
            return None;
        }
        let entry_delta_x = i64::from(entry.x).checked_mul(tile_size_mm)?;
        let entry_delta_z = i64::from(entry.y).checked_mul(tile_size_mm)?;
        let half_tile = tile_size_mm / 2;
        let min_x_mm = entry_global_position
            .x_mm
            .checked_sub(entry_delta_x)?
            .checked_sub(half_tile)?;
        let min_z_mm = entry_global_position
            .z_mm
            .checked_sub(entry_delta_z)?
            .checked_sub(half_tile)?;
        let width_mm = i64::from(blueprint.width).checked_mul(tile_size_mm)?;
        let depth_mm = i64::from(blueprint.height).checked_mul(tile_size_mm)?;
        let max_x_mm = min_x_mm.checked_add(width_mm)?;
        let max_z_mm = min_z_mm.checked_add(depth_mm)?;
        let is_continuous_surface = blueprint.environment == SpatialEnvironment::Surface
            && blueprint.layout_id.is_none()
            && blueprint.tile_size_mm == 4_000;
        let vertical_range_mm = if is_continuous_surface {
            None
        } else {
            Some((
                entry_global_position.y_mm.checked_sub(half_tile)?,
                entry_global_position.y_mm.checked_add(half_tile)?,
            ))
        };
        Some(Self {
            id: blueprint.id.clone(),
            min_x_mm,
            max_x_mm,
            min_z_mm,
            max_z_mm,
            vertical_range_mm,
        })
    }

    /// Build exact physical bounds for one calibrated persistent area.
    /// A generic 4 m surface projection is vertically unbounded; all other
    /// calibrated area layouts use a narrow band around their authored floor.
    pub fn from_spatial_area(area: &SpatialArea) -> Option<Self> {
        if area.environment == SpatialEnvironment::Uncalibrated {
            return None;
        }
        let tile_size_mm = i64::from(area.transform.tile_size_mm);
        if tile_size_mm <= 0 || area.geometry.width == 0 || area.geometry.height == 0 {
            return None;
        }
        let origin = area
            .transform
            .global_position_at_tile_center(GridPosition { x: 0, y: 0 })?;
        let width_mm = i64::from(area.geometry.width).checked_mul(tile_size_mm)?;
        let depth_mm = i64::from(area.geometry.height).checked_mul(tile_size_mm)?;
        let half_tile = tile_size_mm / 2;
        let min_x_mm = origin.x_mm.checked_sub(half_tile)?;
        let min_z_mm = origin.z_mm.checked_sub(half_tile)?;
        let max_x_mm = min_x_mm.checked_add(width_mm)?;
        let max_z_mm = min_z_mm.checked_add(depth_mm)?;
        let is_continuous_surface = area.environment == SpatialEnvironment::Surface
            && area.geometry.layout_id.is_none()
            && area.transform.tile_size_mm == 4_000;
        let vertical_range_mm = if is_continuous_surface {
            None
        } else {
            Some((
                origin.y_mm.checked_sub(half_tile)?,
                origin.y_mm.checked_add(half_tile)?,
            ))
        };
        Some(Self {
            id: area.id.clone(),
            min_x_mm,
            max_x_mm,
            min_z_mm,
            max_z_mm,
            vertical_range_mm,
        })
    }

    fn distance_squared_to(&self, position: GlobalSpatialPosition) -> u128 {
        let dx = if position.x_mm < self.min_x_mm {
            i128::from(self.min_x_mm) - i128::from(position.x_mm)
        } else if position.x_mm > self.max_x_mm {
            i128::from(position.x_mm) - i128::from(self.max_x_mm)
        } else {
            0
        };
        let dz = if position.z_mm < self.min_z_mm {
            i128::from(self.min_z_mm) - i128::from(position.z_mm)
        } else if position.z_mm > self.max_z_mm {
            i128::from(position.z_mm) - i128::from(self.max_z_mm)
        } else {
            0
        };
        let dy = self.vertical_range_mm.map_or(0_u128, |(min_y, max_y)| {
            if position.y_mm < min_y {
                (i128::from(min_y) - i128::from(position.y_mm)).unsigned_abs()
            } else if position.y_mm > max_y {
                (i128::from(position.y_mm) - i128::from(max_y)).unsigned_abs()
            } else {
                0
            }
        });
        let dx = dx.unsigned_abs();
        let dz = dz.unsigned_abs();
        dx.saturating_mul(dx)
            .saturating_add(dy.saturating_mul(dy))
            .saturating_add(dz.saturating_mul(dz))
    }
}

/// Residency priority for a persistent outdoor area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpatialAreaLoadTier {
    Active,
    Prefetch,
}

/// One area selected for runtime residency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialAreaLoadRequest {
    pub id: String,
    pub tier: SpatialAreaLoadTier,
    pub distance_squared_mm: u128,
}

/// Bounded area residency policy. The authored area's identity and persistent
/// state remain independent from this temporary loading decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpatialAreaStreamingConfig {
    pub active_radius_mm: u64,
    pub prefetch_radius_mm: u64,
    pub max_resident_areas: usize,
}

impl SpatialAreaStreamingConfig {
    pub fn validate(self) -> Option<Self> {
        (self.active_radius_mm <= self.prefetch_radius_mm && self.max_resident_areas > 0)
            .then_some(self)
    }
}

/// Deterministic selection of authored areas around an absolute world position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpatialAreaStreamingPlan {
    pub requests: Vec<SpatialAreaLoadRequest>,
    pub omitted_active_areas: usize,
    pub omitted_prefetch_areas: usize,
}

impl SpatialAreaStreamingPlan {
    pub fn around(
        position: GlobalSpatialPosition,
        areas: &[SpatialAreaDescriptor],
        config: SpatialAreaStreamingConfig,
    ) -> Option<Self> {
        let config = config.validate()?;
        let active_radius_squared =
            u128::from(config.active_radius_mm).saturating_mul(u128::from(config.active_radius_mm));
        let prefetch_radius_squared = u128::from(config.prefetch_radius_mm)
            .saturating_mul(u128::from(config.prefetch_radius_mm));
        let mut requests = Vec::new();

        for area in areas {
            if area.id.is_empty()
                || area.min_x_mm > area.max_x_mm
                || area.min_z_mm > area.max_z_mm
                || area
                    .vertical_range_mm
                    .is_some_and(|(min_y, max_y)| min_y > max_y)
            {
                continue;
            }
            let distance_squared_mm = area.distance_squared_to(position);
            let tier = if distance_squared_mm <= active_radius_squared {
                SpatialAreaLoadTier::Active
            } else if distance_squared_mm <= prefetch_radius_squared {
                SpatialAreaLoadTier::Prefetch
            } else {
                continue;
            };
            requests.push(SpatialAreaLoadRequest {
                id: area.id.clone(),
                tier,
                distance_squared_mm,
            });
        }

        requests.sort_by(|left, right| {
            left.tier
                .cmp(&right.tier)
                .then_with(|| left.distance_squared_mm.cmp(&right.distance_squared_mm))
                .then_with(|| left.id.cmp(&right.id))
        });
        requests.dedup_by(|left, right| left.id == right.id);
        let omitted = requests.iter().skip(config.max_resident_areas);
        let omitted_active_areas = omitted
            .clone()
            .filter(|request| request.tier == SpatialAreaLoadTier::Active)
            .count();
        let omitted_prefetch_areas = omitted
            .filter(|request| request.tier == SpatialAreaLoadTier::Prefetch)
            .count();
        requests.truncate(config.max_resident_areas);

        Some(Self {
            requests,
            omitted_active_areas,
            omitted_prefetch_areas,
        })
    }

    pub fn resident_ids(&self) -> impl Iterator<Item = &str> {
        self.requests.iter().map(|request| request.id.as_str())
    }

    pub fn active_ids(&self) -> impl Iterator<Item = &str> {
        self.requests
            .iter()
            .filter(|request| request.tier == SpatialAreaLoadTier::Active)
            .map(|request| request.id.as_str())
    }
}

#[cfg(test)]
#[path = "../tests/unit/spatial_streaming.rs"]
mod tests;
