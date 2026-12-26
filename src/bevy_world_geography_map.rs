//! Geography-backed World Map presentation built from the renderer-neutral map view.
//!
//! The background is a bounded, deterministic cartographic rendering of the
//! world's generated terrain, climate, elevation, and surface water. It projects
//! the player's continuous position, known location anchors, and discovered
//! route geometry into a transient canvas.
//!
//! The terrain base may show generated geography beyond character knowledge;
//! labels and route strokes are strictly knowledge-gated by the view model.
//! This module never computes topology, travel eligibility, or discovery, and
//! it has no graph-layout or destination-card fallback.

use std::collections::HashSet;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::{Justify, LineBreak, TextLayout};
use bevy::ui::widget::NodeImageMode;

use crate::bevy_presentation;
use crate::bevy_world_map_viewport;
use crate::geography;
use crate::presentation::{WorldMapCrossingKind, WorldMapView};
use crate::spatial_character::BoundedLruCache;

/// Upper bound on the baked map texture's longer edge, in pixels.
/// Texture generation is limited to a bounded sample of the generated
/// macro-geography fields and route rasterization.
const MAX_MAP_TEXTURE_DIMENSION: u32 = 192;
/// Lower bound, so a small world or region doesn't collapse to a handful of
/// oversized pixels.
const MIN_MAP_TEXTURE_DIMENSION: u32 = 48;
/// Minimum world-space span (in macro samples) shown along either axis, so an
/// early-game map with one location still shows a sense of surrounding
/// generated landscape rather than a tight crop on a single pin.
const MIN_SPAN_SAMPLES: i64 = 192;
/// Margin added around the computed bounding box of the complete selected surface extent.
const MAP_PADDING_SAMPLES: i64 = 24;
/// On-screen logical pixels per baked texture pixel. The texture is
/// deliberately low-resolution (see above); this scales it back up for a
/// legible canvas without increasing texture-generation work.
const MAP_DISPLAY_SCALE: f32 = 6.0;
/// Bounded number of distinct baked textures retained at once. The World Map
/// is only rebuilt on navigation/state changes (see `render_spatial_screen`'s
/// `state.dirty` gate), so this only guards against repeated unrelated
/// rebuilds while the map stays open, not per-frame churn.
const TEXTURE_CACHE_CAPACITY: usize = 4;

/// Neutral margin/background for coordinates outside generated surface regions.
const OUTSIDE_MAP_COLOR: [u8; 4] = [26, 24, 22, 255];
const OCEAN_COLOR: [u8; 4] = [16, 26, 36, 255];
const LAKE_COLOR: [u8; 4] = [26, 44, 58, 255];
const RIVER_COLOR: [u8; 4] = [40, 70, 90, 255];
const UNRESOLVED_WATER_COLOR: [u8; 4] = [46, 56, 62, 255];
const COAST_COLOR: [u8; 4] = [146, 128, 98, 255];
const DESERT_COLOR: [u8; 4] = [124, 104, 72, 255];
const GRASSLAND_COLOR: [u8; 4] = [72, 84, 50, 255];
const TEMPERATE_FOREST_COLOR: [u8; 4] = [36, 58, 40, 255];
const TAIGA_COLOR: [u8; 4] = [34, 50, 54, 255];
const TUNDRA_COLOR: [u8; 4] = [94, 98, 88, 255];
const ALPINE_COLOR: [u8; 4] = [112, 106, 114, 255];
/// Multiplier applied to actual sampled mountain barriers so ranges read as
/// distinct landforms across the biome colours.
const MOUNTAIN_SHADE_FACTOR: f32 = 0.68;

const ROUTE_KNOWN_COLOR: [u8; 4] = [190, 150, 84, 255];
const ROUTE_INFERRED_COLOR: [u8; 4] = [150, 130, 98, 255];
const CROSSING_MOUNTAIN_COLOR: [u8; 4] = [198, 194, 200, 255];
const CROSSING_WATER_COLOR: [u8; 4] = [122, 178, 200, 255];
const CROSSING_OCEAN_COLOR: [u8; 4] = [92, 142, 170, 255];
const CROSSING_UNRESOLVED_COLOR: [u8; 4] = [170, 162, 142, 255];

/// Register the texture cache resource. Called once from `bevy_app::run`,
/// alongside `bevy_world_map_viewport::install`.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<WorldGeographyMapTextureCache>();
}

/// Bounded cache of map textures, keyed by generated surface-region extents,
/// stable location identities/anchors, and authoritative surface-route geometry.
/// Rebuilding is gated by `state.dirty` upstream; this additionally avoids
/// re-baking when a dirty rebuild was triggered by an unrelated state change.
#[derive(Resource)]
pub(crate) struct WorldGeographyMapTextureCache {
    entries: BoundedLruCache<WorldGeographyMapCacheKey, GeographyMapFrame>,
}

impl Default for WorldGeographyMapTextureCache {
    fn default() -> Self {
        Self {
            entries: BoundedLruCache::new(TEXTURE_CACHE_CAPACITY),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct WorldGeographyMapRouteCacheKey {
    id: String,
    from_id: u64,
    to_id: u64,
    path: Vec<(i64, i64)>,
    crossings: Vec<(i64, i64, u8)>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct WorldGeographyMapCacheKey {
    geography_seed: Option<u64>,
    geography_ruleset_version: u32,
    regions: Vec<(u64, i64, i64)>,
    anchors: Vec<(u64, i64, i64)>,
    player_position_mm: Option<(i64, i64)>,
    routes: Vec<WorldGeographyMapRouteCacheKey>,
}

/// A baked background texture plus the projection it was baked with, so
/// callers can place markers in the same pixel space without re-deriving it.
#[derive(Clone)]
struct GeographyMapFrame {
    handle: Handle<Image>,
    min_x: i64,
    min_y: i64,
    stride: i64,
    width: u32,
    height: u32,
}

/// Render a bounded geography map with direct labels for known locations.
/// The player marker is projected from the continuous global position. Unknown
/// locations and undiscovered routes are omitted; no graph or destination-card
/// fallback is provided.
pub(crate) fn render_world_geography_map(
    commands: &mut Commands,
    parent: Entity,
    view: &WorldMapView,
    images: &mut Assets<Image>,
    texture_cache: &mut WorldGeographyMapTextureCache,
) {
    bevy_world_map_viewport::spawn_world_map_view_controls(commands, parent);

    let Some(frame) = cached_or_built_frame(view, images, texture_cache) else {
        // Geography can be absent in legacy or incomplete world data. Keep
        // the modal functional without inventing a graph of destination cards.
        bevy_world_map_viewport::spawn_world_map_viewport(
            commands,
            parent,
            Vec2::splat(MIN_MAP_TEXTURE_DIMENSION as f32 * MAP_DISPLAY_SCALE),
            Vec2::ZERO,
        );
        return;
    };

    let canvas_size = Vec2::new(
        frame.width as f32 * MAP_DISPLAY_SCALE,
        frame.height as f32 * MAP_DISPLAY_SCALE,
    );
    let project = |anchor: (i64, i64)| -> Vec2 {
        Vec2::new(
            ((anchor.0 - frame.min_x) as f64 / frame.stride as f64) as f32 * MAP_DISPLAY_SCALE,
            ((anchor.1 - frame.min_y) as f64 / frame.stride as f64) as f32 * MAP_DISPLAY_SCALE,
        )
    };

    let current_location_center = view
        .player_position_mm
        .map(|position| project_global_position(&frame, position))
        .or_else(|| {
            view.current_location
                .as_ref()
                .and_then(|current| {
                    view.nodes
                        .iter()
                        .find(|node| node.location.id == current.id)
                })
                .and_then(|node| node.anchor)
                .map(project)
        })
        .unwrap_or_else(|| canvas_size * 0.5);

    let canvas = bevy_world_map_viewport::spawn_world_map_viewport(
        commands,
        parent,
        canvas_size,
        current_location_center,
    );

    let background = commands
        .spawn((
            Node {
                width: px(canvas_size.x),
                height: px(canvas_size.y),
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                ..default()
            },
            ImageNode {
                image: frame.handle.clone(),
                image_mode: NodeImageMode::Stretch,
                ..default()
            },
        ))
        .id();
    commands.entity(canvas).add_child(background);

    let current_id = view.current_location.as_ref().map(|location| location.id);
    for node in &view.nodes {
        let position = node
            .anchor
            .map(project)
            .or_else(|| (Some(node.location.id) == current_id).then_some(current_location_center));
        let Some(position) = position else {
            continue;
        };
        spawn_world_map_location_label(
            commands,
            canvas,
            &node.location.name,
            position,
            Some(node.location.id) == current_id,
        );
    }
    if let Some(position) = view.player_position_mm {
        spawn_world_map_player_marker(commands, canvas, project_global_position(&frame, position));
    }
}

fn project_global_position(frame: &GeographyMapFrame, position_mm: (i64, i64)) -> Vec2 {
    let spacing = geography::MACRO_SAMPLE_SPACING_MM as f64;
    let sample_x = (position_mm.0 as f64 - spacing * 0.5) / spacing;
    let sample_y = (position_mm.1 as f64 - spacing * 0.5) / spacing;
    Vec2::new(
        ((sample_x - frame.min_x as f64) / frame.stride as f64) as f32 * MAP_DISPLAY_SCALE,
        ((sample_y - frame.min_y as f64) / frame.stride as f64) as f32 * MAP_DISPLAY_SCALE,
    )
}

fn spawn_world_map_location_label(
    commands: &mut Commands,
    canvas: Entity,
    name: &str,
    anchor: Vec2,
    current: bool,
) {
    let width = (name.chars().count() as f32 * 8.0 + 12.0).clamp(54.0, 300.0);
    let label = commands
        .spawn((
            Text::new(name),
            Node {
                position_type: PositionType::Absolute,
                left: px(anchor.x - width * 0.5),
                top: px(anchor.y - if current { 32.0 } else { 24.0 }),
                width: px(width),
                height: px(22.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
            bevy_presentation::TextContent,
            TextFont::from_font_size(if current { 17.0 } else { 14.0 }),
            TextColor(if current {
                bevy_presentation::THEME_ACCENT
            } else {
                bevy_presentation::THEME_TEXT
            }),
        ))
        .id();
    commands.entity(canvas).add_child(label);
}

fn spawn_world_map_player_marker(commands: &mut Commands, canvas: Entity, position: Vec2) {
    let marker = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(position.x - 9.0),
                top: px(position.y - 9.0),
                width: px(18.0),
                height: px(18.0),
                border: UiRect::all(px(2.0)),
                border_radius: BorderRadius::MAX,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(bevy_presentation::THEME_ACCENT),
            BackgroundColor(bevy_presentation::THEME_SURFACE_STRONG),
        ))
        .id();
    commands.entity(canvas).add_child(marker);
    let center = commands
        .spawn((
            Node {
                width: px(6.0),
                height: px(6.0),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(bevy_presentation::THEME_ACCENT),
        ))
        .id();
    commands.entity(marker).add_child(center);
    let label = commands
        .spawn((
            Text::new("YOU"),
            Node {
                position_type: PositionType::Absolute,
                left: px(position.x + 10.0),
                top: px(position.y - 8.0),
                width: px(36.0),
                height: px(16.0),
                ..default()
            },
            bevy_presentation::TextContent,
            TextFont::from_font_size(12.0),
            TextColor(bevy_presentation::THEME_ACCENT),
        ))
        .id();
    commands.entity(canvas).add_child(label);
}

fn cached_or_built_frame(
    view: &WorldMapView,
    images: &mut Assets<Image>,
    texture_cache: &mut WorldGeographyMapTextureCache,
) -> Option<GeographyMapFrame> {
    let key = build_cache_key(view);
    if let Some(frame) = texture_cache.entries.get(&key) {
        return Some(frame.clone());
    }
    let frame = build_geography_texture(view, images)?;
    texture_cache.entries.insert(key, frame.clone());
    Some(frame)
}

fn build_cache_key(view: &WorldMapView) -> WorldGeographyMapCacheKey {
    let mut regions: Vec<(u64, i64, i64)> = view
        .surface_regions
        .iter()
        .map(|region| (region.region_id, region.origin_x, region.origin_y))
        .collect();
    regions.sort();

    let mut anchors: Vec<(u64, i64, i64)> = view
        .nodes
        .iter()
        .filter_map(|node| node.anchor.map(|(x, y)| (node.location.id, x, y)))
        .collect();
    anchors.sort();

    let mut routes = view
        .routes
        .iter()
        .map(|route| {
            let crossings = route
                .crossings
                .iter()
                .map(|crossing| {
                    (
                        crossing.x,
                        crossing.y,
                        crossing_kind_discriminant(crossing.kind),
                    )
                })
                .collect();
            WorldGeographyMapRouteCacheKey {
                id: route.id.clone(),
                from_id: route.from_id,
                to_id: route.to_id,
                path: route.path.clone(),
                crossings,
            }
        })
        .collect::<Vec<_>>();
    routes.sort();

    WorldGeographyMapCacheKey {
        geography_seed: view.geography_seed,
        geography_ruleset_version: view.geography_ruleset_version,
        regions,
        anchors,
        player_position_mm: view.player_position_mm,
        routes,
    }
}

fn crossing_kind_discriminant(kind: WorldMapCrossingKind) -> u8 {
    match kind {
        WorldMapCrossingKind::MountainPass => 0,
        WorldMapCrossingKind::River => 1,
        WorldMapCrossingKind::Lake => 2,
        WorldMapCrossingKind::Ocean => 3,
        WorldMapCrossingKind::UnresolvedWater => 4,
    }
}

/// Bake a bounded sample of the complete generated surface geography and routes.
/// Returns `None` only when no generated surface region or usable position exists.
fn build_geography_texture(
    view: &WorldMapView,
    images: &mut Assets<Image>,
) -> Option<GeographyMapFrame> {
    let anchors: Vec<(i64, i64)> = view.nodes.iter().filter_map(|node| node.anchor).collect();
    if anchors.is_empty() && view.surface_regions.is_empty() && view.player_position_mm.is_none() {
        return None;
    }

    let mut min_x = i64::MAX;
    let mut max_x = i64::MIN;
    let mut min_y = i64::MAX;
    let mut max_y = i64::MIN;
    let mut extend = |x: i64, y: i64| {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    };
    for &(x, y) in &anchors {
        extend(x, y);
    }
    if let Some((x_mm, z_mm)) = view.player_position_mm {
        let spacing = geography::MACRO_SAMPLE_SPACING_MM;
        extend(
            (x_mm - spacing / 2).div_euclid(spacing),
            (z_mm - spacing / 2).div_euclid(spacing),
        );
    }
    for route in &view.routes {
        for &(x, y) in &route.path {
            extend(x, y);
        }
    }
    let region_span = i64::from(geography::REGION_SAMPLE_RESOLUTION);
    for region in &view.surface_regions {
        extend(region.origin_x, region.origin_y);
        extend(region.origin_x + region_span, region.origin_y + region_span);
    }

    min_x -= MAP_PADDING_SAMPLES;
    min_y -= MAP_PADDING_SAMPLES;
    max_x += MAP_PADDING_SAMPLES;
    max_y += MAP_PADDING_SAMPLES;

    let center_x = (min_x + max_x) / 2;
    let center_y = (min_y + max_y) / 2;
    let span_x = (max_x - min_x).max(MIN_SPAN_SAMPLES);
    let span_y = (max_y - min_y).max(MIN_SPAN_SAMPLES);
    let min_x = center_x - span_x / 2;
    let min_y = center_y - span_y / 2;

    let stride = (span_x.max(span_y) as f64 / f64::from(MAX_MAP_TEXTURE_DIMENSION))
        .ceil()
        .max(1.0) as i64;
    let width = ((span_x / stride).max(1) as u32)
        .clamp(MIN_MAP_TEXTURE_DIMENSION, MAX_MAP_TEXTURE_DIMENSION);
    let height = ((span_y / stride).max(1) as u32)
        .clamp(MIN_MAP_TEXTURE_DIMENSION, MAX_MAP_TEXTURE_DIMENSION);

    let surface_regions: HashSet<(i64, i64)> = view
        .surface_regions
        .iter()
        .map(|region| {
            (
                region.origin_x.div_euclid(region_span),
                region.origin_y.div_euclid(region_span),
            )
        })
        .collect();
    let seed_ruleset = view
        .geography_seed
        .map(|seed| (seed, view.geography_ruleset_version));

    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for py in 0..height {
        for px_index in 0..width {
            let sample_x = min_x + i64::from(px_index) * stride;
            let sample_y = min_y + i64::from(py) * stride;
            let color = sample_pixel_color(seed_ruleset, &surface_regions, sample_x, sample_y);
            write_pixel(
                &mut pixels,
                width,
                height,
                px_index as i32,
                py as i32,
                color,
            );
        }
    }

    for route in &view.routes {
        let (points, color, dashed): (Vec<(i64, i64)>, [u8; 4], bool) = if route.path.is_empty() {
            let from = anchor_for(view, route.from_id);
            let to = anchor_for(view, route.to_id);
            match (from, to) {
                (Some(a), Some(b)) => (vec![a, b], ROUTE_INFERRED_COLOR, true),
                _ => (Vec::new(), ROUTE_INFERRED_COLOR, true),
            }
        } else {
            (route.path.clone(), ROUTE_KNOWN_COLOR, false)
        };
        draw_polyline(
            &mut pixels,
            width,
            height,
            min_x,
            min_y,
            stride,
            &points,
            color,
            dashed,
        );
        for crossing in &route.crossings {
            let (cx, cy) = to_pixel(min_x, min_y, stride, crossing.x, crossing.y);
            draw_marker(
                &mut pixels,
                width,
                height,
                cx,
                cy,
                crossing_color(crossing.kind),
            );
        }
    }

    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::nearest();
    let handle = images.add(image);

    Some(GeographyMapFrame {
        handle,
        min_x,
        min_y,
        stride,
        width,
        height,
    })
}

fn anchor_for(view: &WorldMapView, location_id: u64) -> Option<(i64, i64)> {
    view.nodes
        .iter()
        .find(|node| node.location.id == location_id)
        .and_then(|node| node.anchor)
}

/// Sample one macro-geography coordinate for the World Map. The region set
/// limits sampling to the generated surface footprint only; survey/discovery
/// state is deliberately not consulted by the cartographic view.
fn sample_pixel_color(
    seed_ruleset: Option<(u64, u32)>,
    surface_regions: &HashSet<(i64, i64)>,
    sample_x: i64,
    sample_y: i64,
) -> [u8; 4] {
    let region_span = i64::from(geography::REGION_SAMPLE_RESOLUTION);
    let region_key = (
        sample_x.div_euclid(region_span),
        sample_y.div_euclid(region_span),
    );
    if !surface_regions.contains(&region_key) {
        return OUTSIDE_MAP_COLOR;
    }
    let Some((seed, ruleset)) = seed_ruleset else {
        return OUTSIDE_MAP_COLOR;
    };

    let coordinate = geography::MacroCoordinate::new(sample_x, sample_y);
    let Some(terrain_sample) = geography::terrain::sample_surface(seed, ruleset, coordinate) else {
        return OUTSIDE_MAP_COLOR;
    };

    let noise = map_noise_factor(seed, ruleset, coordinate);
    if let Some(water) = geography::hydrology::sample_surface(seed, ruleset, coordinate) {
        let base = match water.kind() {
            geography::hydrology::SurfaceWaterKind::Ocean => OCEAN_COLOR,
            geography::hydrology::SurfaceWaterKind::Lake(_) => LAKE_COLOR,
            geography::hydrology::SurfaceWaterKind::River(_) => RIVER_COLOR,
            geography::hydrology::SurfaceWaterKind::UnresolvedRiver(_) => UNRESOLVED_WATER_COLOR,
        };
        return apply_color_noise(base, noise);
    }

    let Some(climate_sample) = geography::climate::sample_surface(seed, ruleset, coordinate) else {
        return OUTSIDE_MAP_COLOR;
    };
    let base = match climate_sample.biome() {
        geography::climate::Biome::Ocean => OCEAN_COLOR,
        geography::climate::Biome::Coast => COAST_COLOR,
        geography::climate::Biome::Desert => DESERT_COLOR,
        geography::climate::Biome::Grassland => GRASSLAND_COLOR,
        geography::climate::Biome::TemperateForest => TEMPERATE_FOREST_COLOR,
        geography::climate::Biome::Taiga => TAIGA_COLOR,
        geography::climate::Biome::Tundra => TUNDRA_COLOR,
        geography::climate::Biome::Alpine => ALPINE_COLOR,
    };

    let elevation_fraction = terrain_sample.elevation().clamp(0.0, 1.0);
    let shaded = scale_color(base, 0.85 + 0.3 * elevation_fraction);
    let shaded = if terrain_sample.is_mountain_barrier() {
        scale_color(shaded, MOUNTAIN_SHADE_FACTOR)
    } else {
        shaded
    };
    apply_color_noise(shaded, noise)
}

fn map_noise_factor(seed: u64, ruleset: u32, coordinate: geography::MacroCoordinate) -> f32 {
    let noise = |cell_size, channel| {
        geography::terrain::value_noise(seed, ruleset, coordinate, cell_size, channel) as f32
            / 65_536.0
    };
    let broad = noise(24, 0x4D41_5001);
    let medium = noise(7, 0x4D41_5002);
    let fine = noise(2, 0x4D41_5003);
    (1.0 + broad * 0.09 + medium * 0.055 + fine * 0.025).clamp(0.78, 1.22)
}

fn apply_color_noise(color: [u8; 4], factor: f32) -> [u8; 4] {
    [
        (f32::from(color[0]) * factor).clamp(0.0, 255.0) as u8,
        (f32::from(color[1]) * factor).clamp(0.0, 255.0) as u8,
        (f32::from(color[2]) * factor).clamp(0.0, 255.0) as u8,
        color[3],
    ]
}

fn crossing_color(kind: WorldMapCrossingKind) -> [u8; 4] {
    match kind {
        WorldMapCrossingKind::MountainPass => CROSSING_MOUNTAIN_COLOR,
        WorldMapCrossingKind::River | WorldMapCrossingKind::Lake => CROSSING_WATER_COLOR,
        WorldMapCrossingKind::Ocean => CROSSING_OCEAN_COLOR,
        WorldMapCrossingKind::UnresolvedWater => CROSSING_UNRESOLVED_COLOR,
    }
}

fn scale_color(color: [u8; 4], factor: f32) -> [u8; 4] {
    [
        (f32::from(color[0]) * factor).clamp(0.0, 255.0) as u8,
        (f32::from(color[1]) * factor).clamp(0.0, 255.0) as u8,
        (f32::from(color[2]) * factor).clamp(0.0, 255.0) as u8,
        color[3],
    ]
}

fn to_pixel(min_x: i64, min_y: i64, stride: i64, x: i64, y: i64) -> (i32, i32) {
    (
        ((x - min_x) as f64 / stride as f64).round() as i32,
        ((y - min_y) as f64 / stride as f64).round() as i32,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_polyline(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    min_x: i64,
    min_y: i64,
    stride: i64,
    points: &[(i64, i64)],
    color: [u8; 4],
    dashed: bool,
) {
    if points.len() < 2 {
        return;
    }
    let mut dash_counter: u32 = 0;
    for pair in points.windows(2) {
        let (ax, ay) = to_pixel(min_x, min_y, stride, pair[0].0, pair[0].1);
        let (bx, by) = to_pixel(min_x, min_y, stride, pair[1].0, pair[1].1);
        draw_line_segment(
            pixels,
            width,
            height,
            ax,
            ay,
            bx,
            by,
            color,
            dashed,
            &mut dash_counter,
        );
    }
}

/// Integer Bresenham line rasterization directly into the pixel buffer. Used
/// instead of a rotated UI element so route geometry does not depend on an
/// unverified engine rotation API; every route is drawn as plain pixels.
#[allow(clippy::too_many_arguments)]
fn draw_line_segment(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
    dashed: bool,
    dash_counter: &mut u32,
) {
    let dx = (x1 - x0).abs();
    let sx: i32 = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy: i32 = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        if !dashed || (*dash_counter % 6) < 4 {
            write_pixel(pixels, width, height, x0, y0, color);
        }
        *dash_counter = dash_counter.wrapping_add(1);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let doubled_err = 2 * err;
        if doubled_err >= dy {
            err += dy;
            x0 += sx;
        }
        if doubled_err <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn draw_marker(pixels: &mut [u8], width: u32, height: u32, cx: i32, cy: i32, color: [u8; 4]) {
    for offset_y in -1..=1 {
        for offset_x in -1..=1 {
            write_pixel(pixels, width, height, cx + offset_x, cy + offset_y, color);
        }
    }
}

fn write_pixel(pixels: &mut [u8], width: u32, height: u32, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x as u32 >= width || y as u32 >= height {
        return;
    }
    let index = (y as u32 * width + x as u32) as usize * 4;
    if let Some(slice) = pixels.get_mut(index..index + 4) {
        slice.copy_from_slice(&color);
    }
}
