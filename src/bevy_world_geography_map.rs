//! Geography-backed World Map presentation built from the renderer-neutral map view.
//!
//! The background is a bounded illustration of existing broad-terrain summaries
//! for surveyed visible regions. This module does not resample detailed terrain,
//! climate, or hydrology at map texture resolution. It projects persisted
//! location anchors and discovered route geometry into a transient canvas.
//!
//! This is presentation only. It never computes topology, travel eligibility,
//! or discovery state. Unsurveyed regions remain undifferentiated fog, and route
//! geometry is drawn only for discovered route records exposed by the view.
//!
//! If any visible location lacks a resolved geography anchor, the gameplay
//! adapter chooses the graph-style fallback; this module does not decide that.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::NodeImageMode;

use crate::bevy_gameplay::{self, WORLD_MAP_NODE_HEIGHT, WORLD_MAP_NODE_WIDTH};
use crate::bevy_world_map_viewport;
use crate::geography;
use crate::presentation::{WorldMapCrossingKind, WorldMapView};
use crate::spatial_character::BoundedLruCache;

/// Upper bound on the baked map texture's longer edge, in pixels.
/// Texture generation is limited to a small fill pass and route rasterization;
/// it never samples detailed macro-geography.
const MAX_MAP_TEXTURE_DIMENSION: u32 = 192;
/// Lower bound, so a single freshly surveyed region (or a map with very few
/// visible locations) doesn't collapse to a handful of oversized pixels.
const MIN_MAP_TEXTURE_DIMENSION: u32 = 48;
/// Minimum world-space span (in macro samples) shown along either axis, so an
/// early-game map with one location still shows a sense of surrounding,
/// mostly-fogged terrain rather than a tight crop on a single pin.
const MIN_SPAN_SAMPLES: i64 = 192;
/// Margin added around the computed bounding box of visible geography.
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

const FOG_COLOR: [u8; 4] = [26, 24, 22, 255];
const OCEAN_COLOR: [u8; 4] = [16, 26, 36, 255];
const COAST_COLOR: [u8; 4] = [146, 128, 98, 255];
const DESERT_COLOR: [u8; 4] = [124, 104, 72, 255];
const GRASSLAND_COLOR: [u8; 4] = [72, 84, 50, 255];
const TEMPERATE_FOREST_COLOR: [u8; 4] = [36, 58, 40, 255];
const TAIGA_COLOR: [u8; 4] = [34, 50, 54, 255];
const TUNDRA_COLOR: [u8; 4] = [94, 98, 88, 255];
const ALPINE_COLOR: [u8; 4] = [112, 106, 114, 255];
/// Multiplier used to distinguish a broad mountain-ridge survey category
/// from ordinary highlands without implying detailed ridge geometry.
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

/// Bounded cache of map textures, keyed by bounded regional survey summaries,
/// stable location identities/anchors, and discovered route geometry.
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
    bidirectional: bool,
    path: Vec<(i64, i64)>,
    crossings: Vec<(i64, i64, u8)>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct WorldGeographyMapCacheKey {
    geography_seed: Option<u64>,
    geography_ruleset_version: u32,
    regions: Vec<(u64, i64, i64, Vec<String>)>,
    anchors: Vec<(u64, i64, i64)>,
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

/// Render the geography-backed World/Region Map: a baked broad-region survey
/// illustration with discovered route strokes and location markers inside the
/// shared pan/zoom viewport.
///
/// Callers must only invoke this when every visible node has a resolved
/// `anchor`; `render_world_map_content` enforces that and falls back to the
/// graph-style map otherwise.
pub(crate) fn render_world_geography_map(
    commands: &mut Commands,
    parent: Entity,
    view: &WorldMapView,
    selected: usize,
    images: &mut Assets<Image>,
    texture_cache: &mut WorldGeographyMapTextureCache,
) {
    bevy_world_map_viewport::spawn_world_map_view_controls(commands, parent);

    let Some(frame) = cached_or_built_frame(view, images, texture_cache) else {
        // Defensive only: the caller's anchor check should make this
        // unreachable. Present an empty but functional viewport rather than
        // skipping the screen entirely.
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
        .current_location
        .as_ref()
        .and_then(|current| {
            view.nodes
                .iter()
                .find(|node| node.location.id == current.id)
        })
        .and_then(|node| node.anchor)
        .map(project)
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

    for node in &view.nodes {
        let Some(anchor) = node.anchor else {
            continue;
        };
        let center = project(anchor);
        bevy_gameplay::spawn_world_map_node_card(
            commands,
            canvas,
            node,
            selected,
            center.x - WORLD_MAP_NODE_WIDTH * 0.5,
            center.y - WORLD_MAP_NODE_HEIGHT * 0.5,
        );
    }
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
    let mut regions: Vec<(u64, i64, i64, Vec<String>)> = view
        .surveyed_regions
        .iter()
        .map(|region| {
            (
                region.region_id,
                region.origin_x,
                region.origin_y,
                region.broad_terrain.clone(),
            )
        })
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
                bidirectional: route.bidirectional,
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

/// Bake the bounded regional-summary background and discovered route geometry.
/// Returns `None` only when no visible node has an anchor to project around.
fn build_geography_texture(
    view: &WorldMapView,
    images: &mut Assets<Image>,
) -> Option<GeographyMapFrame> {
    let anchors: Vec<(i64, i64)> = view.nodes.iter().filter_map(|node| node.anchor).collect();
    if anchors.is_empty() {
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
    for route in &view.routes {
        for &(x, y) in &route.path {
            extend(x, y);
        }
    }
    let region_span = i64::from(geography::REGION_SAMPLE_RESOLUTION);
    for region in &view.surveyed_regions {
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

    let region_colors: HashMap<(i64, i64), [u8; 4]> = view
        .surveyed_regions
        .iter()
        .map(|region| {
            (
                (
                    region.origin_x.div_euclid(region_span),
                    region.origin_y.div_euclid(region_span),
                ),
                broad_terrain_color(&region.broad_terrain),
            )
        })
        .collect();

    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for py in 0..height {
        for px_index in 0..width {
            let sample_x = min_x + i64::from(px_index) * stride;
            let sample_y = min_y + i64::from(py) * stride;
            let color = sample_pixel_color(&region_colors, sample_x, sample_y);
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

/// Resolve the existing bounded summary for one surveyed region. No detailed
/// terrain, climate, or hydrology resampling occurs at map texture resolution.
fn sample_pixel_color(
    regions: &HashMap<(i64, i64), [u8; 4]>,
    sample_x: i64,
    sample_y: i64,
) -> [u8; 4] {
    let span = i64::from(geography::REGION_SAMPLE_RESOLUTION);
    let key = (sample_x.div_euclid(span), sample_y.div_euclid(span));
    regions.get(&key).copied().unwrap_or(FOG_COLOR)
}

fn broad_terrain_color(summary: &[String]) -> [u8; 4] {
    match summary.first().map(String::as_str) {
        Some("Ocean") => OCEAN_COLOR,
        Some("Coast") => COAST_COLOR,
        Some("Desert") => DESERT_COLOR,
        Some("Open country") => GRASSLAND_COLOR,
        Some("Forest") => TEMPERATE_FOREST_COLOR,
        Some("Taiga") => TAIGA_COLOR,
        Some("Tundra") => TUNDRA_COLOR,
        Some("Highlands") => ALPINE_COLOR,
        Some("Mountain ridges") => scale_color(ALPINE_COLOR, MOUNTAIN_SHADE_FACTOR),
        _ => FOG_COLOR,
    }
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
