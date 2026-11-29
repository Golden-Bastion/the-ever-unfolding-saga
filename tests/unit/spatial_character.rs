use super::*;

#[test]
fn bounded_lru_cache_evicts_the_least_recently_used_entry() {
    let mut cache = BoundedLruCache::new(2);
    assert_eq!(cache.insert("older".to_string(), 1), (None, false));
    assert_eq!(cache.insert("newer".to_string(), 2), (None, false));
    assert_eq!(cache.get(&"older".to_string()), Some(&1));

    let (evicted, was_evicted) = cache.insert("newest".to_string(), 3);
    assert_eq!(evicted, Some(2));
    assert!(was_evicted);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.capacity(), 2);
    assert_eq!(cache.get(&"older".to_string()), Some(&1));
    assert_eq!(cache.get(&"newest".to_string()), Some(&3));
    assert_eq!(cache.get(&"newer".to_string()), None);
}

#[test]
fn bounded_lru_cache_replacement_refreshes_recency_without_evicting() {
    let mut cache = BoundedLruCache::new(2);
    cache.insert("first".to_string(), 1);
    cache.insert("second".to_string(), 2);
    assert_eq!(cache.insert("first".to_string(), 10), (Some(1), false));

    let (removed, was_evicted) = cache.insert("third".to_string(), 3);
    assert_eq!(removed, Some(2));
    assert!(was_evicted);
    assert_eq!(cache.get(&"first".to_string()), Some(&10));
    assert_eq!(cache.get(&"third".to_string()), Some(&3));
}

#[test]
fn bounded_lru_cache_with_zero_capacity_does_not_retain_entries() {
    let mut cache = BoundedLruCache::new(0);
    assert_eq!(cache.insert("uncached".to_string(), 1), (None, false));
    assert_eq!(cache.len(), 0);
    assert_eq!(cache.get(&"uncached".to_string()), None);
}

fn layer(id: &str, slot: &str, order: i32, color: [u8; 4]) -> RgbaLayer {
    RgbaLayer {
        id: id.into(),
        slot: slot.into(),
        layer: order,
        width: 1,
        height: 1,
        pixels: color.to_vec(),
    }
}

#[test]
fn composition_is_independent_of_input_order_and_uses_declared_layer_order() {
    let back = layer("back", "body", 10, [200, 0, 0, 255]);
    let front = layer("front", "face", 20, [0, 0, 200, 255]);
    let first = compose_rgba_layers(1, 1, vec![front.clone(), back.clone()]).unwrap();
    let second = compose_rgba_layers(1, 1, vec![back, front]).unwrap();
    assert_eq!(first, second);
    assert_eq!(first, vec![0, 0, 200, 255]);
}

#[test]
fn composition_uses_source_over_alpha_blending() {
    let back = layer("back", "body", 10, [200, 0, 0, 255]);
    let front = layer("front", "face", 20, [0, 0, 200, 128]);
    let composed = compose_rgba_layers(1, 1, vec![back, front]).unwrap();
    assert_eq!(composed[3], 255);
    assert!(composed[0] >= 99 && composed[0] <= 101);
    assert!(composed[2] >= 99 && composed[2] <= 101);
}

#[test]
fn composition_rejects_misaligned_or_malformed_layers() {
    let mut misaligned = layer("bad", "body", 0, [1, 2, 3, 255]);
    misaligned.width = 2;
    assert!(compose_rgba_layers(1, 1, vec![misaligned]).is_err());

    let mut malformed = layer("bad", "body", 0, [1, 2, 3, 255]);
    malformed.pixels.pop();
    assert!(compose_rgba_layers(1, 1, vec![malformed]).is_err());
}

#[test]
fn geometric_placeholder_obeys_the_shared_directional_atlas_dimensions() {
    let body = placeholder_layer_atlas(32, 48, 6, 8, "body", [70, 80, 90, 255]).unwrap();
    assert_eq!((body.width, body.height), (192, 384));
    assert_eq!(body.pixels.len(), 192 * 384 * 4);
    assert!(body
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] != 0));
    assert!(body
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] == 0));
}

#[test]
fn walking_placeholder_geometry_changes_across_directional_frames() {
    let legs = placeholder_layer_atlas(32, 48, 6, 8, "legs", [166, 119, 91, 255]).unwrap();
    let frame = |column: usize| {
        let mut pixels = Vec::with_capacity(32 * 48 * 4);
        for y in (5 * 48)..(6 * 48) {
            let start = ((y * legs.width as usize) + (column * 32)) * 4;
            pixels.extend_from_slice(&legs.pixels[start..start + 32 * 4]);
        }
        pixels
    };

    assert_ne!(frame(0), frame(1));
}

#[test]
fn placeholder_generation_rejects_zero_and_overflowing_dimensions() {
    assert!(placeholder_layer_atlas(0, 48, 6, 8, "body", [1, 2, 3, 255]).is_err());
    assert!(placeholder_layer_atlas(u32::MAX, 48, 6, 8, "body", [1, 2, 3, 255]).is_err());
}

#[test]
fn missing_or_malformed_authored_layers_use_geometric_placeholders() {
    let missing = authored_or_placeholder_layer_pixels(
        192,
        384,
        32,
        48,
        6,
        8,
        "body",
        [70, 80, 90, 255],
        None,
    )
    .unwrap();
    let malformed = authored_or_placeholder_layer_pixels(
        192,
        384,
        32,
        48,
        6,
        8,
        "body",
        [70, 80, 90, 255],
        Some(vec![0, 1, 2]),
    )
    .unwrap();
    assert_eq!(missing, malformed);
    assert!(missing.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0));
}

#[test]
fn valid_authored_rgba_layers_are_preserved() {
    let authored = vec![9; 192 * 384 * 4];
    let resolved = authored_or_placeholder_layer_pixels(
        192,
        384,
        32,
        48,
        6,
        8,
        "body",
        [70, 80, 90, 255],
        Some(authored.clone()),
    )
    .unwrap();
    assert_eq!(resolved, authored);
}

#[test]
fn anatomical_placeholder_slots_have_independent_footprints() {
    let body = placeholder_layer_atlas(32, 48, 6, 8, "body", [70, 80, 90, 255]).unwrap();
    let arms = placeholder_layer_atlas(32, 48, 6, 8, "arms", [166, 119, 91, 255]).unwrap();
    let legs = placeholder_layer_atlas(32, 48, 6, 8, "legs", [166, 119, 91, 255]).unwrap();
    let alpha = |atlas: &RgbaLayer, x: usize, y: usize| {
        let offset = (y * atlas.width as usize + x) * 4;
        atlas.pixels[offset + 3]
    };

    assert_eq!(alpha(&body, 16, 25), 255);
    assert_eq!(alpha(&body, 14, 40), 0);
    assert_eq!(alpha(&arms, 8, 25), 255);
    assert_eq!(alpha(&arms, 16, 25), 0);
    assert_eq!(alpha(&legs, 14, 40), 255);
    assert_eq!(alpha(&legs, 8, 25), 0);
}
