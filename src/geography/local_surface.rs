//! Bounded projection of macro-geography and river channels into one local area.
//!
//! The macro lattice and local tile grid have independent resolutions. The
//! location footprint is sampled at a bounded set of points for broad terrain,
//! while deterministic channel geometry is evaluated at tile centres so narrow
//! rivers are not lost between coarse samples.

use std::collections::{HashMap, HashSet, VecDeque};

use super::{
    climate::{self, Biome},
    coast,
    river_geometry::{RiverGeometryCache, RiverPosition, RIVER_POSITION_SCALE},
    rivers::RiverWidthClass,
    terrain, waterbodies, watershed, MacroCoordinate, MACRO_SAMPLE_SPACING_MM,
};
use crate::spatial_chunks::GlobalSpatialPosition;

pub const LOCAL_SURFACE_TILE_SIZE_MM: i64 = 4_000;

const MAX_SAMPLES_PER_AXIS: usize = 17;
const MAX_LOCAL_MAP_DIMENSION: u16 = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceWaterFeature {
    Land,
    Ocean,
    /// Non-ocean water that blocks local movement, including lakes and rivers.
    Lake,
}

/// The side where a macro route leaves a location's rectangular surface footprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalSurfaceEdgeSide {
    North,
    East,
    South,
    West,
}

/// Exact normalized position along a local-map edge, in the inclusive Q16 range 0..=65535.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalSurfaceEdge {
    pub side: LocalSurfaceEdgeSide,
    pub offset_q16: u16,
}

/// A tile coordinate in a projected local surface map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalSurfaceTile {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalSurfaceSample {
    biome: Biome,
    water: SurfaceWaterFeature,
    elevation_q16: i32,
    mountain_ridge_strength_q16: u32,
    moisture_q16: u32,
    shoreline_mask: u8,
    shoreline_strength_q16: u16,
    mountain_barrier: bool,
    river_width: Option<RiverWidthClass>,
}

impl LocalSurfaceSample {
    pub const fn biome(self) -> Biome {
        self.biome
    }

    pub const fn water(self) -> SurfaceWaterFeature {
        self.water
    }

    pub const fn elevation_q16(self) -> i32 {
        self.elevation_q16
    }

    /// Return the interpolated physical height above sea level in millimetres.
    /// Below-sea-level ocean samples return None because bathymetry is uncalibrated.
    pub const fn height_above_sea_level_mm(self) -> Option<i64> {
        terrain::surface_height_above_sea_level_mm(self.elevation_q16)
    }

    pub const fn mountain_ridge_strength_q16(self) -> u32 {
        self.mountain_ridge_strength_q16
    }

    pub const fn moisture_q16(self) -> u32 {
        self.moisture_q16
    }

    /// Direction bits are shared with geography::coast::direction.
    pub const fn shoreline_mask(self) -> u8 {
        self.shoreline_mask
    }

    pub const fn is_shoreline(self) -> bool {
        self.shoreline_mask != 0
    }

    /// Smooth presentation influence derived from nearby shoreline samples.
    ///
    /// Unlike the directional adjacency mask, this value is bilinearly
    /// interpolated across the bounded local projection grid.
    pub const fn shoreline_strength_q16(self) -> u16 {
        self.shoreline_strength_q16
    }

    pub const fn is_mountain_barrier(self) -> bool {
        self.mountain_barrier
    }

    /// Relative channel width when this tile lies inside a generated river.
    pub const fn river_width(self) -> Option<RiverWidthClass> {
        self.river_width
    }

    pub const fn is_river(self) -> bool {
        self.river_width.is_some()
    }
}

/// Maximum number of global macro samples retained by one active sampler.
/// The sampler is a transient runtime cache, never part of persistent world state.
const MAX_GLOBAL_MACRO_SAMPLE_CACHE: usize = 289;
/// River classification is shared by all one-metre vertices inside a four-metre cell.
const MAX_GLOBAL_RIVER_TILE_CACHE: usize = 2_048;
/// Keep the underlying river-geometry cache below its independent query/source limits.
const MAX_GLOBAL_RIVER_GEOMETRY_QUERY_CELLS: usize = 32;

/// Deterministically samples the continuous outdoor surface at arbitrary global X/Z positions.
///
/// This replaces the bounded local-map projection as the source for chunk geometry.
/// Macro samples and four-metre river classifications are retained in small FIFO caches;
/// leaving an area therefore cannot cause unbounded memory growth.
pub struct GlobalSurfaceSampler {
    world_seed: u64,
    ruleset_version: u32,
    macro_samples: HashMap<MacroCoordinate, LocalSurfaceSample>,
    macro_sample_order: VecDeque<MacroCoordinate>,
    river_tiles: HashMap<(i64, i64), Option<RiverWidthClass>>,
    river_tile_order: VecDeque<(i64, i64)>,
    river_geometry_query_cells: HashSet<MacroCoordinate>,
    river_geometry: RiverGeometryCache,
}

impl GlobalSurfaceSampler {
    pub fn new(world_seed: u64, ruleset_version: u32) -> Self {
        Self {
            world_seed,
            ruleset_version,
            macro_samples: HashMap::new(),
            macro_sample_order: VecDeque::new(),
            river_tiles: HashMap::new(),
            river_tile_order: VecDeque::new(),
            river_geometry_query_cells: HashSet::new(),
            river_geometry: RiverGeometryCache::default(),
        }
    }

    /// Sample continuous terrain and climate fields at a global horizontal position.
    ///
    /// The position is not clamped to a location footprint. Biome, water, shoreline,
    /// mountain-barrier, and river classifications use the nearest macro sample or
    /// containing global four-metre cell, while continuous fields are bilinearly
    /// interpolated from the shared macro lattice.
    pub fn sample_at_global_position(
        &mut self,
        x_mm: i64,
        z_mm: i64,
    ) -> Option<LocalSurfaceSample> {
        let mut sample = self.macro_surface_at_global_position(x_mm, z_mm)?;
        if let Some(width) = self.river_width_at_global_position(x_mm, z_mm) {
            sample.water = SurfaceWaterFeature::Lake;
            sample.river_width = Some(width);
        }
        Some(sample)
    }

    fn macro_surface_at_global_position(
        &mut self,
        x_mm: i64,
        z_mm: i64,
    ) -> Option<LocalSurfaceSample> {
        let x_q16 = global_macro_position_q16(x_mm)?;
        let z_q16 = global_macro_position_q16(z_mm)?;
        let (x0, x1, fraction_x) = global_sample_axis_q16(x_q16)?;
        let (z0, z1, fraction_z) = global_sample_axis_q16(z_q16)?;

        let top_left = self.macro_sample(MacroCoordinate::new(x0, z0))?;
        let top_right = self.macro_sample(MacroCoordinate::new(x1, z0))?;
        let bottom_left = self.macro_sample(MacroCoordinate::new(x0, z1))?;
        let bottom_right = self.macro_sample(MacroCoordinate::new(x1, z1))?;
        let nearest_x = if fraction_x >= (1_i64 << 15) { x1 } else { x0 };
        let nearest_z = if fraction_z >= (1_i64 << 15) { z1 } else { z0 };
        let mut sample = self.macro_sample(MacroCoordinate::new(nearest_x, nearest_z))?;

        sample.elevation_q16 = bilinear_interpolate_q16(
            i64::from(top_left.elevation_q16),
            i64::from(top_right.elevation_q16),
            i64::from(bottom_left.elevation_q16),
            i64::from(bottom_right.elevation_q16),
            fraction_x,
            fraction_z,
        ) as i32;
        sample.mountain_ridge_strength_q16 = bilinear_interpolate_q16(
            i64::from(top_left.mountain_ridge_strength_q16),
            i64::from(top_right.mountain_ridge_strength_q16),
            i64::from(bottom_left.mountain_ridge_strength_q16),
            i64::from(bottom_right.mountain_ridge_strength_q16),
            fraction_x,
            fraction_z,
        )
        .clamp(0, i64::from(u32::MAX)) as u32;
        sample.moisture_q16 = bilinear_interpolate_q16(
            i64::from(top_left.moisture_q16),
            i64::from(top_right.moisture_q16),
            i64::from(bottom_left.moisture_q16),
            i64::from(bottom_right.moisture_q16),
            fraction_x,
            fraction_z,
        )
        .clamp(0, i64::from(u32::MAX)) as u32;
        sample.shoreline_strength_q16 = bilinear_interpolate_q16(
            i64::from(top_left.shoreline_strength_q16),
            i64::from(top_right.shoreline_strength_q16),
            i64::from(bottom_left.shoreline_strength_q16),
            i64::from(bottom_right.shoreline_strength_q16),
            fraction_x,
            fraction_z,
        )
        .clamp(0, i64::from(u16::MAX)) as u16;

        Some(sample)
    }

    fn macro_sample(&mut self, coordinate: MacroCoordinate) -> Option<LocalSurfaceSample> {
        if let Some(sample) = self.macro_samples.get(&coordinate) {
            return Some(*sample);
        }

        let terrain_sample =
            terrain::sample_surface(self.world_seed, self.ruleset_version, coordinate)?;
        let climate_sample =
            climate::sample_surface(self.world_seed, self.ruleset_version, coordinate)?;
        let shoreline = coast::sample_surface(self.world_seed, self.ruleset_version, coordinate)?;
        let water = if !terrain_sample.is_land() {
            SurfaceWaterFeature::Ocean
        } else if waterbodies::sample_surface(self.world_seed, self.ruleset_version, coordinate)
            .is_some()
        {
            SurfaceWaterFeature::Lake
        } else {
            SurfaceWaterFeature::Land
        };
        let shoreline_mask = shoreline.opposite_terrain_mask();
        let sample = LocalSurfaceSample {
            biome: climate_sample.biome(),
            water,
            elevation_q16: terrain_sample.elevation_q16(),
            mountain_ridge_strength_q16: terrain_sample.mountain_ridge_strength_q16(),
            moisture_q16: climate_sample.moisture_q16(),
            shoreline_mask,
            shoreline_strength_q16: if shoreline_mask == 0 { 0 } else { u16::MAX },
            mountain_barrier: terrain_sample.is_mountain_barrier(),
            river_width: None,
        };

        if self.macro_samples.len() >= MAX_GLOBAL_MACRO_SAMPLE_CACHE {
            if let Some(expired) = self.macro_sample_order.pop_front() {
                self.macro_samples.remove(&expired);
            }
        }
        self.macro_samples.insert(coordinate, sample);
        self.macro_sample_order.push_back(coordinate);
        Some(sample)
    }

    fn river_width_at_global_position(&mut self, x_mm: i64, z_mm: i64) -> Option<RiverWidthClass> {
        let tile_x = x_mm.div_euclid(LOCAL_SURFACE_TILE_SIZE_MM);
        let tile_z = z_mm.div_euclid(LOCAL_SURFACE_TILE_SIZE_MM);
        let tile_key = (tile_x, tile_z);
        if let Some(width) = self.river_tiles.get(&tile_key) {
            return *width;
        }

        let center_x_mm = tile_x
            .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
            .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
        let center_z_mm = tile_z
            .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
            .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
        let width = if self
            .macro_surface_at_global_position(center_x_mm, center_z_mm)
            .is_some_and(|sample| sample.water == SurfaceWaterFeature::Land)
        {
            let position = RiverPosition {
                x_q16: global_macro_position_q16(center_x_mm)?,
                y_q16: global_macro_position_q16(center_z_mm)?,
            };
            let query_x = position
                .x_q16
                .div_euclid(RIVER_POSITION_SCALE)
                .div_euclid(watershed::WATERSHED_CELL_SAMPLES);
            let query_z = position
                .y_q16
                .div_euclid(RIVER_POSITION_SCALE)
                .div_euclid(watershed::WATERSHED_CELL_SAMPLES);
            let query_cell = watershed::cell_center(query_x, query_z)?;
            if !self.river_geometry_query_cells.contains(&query_cell) {
                if self.river_geometry_query_cells.len() >= MAX_GLOBAL_RIVER_GEOMETRY_QUERY_CELLS {
                    self.river_geometry.clear();
                    self.river_geometry_query_cells.clear();
                }
                self.river_geometry_query_cells.insert(query_cell);
            }
            self.river_geometry
                .segments_near(self.world_seed, self.ruleset_version, position)
                .iter()
                .filter(|segment| segment.contains_position(position))
                .map(|segment| segment.width_class())
                .max_by_key(|width| width_rank(*width))
        } else {
            None
        };

        if self.river_tiles.len() >= MAX_GLOBAL_RIVER_TILE_CACHE {
            if let Some(expired) = self.river_tile_order.pop_front() {
                self.river_tiles.remove(&expired);
            }
        }
        self.river_tiles.insert(tile_key, width);
        self.river_tile_order.push_back(tile_key);
        width
    }
}

fn global_macro_position_q16(position_mm: i64) -> Option<i64> {
    let offset_mm = i128::from(position_mm).checked_sub(i128::from(MACRO_SAMPLE_SPACING_MM / 2))?;
    i64::try_from(
        offset_mm.checked_mul(i128::from(RIVER_POSITION_SCALE))?
            / i128::from(MACRO_SAMPLE_SPACING_MM),
    )
    .ok()
}

fn global_sample_axis_q16(position_q16: i64) -> Option<(i64, i64, i64)> {
    let lower = position_q16.div_euclid(RIVER_POSITION_SCALE);
    Some((
        lower,
        lower.checked_add(1)?,
        position_q16.rem_euclid(RIVER_POSITION_SCALE),
    ))
}

/// Sample calibrated continuous surface height at an absolute global X/Z position.
///
/// This uses the same bilinear macro-terrain interpolation as local surface
/// projections, without constructing a full LocalSurfaceMap or querying rivers,
/// climate, and shoreline geometry. Below-sea-level ocean bathymetry remains
/// uncalibrated and therefore returns None.
pub fn sample_surface_height_above_sea_level_mm(
    world_seed: u64,
    ruleset_version: u32,
    x_mm: i64,
    z_mm: i64,
) -> Option<i64> {
    let x_q16 = global_macro_position_q16(x_mm)?;
    let z_q16 = global_macro_position_q16(z_mm)?;
    let (x0, x1, fraction_x) = global_sample_axis_q16(x_q16)?;
    let (z0, z1, fraction_z) = global_sample_axis_q16(z_q16)?;

    let top_left =
        terrain::sample_surface(world_seed, ruleset_version, MacroCoordinate::new(x0, z0))?;
    let top_right =
        terrain::sample_surface(world_seed, ruleset_version, MacroCoordinate::new(x1, z0))?;
    let bottom_left =
        terrain::sample_surface(world_seed, ruleset_version, MacroCoordinate::new(x0, z1))?;
    let bottom_right =
        terrain::sample_surface(world_seed, ruleset_version, MacroCoordinate::new(x1, z1))?;
    let elevation_q16 = bilinear_interpolate_q16(
        i64::from(top_left.elevation_q16()),
        i64::from(top_right.elevation_q16()),
        i64::from(bottom_left.elevation_q16()),
        i64::from(bottom_right.elevation_q16()),
        fraction_x,
        fraction_z,
    ) as i32;

    terrain::surface_height_above_sea_level_mm(elevation_q16)
}


/// A broad macro sample grid plus a tile-resolution river footprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSurfaceMap {
    anchor: MacroCoordinate,
    offset_x_mm: i64,
    offset_z_mm: i64,
    center_x_q16: i64,
    center_y_q16: i64,
    world_seed: u64,
    ruleset_version: u32,
    radius_x_q16: i64,
    radius_y_q16: i64,
    sample_origin_x: i64,
    sample_origin_y: i64,
    tile_width: u16,
    tile_height: u16,
    sample_width: u16,
    sample_height: u16,
    samples: Vec<LocalSurfaceSample>,
    river_tiles: Vec<Option<RiverWidthClass>>,
}

impl LocalSurfaceMap {
    /// Sample the fixed-metric physical extent implied by the requested local-map dimensions.
    ///
    /// Every local tile represents exactly 4 × 4 metres. The map is centred on
    /// its macro anchor; dimensions determine its physical extent independently
    /// of the location's separate placement/clearance footprint metadata.
    ///
    /// Broad terrain is sampled on the integer macro lattice covering that
    /// extent, then interpolated at metric tile centres. River geometry is
    /// queried at those same centres.
    pub fn sample_location(
        world_seed: u64,
        ruleset_version: u32,
        anchor: MacroCoordinate,
        tile_width: u16,
        tile_height: u16,
    ) -> Option<Self> {
        Self::sample_location_with_offset(
            world_seed,
            ruleset_version,
            anchor,
            tile_width,
            tile_height,
            0,
            0,
        )
    }

    /// Sample a local surface map at a metric offset from its owning location anchor.
    pub fn sample_location_with_offset(
        world_seed: u64,
        ruleset_version: u32,
        anchor: MacroCoordinate,
        tile_width: u16,
        tile_height: u16,
        offset_x_mm: i64,
        offset_z_mm: i64,
    ) -> Option<Self> {
        if anchor.stratum != 0
            || tile_width == 0
            || tile_height == 0
            || tile_width > MAX_LOCAL_MAP_DIMENSION
            || tile_height > MAX_LOCAL_MAP_DIMENSION
        {
            return None;
        }

        let scale = i128::from(RIVER_POSITION_SCALE);
        let spacing = i128::from(MACRO_SAMPLE_SPACING_MM);
        let center_x_q16 =
            i64::try_from(i128::from(anchor.x) * scale + i128::from(offset_x_mm) * scale / spacing)
                .ok()?;
        let center_y_q16 =
            i64::try_from(i128::from(anchor.y) * scale + i128::from(offset_z_mm) * scale / spacing)
                .ok()?;
        let radius_x_q16 = i64::from(tile_width).checked_mul(RIVER_POSITION_SCALE)? / 16;
        let radius_y_q16 = i64::from(tile_height).checked_mul(RIVER_POSITION_SCALE)? / 16;
        let x_coordinates = sample_axis(center_x_q16, radius_x_q16)?;
        let y_coordinates = sample_axis(center_y_q16, radius_y_q16)?;
        let sample_origin_x = *x_coordinates.first()?;
        let sample_origin_y = *y_coordinates.first()?;
        let sample_width = u16::try_from(x_coordinates.len()).ok()?;
        let sample_height = u16::try_from(y_coordinates.len()).ok()?;
        let mut samples = Vec::with_capacity(x_coordinates.len() * y_coordinates.len());

        for y in &y_coordinates {
            for x in &x_coordinates {
                let coordinate = MacroCoordinate::new(*x, *y);
                let terrain_sample =
                    terrain::sample_surface(world_seed, ruleset_version, coordinate)?;
                let climate_sample =
                    climate::sample_surface(world_seed, ruleset_version, coordinate)?;
                let shoreline_sample =
                    super::coast::sample_surface(world_seed, ruleset_version, coordinate)?;
                let water = if !terrain_sample.is_land() {
                    SurfaceWaterFeature::Ocean
                } else if waterbodies::sample_surface(world_seed, ruleset_version, coordinate)
                    .is_some()
                {
                    SurfaceWaterFeature::Lake
                } else {
                    SurfaceWaterFeature::Land
                };

                let shoreline_mask = shoreline_sample.opposite_terrain_mask();
                samples.push(LocalSurfaceSample {
                    biome: climate_sample.biome(),
                    water,
                    elevation_q16: terrain_sample.elevation_q16(),
                    mountain_ridge_strength_q16: terrain_sample.mountain_ridge_strength_q16(),
                    moisture_q16: climate_sample.moisture_q16(),
                    shoreline_mask,
                    shoreline_strength_q16: if shoreline_mask == 0 { 0 } else { u16::MAX },
                    mountain_barrier: terrain_sample.is_mountain_barrier(),
                    river_width: None,
                });
            }
        }

        let tile_count = usize::from(tile_width) * usize::from(tile_height);
        let mut result = Self {
            anchor,
            offset_x_mm,
            offset_z_mm,
            center_x_q16,
            center_y_q16,
            world_seed,
            ruleset_version,
            radius_x_q16,
            radius_y_q16,
            sample_origin_x,
            sample_origin_y,
            tile_width,
            tile_height,
            sample_width,
            sample_height,
            samples,
            river_tiles: vec![None; tile_count],
        };

        let mut river_cache = RiverGeometryCache::default();
        for tile_y in 0..tile_height {
            for tile_x in 0..tile_width {
                let Some(base_sample) = result.macro_sample_at_tile(tile_x, tile_y) else {
                    continue;
                };
                if base_sample.water != SurfaceWaterFeature::Land {
                    continue;
                }

                let position = tile_center_position(
                    center_x_q16,
                    center_y_q16,
                    tile_x,
                    tile_y,
                    tile_width,
                    tile_height,
                )?;
                let segments = river_cache.segments_near(world_seed, ruleset_version, position);
                let width = segments
                    .iter()
                    .filter(|segment| segment.contains_position(position))
                    .map(|segment| segment.width_class())
                    .max_by_key(|width| width_rank(*width));
                if let Some(width) = width {
                    let index = usize::from(tile_y) * usize::from(tile_width) + usize::from(tile_x);
                    result.river_tiles[index] = Some(width);
                }
            }
        }

        Some(result)
    }

    pub const fn anchor(&self) -> MacroCoordinate {
        self.anchor
    }

    pub const fn world_seed(&self) -> u64 {
        self.world_seed
    }

    pub const fn ruleset_version(&self) -> u32 {
        self.ruleset_version
    }

    pub const fn dimensions(&self) -> (u16, u16) {
        (self.tile_width, self.tile_height)
    }

    /// Exact physical width and depth of this transitional local surface map.
    pub const fn physical_extent_mm(&self) -> (i64, i64) {
        (
            self.tile_width as i64 * LOCAL_SURFACE_TILE_SIZE_MM,
            self.tile_height as i64 * LOCAL_SURFACE_TILE_SIZE_MM,
        )
    }

    /// Resolve global horizontal X/Z for a continuous offset inside this map's
    /// inclusive rectangle. This does not infer an elevation over uncalibrated water;
    /// use the calibrated surface-position helper when a physical Y coordinate is needed.
    pub fn global_horizontal_position_at_map_offset_mm(
        &self,
        offset_x_mm: i64,
        offset_z_mm: i64,
    ) -> Option<(i64, i64)> {
        let (width_mm, height_mm) = self.physical_extent_mm();
        if offset_x_mm < 0 || offset_z_mm < 0 || offset_x_mm > width_mm || offset_z_mm > height_mm {
            return None;
        }
        self.unbounded_global_horizontal_position_at_map_offset_mm(offset_x_mm, offset_z_mm)
    }

    /// Resolve a signed map offset to global X/Z without restricting it to the
    /// original local-map rectangle. The origin remains the persisted location
    /// anchor plus this area's metric offset; callers must enforce a bounded
    /// runtime coordinate range.
    pub fn unbounded_global_horizontal_position_at_map_offset_mm(
        &self,
        offset_x_mm: i64,
        offset_z_mm: i64,
    ) -> Option<(i64, i64)> {
        let (width_mm, height_mm) = self.physical_extent_mm();
        let anchor = self.anchor.surface_reference_position()?;
        let delta_x_mm = offset_x_mm.checked_sub(width_mm / 2)?;
        let delta_z_mm = offset_z_mm.checked_sub(height_mm / 2)?;
        let x_mm = i64::try_from(
            i128::from(anchor.x_mm) + i128::from(self.offset_x_mm) + i128::from(delta_x_mm),
        )
        .ok()?;
        let z_mm = i64::try_from(
            i128::from(anchor.z_mm) + i128::from(self.offset_z_mm) + i128::from(delta_z_mm),
        )
        .ok()?;
        Some((x_mm, z_mm))
    }

    /// Return the global horizontal position of a local tile centre, including
    /// water tiles for which physical surface elevation is not yet calibrated.
    pub fn global_horizontal_position_at_tile_center(
        &self,
        tile_x: u16,
        tile_y: u16,
    ) -> Option<(i64, i64)> {
        if tile_x >= self.tile_width || tile_y >= self.tile_height {
            return None;
        }
        let offset_x_mm = i64::from(tile_x)
            .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
            .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
        let offset_z_mm = i64::from(tile_y)
            .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
            .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
        self.global_horizontal_position_at_map_offset_mm(offset_x_mm, offset_z_mm)
    }

    pub fn global_position_at_map_offset_mm(
        &self,
        offset_x_mm: i64,
        offset_z_mm: i64,
    ) -> Option<GlobalSpatialPosition> {
        let (x_mm, z_mm) =
            self.global_horizontal_position_at_map_offset_mm(offset_x_mm, offset_z_mm)?;
        let (width_mm, height_mm) = self.physical_extent_mm();
        let delta_x_mm = offset_x_mm.checked_sub(width_mm / 2)?;
        let delta_z_mm = offset_z_mm.checked_sub(height_mm / 2)?;

        let x_q16 = i64::try_from(
            i128::from(self.center_x_q16)
                + i128::from(delta_x_mm) * i128::from(RIVER_POSITION_SCALE)
                    / i128::from(MACRO_SAMPLE_SPACING_MM),
        )
        .ok()?;
        let z_q16 = i64::try_from(
            i128::from(self.center_y_q16)
                + i128::from(delta_z_mm) * i128::from(RIVER_POSITION_SCALE)
                    / i128::from(MACRO_SAMPLE_SPACING_MM),
        )
        .ok()?;
        let sample = self.sample_at_geography_position(x_q16, z_q16)?;
        let y_mm = sample.height_above_sea_level_mm()?;

        Some(GlobalSpatialPosition { x_mm, y_mm, z_mm })
    }

    /// Sample the continuous local projection at an arbitrary metric map offset.
    ///
    /// Broad terrain and climate fields are bilinearly interpolated from the
    /// shared macro lattice. River classification follows the containing
    /// four-metre local tile, matching the transitional local-map contract.
    pub fn sample_at_map_offset_mm(
        &self,
        offset_x_mm: i64,
        offset_z_mm: i64,
    ) -> Option<LocalSurfaceSample> {
        let (width_mm, height_mm) = self.physical_extent_mm();
        if offset_x_mm < 0 || offset_z_mm < 0 || offset_x_mm > width_mm || offset_z_mm > height_mm {
            return None;
        }

        let x_q16 = i64::try_from(
            i128::from(self.center_x_q16)
                + i128::from(offset_x_mm - width_mm / 2) * i128::from(RIVER_POSITION_SCALE)
                    / i128::from(MACRO_SAMPLE_SPACING_MM),
        )
        .ok()?;
        let z_q16 = i64::try_from(
            i128::from(self.center_y_q16)
                + i128::from(offset_z_mm - height_mm / 2) * i128::from(RIVER_POSITION_SCALE)
                    / i128::from(MACRO_SAMPLE_SPACING_MM),
        )
        .ok()?;
        let mut sample = self.sample_at_geography_position(x_q16, z_q16)?;

        let tile_x =
            (offset_x_mm / LOCAL_SURFACE_TILE_SIZE_MM).min(i64::from(self.tile_width - 1)) as usize;
        let tile_y = (offset_z_mm / LOCAL_SURFACE_TILE_SIZE_MM).min(i64::from(self.tile_height - 1))
            as usize;
        let tile_index = tile_y
            .checked_mul(usize::from(self.tile_width))?
            .checked_add(tile_x)?;
        if let Some(width) = self.river_tiles.get(tile_index).copied().flatten() {
            sample.water = SurfaceWaterFeature::Lake;
            sample.river_width = Some(width);
        }

        Some(sample)
    }

    /// Return the exact global position of a local tile centre.
    pub fn global_position_at_tile_center(
        &self,
        tile_x: u16,
        tile_y: u16,
    ) -> Option<GlobalSpatialPosition> {
        if tile_x >= self.tile_width || tile_y >= self.tile_height {
            return None;
        }
        let offset_x_mm = i64::from(tile_x)
            .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
            .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
        let offset_z_mm = i64::from(tile_y)
            .checked_mul(LOCAL_SURFACE_TILE_SIZE_MM)?
            .checked_add(LOCAL_SURFACE_TILE_SIZE_MM / 2)?;
        self.global_position_at_map_offset_mm(offset_x_mm, offset_z_mm)
    }

    /// Resolve a global X/Z position into the map-centred projection without
    /// restricting it to this map's physical rectangle.
    ///
    /// This is intended for projecting globally reconstructed chunk geometry into
    /// the same coordinate frame as the transitional map. Gameplay placement and
    /// bounded local-map queries should use
    /// [`map_offset_mm_at_global_position`] instead.
    pub fn unbounded_map_offset_mm_at_global_position(
        &self,
        position: GlobalSpatialPosition,
    ) -> Option<(i64, i64)> {
        let (width_mm, height_mm) = self.physical_extent_mm();
        let anchor = self.anchor.surface_reference_position()?;
        let offset_x_mm = position
            .x_mm
            .checked_sub(anchor.x_mm)?
            .checked_sub(self.offset_x_mm)?
            .checked_add(width_mm / 2)?;
        let offset_z_mm = position
            .z_mm
            .checked_sub(anchor.z_mm)?
            .checked_sub(self.offset_z_mm)?
            .checked_add(height_mm / 2)?;
        Some((offset_x_mm, offset_z_mm))
    }

    /// Resolve a global surface position to its continuous offset from this map's
    /// minimum X/Z corner. The global Y value is preserved by the caller and does
    /// not select a horizontal map coordinate. Positions outside the inclusive
    /// map rectangle are rejected.
    pub fn map_offset_mm_at_global_position(
        &self,
        position: GlobalSpatialPosition,
    ) -> Option<(i64, i64)> {
        let (width_mm, height_mm) = self.physical_extent_mm();
        let (offset_x_mm, offset_z_mm) =
            self.unbounded_map_offset_mm_at_global_position(position)?;
        if offset_x_mm < 0 || offset_z_mm < 0 || offset_x_mm > width_mm || offset_z_mm > height_mm {
            return None;
        }
        Some((offset_x_mm, offset_z_mm))
    }

    /// Resolve a global position to the local tile containing its horizontal location.
    /// Positions on the inclusive maximum map edge resolve to the final tile.
    pub fn tile_for_global_position(
        &self,
        position: GlobalSpatialPosition,
    ) -> Option<LocalSurfaceTile> {
        let (offset_x_mm, offset_z_mm) = self.map_offset_mm_at_global_position(position)?;
        Some(LocalSurfaceTile {
            x: u16::try_from(
                (offset_x_mm / LOCAL_SURFACE_TILE_SIZE_MM).min(i64::from(self.tile_width - 1)),
            )
            .ok()?,
            y: u16::try_from(
                (offset_z_mm / LOCAL_SURFACE_TILE_SIZE_MM).min(i64::from(self.tile_height - 1)),
            )
            .ok()?,
        })
    }

    /// Project the first route segment leaving this location onto its actual metric map edge.
    ///
    /// Route paths are stored from endpoint A to endpoint B. The supplied endpoint
    /// must match this surface map's persisted location anchor; legacy or malformed
    /// paths safely fall back to their older compass-heading placement.
    pub fn route_edge(
        &self,
        path: &[MacroCoordinate],
        from_anchor_a: bool,
    ) -> Option<LocalSurfaceEdge> {
        if self.radius_x_q16 == 0
            || self.radius_y_q16 == 0
            || self.offset_x_mm != 0
            || self.offset_z_mm != 0
        {
            return None;
        }
        let endpoint = if from_anchor_a {
            path.first().copied()?
        } else {
            path.last().copied()?
        };
        if endpoint != self.anchor {
            return None;
        }
        let next = if from_anchor_a {
            path.iter().copied().find(|point| *point != self.anchor)?
        } else {
            path.iter()
                .rev()
                .copied()
                .find(|point| *point != self.anchor)?
        };
        let dx = i128::from(next.x) - i128::from(self.anchor.x);
        let dy = i128::from(next.y) - i128::from(self.anchor.y);
        let abs_dx = dx.abs();
        let abs_dy = dy.abs();
        if abs_dx == 0 && abs_dy == 0 {
            return None;
        }

        let radius_x = i128::from(self.radius_x_q16);
        let radius_y = i128::from(self.radius_y_q16);
        // Compare ray parameters without division. Exact corner hits resolve to
        // the east/west side, matching the existing compass-heading tie-break.
        let hits_vertical_edge = radius_x * abs_dy <= radius_y * abs_dx;
        if hits_vertical_edge {
            Some(LocalSurfaceEdge {
                side: if dx > 0 {
                    LocalSurfaceEdgeSide::East
                } else {
                    LocalSurfaceEdgeSide::West
                },
                offset_q16: normalized_edge_offset_q16(dy * radius_x, abs_dx, self.radius_y_q16)?,
            })
        } else {
            Some(LocalSurfaceEdge {
                side: if dy > 0 {
                    LocalSurfaceEdgeSide::South
                } else {
                    LocalSurfaceEdgeSide::North
                },
                offset_q16: normalized_edge_offset_q16(dx * radius_y, abs_dy, self.radius_x_q16)?,
            })
        }
    }

    /// Convert an exact global Q16 geography position to the local tile containing it.
    /// Positions outside the metric map bounds are rejected rather than clamped to an edge.
    pub fn tile_for_position(&self, position: RiverPosition) -> Option<LocalSurfaceTile> {
        Some(LocalSurfaceTile {
            x: coordinate_to_tile(
                position.x_q16,
                self.center_x_q16,
                self.radius_x_q16,
                self.tile_width,
            )?,
            y: coordinate_to_tile(
                position.y_q16,
                self.center_y_q16,
                self.radius_y_q16,
                self.tile_height,
            )?,
        })
    }

    /// Dimensions of the bounded underlying macro-sample grid.
    pub const fn sample_dimensions(&self) -> (u16, u16) {
        (self.sample_width, self.sample_height)
    }

    /// Return the broad terrain and any local river channel covering one tile.
    ///
    /// Continuous environmental fields are bilinearly interpolated from the
    /// bounded macro grid. Biome, water classification, directional shoreline
    /// mask, mountain-barrier flag, and river width remain nearest-sample data.
    pub fn sample_at_tile(&self, tile_x: u16, tile_y: u16) -> Option<LocalSurfaceSample> {
        if tile_x >= self.tile_width || tile_y >= self.tile_height {
            return None;
        }
        let position = tile_center_position(
            self.center_x_q16,
            self.center_y_q16,
            tile_x,
            tile_y,
            self.tile_width,
            self.tile_height,
        )?;
        let mut sample = self.sample_at_geography_position(position.x_q16, position.y_q16)?;

        let index = usize::from(tile_y) * usize::from(self.tile_width) + usize::from(tile_x);
        if let Some(width) = self.river_tiles.get(index).copied().flatten() {
            sample.water = SurfaceWaterFeature::Lake;
            sample.river_width = Some(width);
        }
        Some(sample)
    }

    fn sample_at_geography_position(
        &self,
        position_x_q16: i64,
        position_y_q16: i64,
    ) -> Option<LocalSurfaceSample> {
        let (x0, x1, fraction_x) =
            sample_grid_position_q16(position_x_q16, self.sample_origin_x, self.sample_width)?;
        let (y0, y1, fraction_y) =
            sample_grid_position_q16(position_y_q16, self.sample_origin_y, self.sample_height)?;
        let top_left = self.grid_sample(x0, y0)?;
        let top_right = self.grid_sample(x1, y0)?;
        let bottom_left = self.grid_sample(x0, y1)?;
        let bottom_right = self.grid_sample(x1, y1)?;
        let nearest_x = if fraction_x >= (1_i64 << 15) { x1 } else { x0 };
        let nearest_y = if fraction_y >= (1_i64 << 15) { y1 } else { y0 };
        let mut sample = self.grid_sample(nearest_x, nearest_y)?;

        sample.elevation_q16 = bilinear_interpolate_q16(
            i64::from(top_left.elevation_q16),
            i64::from(top_right.elevation_q16),
            i64::from(bottom_left.elevation_q16),
            i64::from(bottom_right.elevation_q16),
            fraction_x,
            fraction_y,
        ) as i32;
        sample.mountain_ridge_strength_q16 = bilinear_interpolate_q16(
            i64::from(top_left.mountain_ridge_strength_q16),
            i64::from(top_right.mountain_ridge_strength_q16),
            i64::from(bottom_left.mountain_ridge_strength_q16),
            i64::from(bottom_right.mountain_ridge_strength_q16),
            fraction_x,
            fraction_y,
        )
        .clamp(0, i64::from(u32::MAX)) as u32;
        sample.moisture_q16 = bilinear_interpolate_q16(
            i64::from(top_left.moisture_q16),
            i64::from(top_right.moisture_q16),
            i64::from(bottom_left.moisture_q16),
            i64::from(bottom_right.moisture_q16),
            fraction_x,
            fraction_y,
        )
        .clamp(0, i64::from(u32::MAX)) as u32;
        sample.shoreline_strength_q16 = bilinear_interpolate_q16(
            i64::from(top_left.shoreline_strength_q16),
            i64::from(top_right.shoreline_strength_q16),
            i64::from(bottom_left.shoreline_strength_q16),
            i64::from(bottom_right.shoreline_strength_q16),
            fraction_x,
            fraction_y,
        )
        .clamp(0, i64::from(u16::MAX)) as u16;

        Some(sample)
    }

    fn grid_sample(&self, x: usize, y: usize) -> Option<LocalSurfaceSample> {
        self.samples
            .get(
                y.checked_mul(usize::from(self.sample_width))?
                    .checked_add(x)?,
            )
            .copied()
    }

    fn macro_sample_at_tile(&self, tile_x: u16, tile_y: u16) -> Option<LocalSurfaceSample> {
        if tile_x >= self.tile_width || tile_y >= self.tile_height {
            return None;
        }
        let position = tile_center_position(
            self.center_x_q16,
            self.center_y_q16,
            tile_x,
            tile_y,
            self.tile_width,
            self.tile_height,
        )?;
        let (x0, x1, fraction_x) =
            sample_grid_position_q16(position.x_q16, self.sample_origin_x, self.sample_width)?;
        let (y0, y1, fraction_y) =
            sample_grid_position_q16(position.y_q16, self.sample_origin_y, self.sample_height)?;
        self.grid_sample(
            if fraction_x >= (1_i64 << 15) { x1 } else { x0 },
            if fraction_y >= (1_i64 << 15) { y1 } else { y0 },
        )
    }
}

fn tile_center_position(
    center_x_q16: i64,
    center_y_q16: i64,
    tile_x: u16,
    tile_y: u16,
    tile_width: u16,
    tile_height: u16,
) -> Option<RiverPosition> {
    let x_offset_numerator = i128::from(tile_x) * 2 + 1 - i128::from(tile_width);
    let y_offset_numerator = i128::from(tile_y) * 2 + 1 - i128::from(tile_height);
    let units_per_sixteenth_sample = i128::from(RIVER_POSITION_SCALE / 16);
    Some(RiverPosition {
        x_q16: i64::try_from(
            i128::from(center_x_q16) + x_offset_numerator * units_per_sixteenth_sample,
        )
        .ok()?,
        y_q16: i64::try_from(
            i128::from(center_y_q16) + y_offset_numerator * units_per_sixteenth_sample,
        )
        .ok()?,
    })
}

fn normalized_edge_offset_q16(
    offset_numerator: i128,
    step_denominator: i128,
    radius_q16: i64,
) -> Option<u16> {
    if step_denominator <= 0 || radius_q16 <= 0 {
        return None;
    }
    let radius = i128::from(radius_q16);
    let denominator = step_denominator.checked_mul(radius)?.checked_mul(2)?;
    let numerator = offset_numerator.checked_add(step_denominator.checked_mul(radius)?)?;
    let scaled = numerator.checked_mul(i128::from(u16::MAX))? / denominator;
    u16::try_from(scaled.clamp(0, i128::from(u16::MAX))).ok()
}

fn coordinate_to_tile(
    position_q16: i64,
    center_q16: i64,
    radius_q16: i64,
    dimension: u16,
) -> Option<u16> {
    if dimension == 0 {
        return None;
    }
    let center = i128::from(center_q16);
    let radius_q16 = i128::from(radius_q16);
    if radius_q16 == 0 {
        return (i128::from(position_q16) == center).then_some(dimension / 2);
    }
    let minimum = center.checked_sub(radius_q16)?;
    let maximum = center.checked_add(radius_q16)?;
    let position = i128::from(position_q16);
    if position < minimum || position > maximum {
        return None;
    }
    let span = radius_q16.checked_mul(2)?;
    let tile = position
        .checked_sub(minimum)?
        .checked_mul(i128::from(dimension))?
        / span;
    u16::try_from(tile.clamp(0, i128::from(dimension - 1))).ok()
}

/// Map a metric tile centre to the continuous macro-sample grid in Q16.
fn sample_grid_position_q16(
    position_q16: i64,
    sample_origin: i64,
    sample_dimension: u16,
) -> Option<(usize, usize, i64)> {
    if sample_dimension == 0 {
        return None;
    }
    if sample_dimension == 1 {
        return Some((0, 0, 0));
    }

    let scale = i128::from(RIVER_POSITION_SCALE);
    let relative_q16 =
        i128::from(position_q16).checked_sub(i128::from(sample_origin).checked_mul(scale)?)?;
    let maximum = i128::from(sample_dimension - 1).checked_mul(scale)?;
    let position_q16 = relative_q16.clamp(0, maximum);
    let lower = usize::try_from(position_q16 / scale).ok()?;
    let upper = (lower + 1).min(usize::from(sample_dimension - 1));
    let fraction = i64::try_from(position_q16.rem_euclid(scale)).ok()?;
    Some((lower, upper, fraction))
}

fn interpolate_q16(from: i64, to: i64, fraction: i64) -> i64 {
    from + (to - from) * fraction / (1_i64 << 16)
}

fn bilinear_interpolate_q16(
    top_left: i64,
    top_right: i64,
    bottom_left: i64,
    bottom_right: i64,
    fraction_x: i64,
    fraction_y: i64,
) -> i64 {
    let top = interpolate_q16(top_left, top_right, fraction_x);
    let bottom = interpolate_q16(bottom_left, bottom_right, fraction_x);
    interpolate_q16(top, bottom, fraction_y)
}

fn width_rank(width: RiverWidthClass) -> u8 {
    match width {
        RiverWidthClass::Narrow => 0,
        RiverWidthClass::Medium => 1,
        RiverWidthClass::Wide => 2,
        RiverWidthClass::VeryWide => 3,
    }
}

fn sample_axis(center_q16: i64, radius_q16: i64) -> Option<Vec<i64>> {
    if radius_q16 < 0 {
        return None;
    }
    let scale = i128::from(RIVER_POSITION_SCALE);
    let center_q16 = i128::from(center_q16);
    let minimum_q16 = center_q16.checked_sub(i128::from(radius_q16))?;
    let maximum_q16 = center_q16.checked_add(i128::from(radius_q16))?;
    let minimum_sample = minimum_q16.div_euclid(scale);
    let maximum_floor = maximum_q16.div_euclid(scale);
    let maximum_sample = if maximum_q16.rem_euclid(scale) == 0 {
        maximum_floor
    } else {
        maximum_floor.checked_add(1)?
    };
    let count = maximum_sample.checked_sub(minimum_sample)?.checked_add(1)?;
    if count <= 0 || usize::try_from(count).ok()? > MAX_SAMPLES_PER_AXIS {
        return None;
    }

    (0..count)
        .map(|index| i64::try_from(minimum_sample.checked_add(index)?).ok())
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/local_surface.rs"]
mod tests;
