//! Renderer-neutral geometry and traversal helpers for local-area connectors.
//!
//! Authored waypoints and resolved area thresholds use the persistent global
//! signed-millimetre lattice. Runtime callers rebase only when constructing
//! nearby physics and presentation geometry.

use crate::spatial::SpatialAreaConnection;
use crate::spatial_chunks::GlobalSpatialPosition;

pub const MAX_AUTHORED_WAYPOINTS: usize = 256;
pub const DEFAULT_CORRIDOR_HALF_WIDTH_MM: i64 = 1_250;
pub const DEFAULT_CONNECTOR_RESIDENCY_RADIUS_MM: i64 = 24_000;
pub const CORRIDOR_WALL_HEIGHT_MM: i64 = 1_800;
pub const MAX_CORRIDOR_SLOPE_RISE_TO_RUN: f64 = 0.700_207_538_2; // tan(35 degrees)

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialConnectorProjection {
    pub position: GlobalSpatialPosition,
    pub progress_mm: f64,
    pub tangent_x: f64,
    pub tangent_z: f64,
    pub distance_mm: f64,
}

/// Resolve one directed connection. Authored bends are retained exactly;
/// absent bends produce a direct segment. A route is rejected when a segment
/// cannot be walked by the current grounded controller without a ladder/shaft.
pub fn resolve_path(
    connection: &SpatialAreaConnection,
    source: GlobalSpatialPosition,
    destination: GlobalSpatialPosition,
    reverse: bool,
) -> Option<Vec<GlobalSpatialPosition>> {
    if connection.waypoints.len() > MAX_AUTHORED_WAYPOINTS {
        return None;
    }
    let mut path = Vec::with_capacity(connection.waypoints.len() + 2);
    path.push(source);
    if reverse {
        path.extend(connection.waypoints.iter().rev().copied());
    } else {
        path.extend(connection.waypoints.iter().copied());
    }
    path.push(destination);
    path.dedup();
    if path.len() == 1 {
        return Some(path);
    }
    for pair in path.windows(2) {
        let dx = delta(pair[0].x_mm, pair[1].x_mm);
        let dy = delta(pair[0].y_mm, pair[1].y_mm);
        let dz = delta(pair[0].z_mm, pair[1].z_mm);
        let horizontal = dx.hypot(dz);
        if horizontal < 1.0 {
            if dy.abs() > 100.0 {
                return None;
            }
        } else if dy.abs() / horizontal > MAX_CORRIDOR_SLOPE_RISE_TO_RUN {
            return None;
        }
    }
    Some(path)
}

/// Find the nearest point on the directed polyline and its cumulative progress.
pub fn project_onto_path(
    point: GlobalSpatialPosition,
    path: &[GlobalSpatialPosition],
) -> Option<SpatialConnectorProjection> {
    if path.is_empty() {
        return None;
    }
    if path.len() == 1 {
        return Some(SpatialConnectorProjection {
            position: path[0],
            progress_mm: 0.0,
            tangent_x: 0.0,
            tangent_z: 0.0,
            distance_mm: distance_3d(point, path[0]),
        });
    }
    let mut best: Option<SpatialConnectorProjection> = None;
    let mut travelled = 0.0;
    for pair in path.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let dx = delta(a.x_mm, b.x_mm);
        let dy = delta(a.y_mm, b.y_mm);
        let dz = delta(a.z_mm, b.z_mm);
        let length_sq = dx * dx + dy * dy + dz * dz;
        let length = length_sq.sqrt();
        if !length.is_finite() || length < 0.001 {
            continue;
        }
        let px = delta(a.x_mm, point.x_mm);
        let py = delta(a.y_mm, point.y_mm);
        let pz = delta(a.z_mm, point.z_mm);
        let t = ((px * dx + py * dy + pz * dz) / length_sq).clamp(0.0, 1.0);
        let projected = interpolate(a, b, t)?;
        let candidate = SpatialConnectorProjection {
            position: projected,
            progress_mm: travelled + length * t,
            tangent_x: dx / length,
            tangent_z: dz / length,
            distance_mm: distance_3d(point, projected),
        };
        if best.map_or(true, |current| candidate.distance_mm < current.distance_mm) {
            best = Some(candidate);
        }
        travelled += length;
    }
    best
}

/// Return short route segments near the player. Long authored routes are never
/// expanded into one world-sized collider or presentation mesh.
pub fn nearby_path_segments(
    path: &[GlobalSpatialPosition],
    center: GlobalSpatialPosition,
    radius_mm: i64,
    max_step_mm: i64,
) -> Vec<(GlobalSpatialPosition, GlobalSpatialPosition)> {
    if path.len() < 2 || radius_mm <= 0 || max_step_mm <= 0 {
        return Vec::new();
    }
    let radius = radius_mm as f64 + DEFAULT_CORRIDOR_HALF_WIDTH_MM as f64;
    let mut result = Vec::new();
    for pair in path.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let dx = delta(a.x_mm, b.x_mm);
        let dy = delta(a.y_mm, b.y_mm);
        let dz = delta(a.z_mm, b.z_mm);
        let length_sq = dx * dx + dy * dy + dz * dz;
        let length = length_sq.sqrt();
        if !length.is_finite() || length < 1.0 {
            continue;
        }
        let px = delta(a.x_mm, center.x_mm);
        let py = delta(a.y_mm, center.y_mm);
        let pz = delta(a.z_mm, center.z_mm);
        let closest_t = ((px * dx + py * dy + pz * dz) / length_sq).clamp(0.0, 1.0);
        let closest = interpolate(a, b, closest_t).unwrap_or(a);
        if distance_3d(closest, center) > radius {
            continue;
        }
        let margin = radius / length;
        let start_t = (closest_t - margin).clamp(0.0, 1.0);
        let end_t = (closest_t + margin).clamp(0.0, 1.0);
        if end_t <= start_t {
            continue;
        }
        let interval_length = length * (end_t - start_t);
        let steps = (interval_length / max_step_mm as f64).ceil().max(1.0) as usize;
        let mut previous = interpolate(a, b, start_t).unwrap_or(a);
        for step in 1..=steps {
            let t = start_t + (end_t - start_t) * step as f64 / steps as f64;
            let Some(next) = interpolate(a, b, t) else {
                break;
            };
            result.push((previous, next));
            previous = next;
        }
    }
    result
}

pub fn path_length_mm(path: &[GlobalSpatialPosition]) -> Option<f64> {
    let mut length = 0.0;
    for pair in path.windows(2) {
        let dx = delta(pair[0].x_mm, pair[1].x_mm);
        let dy = delta(pair[0].y_mm, pair[1].y_mm);
        let dz = delta(pair[0].z_mm, pair[1].z_mm);
        length += (dx * dx + dy * dy + dz * dz).sqrt();
        if !length.is_finite() {
            return None;
        }
    }
    Some(length)
}

fn delta(a: i64, b: i64) -> f64 {
    (i128::from(b) - i128::from(a)) as f64
}

fn distance_3d(a: GlobalSpatialPosition, b: GlobalSpatialPosition) -> f64 {
    let dx = delta(a.x_mm, b.x_mm);
    let dy = delta(a.y_mm, b.y_mm);
    let dz = delta(a.z_mm, b.z_mm);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn interpolate(
    a: GlobalSpatialPosition,
    b: GlobalSpatialPosition,
    t: f64,
) -> Option<GlobalSpatialPosition> {
    if !t.is_finite() {
        return None;
    }
    let axis = |from: i64, to: i64| -> Option<i64> {
        let value = from as f64 + delta(from, to) * t;
        if !value.is_finite() || value < i64::MIN as f64 || value > i64::MAX as f64 {
            return None;
        }
        Some(value.round() as i64)
    };
    Some(GlobalSpatialPosition {
        x_mm: axis(a.x_mm, b.x_mm)?,
        y_mm: axis(a.y_mm, b.y_mm)?,
        z_mm: axis(a.z_mm, b.z_mm)?,
    })
}
