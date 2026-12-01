use super::*;

#[test]
fn chunk_dimensions_match_the_canonical_metric_scale() {
    assert_eq!(MILLIMETRES_PER_WORLD_UNIT, 1_000);
    assert_eq!(SPATIAL_CHUNK_EDGE_WORLD_UNITS, 16);
    assert_eq!(SPATIAL_CHUNK_EDGE_MM, 16_000);
    assert_eq!(SPATIAL_CHUNK_LAYOUT_VERSION, 1);
}

#[test]
fn global_position_splits_into_chunk_and_local_offset_on_all_axes() {
    let address = GlobalSpatialPosition::from_millimetres(16_250, 32_500, -1).chunk_address();

    assert_eq!(address.chunk, SpatialChunkCoordinate { x: 1, y: 2, z: -1 });
    assert_eq!(
        address.offset,
        SpatialChunkOffset {
            x_mm: 250,
            y_mm: 500,
            z_mm: 15_999,
        }
    );
}

#[test]
fn exact_positive_and_negative_boundaries_use_half_open_chunks() {
    let positive = GlobalSpatialPosition::from_millimetres(16_000, 0, 0).chunk_address();
    assert_eq!(positive.chunk.x, 1);
    assert_eq!(positive.offset.x_mm, 0);

    let just_before_positive =
        GlobalSpatialPosition::from_millimetres(15_999, 0, 0).chunk_address();
    assert_eq!(just_before_positive.chunk.x, 0);
    assert_eq!(just_before_positive.offset.x_mm, 15_999);

    let negative = GlobalSpatialPosition::from_millimetres(-16_000, 0, 0).chunk_address();
    assert_eq!(negative.chunk.x, -1);
    assert_eq!(negative.offset.x_mm, 0);

    let just_below_zero = GlobalSpatialPosition::from_millimetres(-1, 0, 0).chunk_address();
    assert_eq!(just_below_zero.chunk.x, -1);
    assert_eq!(just_below_zero.offset.x_mm, 15_999);

    let just_below_negative_boundary =
        GlobalSpatialPosition::from_millimetres(-16_001, 0, 0).chunk_address();
    assert_eq!(just_below_negative_boundary.chunk.x, -2);
    assert_eq!(just_below_negative_boundary.offset.x_mm, 15_999);
}

#[test]
fn chunk_address_round_trips_representative_global_positions() {
    let positions = [
        GlobalSpatialPosition::ORIGIN,
        GlobalSpatialPosition::from_millimetres(1, 15_999, 16_000),
        GlobalSpatialPosition::from_millimetres(-1, -16_000, -16_001),
        GlobalSpatialPosition::from_millimetres(123_456_789, -987_654_321, 42),
        GlobalSpatialPosition::from_millimetres(i64::MIN, i64::MAX, -i64::MAX),
    ];

    for position in positions {
        assert_eq!(position.chunk_address().world_position(), Some(position));
    }

    let minimum = GlobalSpatialPosition::from_millimetres(i64::MIN, 0, 0);
    assert!(minimum.chunk_address().chunk.origin().is_none());
}

#[test]
fn malformed_local_offsets_are_rejected() {
    let mut address = GlobalSpatialPosition::ORIGIN.chunk_address();
    address.offset.x_mm = SPATIAL_CHUNK_EDGE_MM as u16;
    assert_eq!(address.world_position(), None);

    address.offset.x_mm = 0;
    address.offset.z_mm = u16::MAX;
    assert_eq!(address.world_position(), None);
}

#[test]
fn chunk_origin_and_neighbors_use_checked_coordinate_arithmetic() {
    let coordinate = SpatialChunkCoordinate { x: -2, y: 3, z: 4 };
    assert_eq!(
        coordinate.origin(),
        Some(GlobalSpatialPosition::from_millimetres(
            -32_000, 48_000, 64_000
        ))
    );
    assert_eq!(
        coordinate.checked_offset(1, -1, 0),
        Some(SpatialChunkCoordinate { x: -1, y: 2, z: 4 })
    );
    assert_eq!(
        coordinate.checked_offset(i64::MAX, 0, 0),
        Some(SpatialChunkCoordinate {
            x: i64::MAX - 2,
            y: 3,
            z: 4,
        })
    );
    assert_eq!(coordinate.checked_offset(-i64::MAX, 0, 0), None);
    assert_eq!(
        SpatialChunkCoordinate {
            x: i64::MAX,
            y: 0,
            z: 0
        }
        .checked_offset(1, 0, 0),
        None
    );
}

#[test]
fn coordinate_types_round_trip_through_save_serialization() {
    let position = GlobalSpatialPosition::from_millimetres(-16_001, 23_456, 160_000);
    let address = position.chunk_address();

    let encoded = serde_json::to_string(&address).expect("address should serialize");
    let decoded: SpatialChunkAddress =
        serde_json::from_str(&encoded).expect("address should deserialize");

    assert_eq!(decoded, address);
    assert_eq!(decoded.world_position(), Some(position));
}
