//! The uploaded village boundary: a `GeoJSON` Polygon or `MultiPolygon` in WGS 84,
//! checked and reduced to a plain geometry before it is stored (D-57).

use serde_json::Value;

/// Why a file is not an acceptable boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BoundaryError {
    #[error("not a GeoJSON Polygon or MultiPolygon with closed rings of [longitude, latitude]")]
    Invalid,
    #[error("a position lies outside Indonesia (a projected file, or swapped axes)")]
    OutsideIndonesia,
    #[error("more than the allowed number of positions")]
    TooComplex,
}

/// Most positions a boundary may hold in total.
pub const MAX_POSITIONS: usize = 50_000;

/// Whether a WGS 84 point lies inside Indonesia's bounding box (latitude -12
/// to 7, longitude 94 to 142).
#[must_use]
pub fn inside_indonesia(latitude: f64, longitude: f64) -> bool {
    latitude_in_box(latitude) && longitude_in_box(longitude)
}

/// Whether a latitude lies within the box (-12 to 7).
#[must_use]
pub fn latitude_in_box(latitude: f64) -> bool {
    (-12.0..=7.0).contains(&latitude)
}

/// Whether a longitude lies within the box (94 to 142).
#[must_use]
pub fn longitude_in_box(longitude: f64) -> bool {
    (94.0..=142.0).contains(&longitude)
}

type Ring = Vec<[f64; 2]>;

/// The geometry of a Polygon (one list of rings) or a `MultiPolygon`.
fn geometry_of(input: &Value) -> Result<&Value, BoundaryError> {
    let kind = input.get("type").and_then(Value::as_str);
    match kind {
        Some("Polygon" | "MultiPolygon") => Ok(input),
        Some("Feature") => {
            let geometry = input.get("geometry").ok_or(BoundaryError::Invalid)?;
            match geometry.get("type").and_then(Value::as_str) {
                Some("Polygon" | "MultiPolygon") => Ok(geometry),
                _ => Err(BoundaryError::Invalid),
            }
        }
        Some("FeatureCollection") => match input
            .get("features")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
        {
            Some([only]) if only.get("type").and_then(Value::as_str) == Some("Feature") => {
                geometry_of(only)
            }
            _ => Err(BoundaryError::Invalid),
        },
        _ => Err(BoundaryError::Invalid),
    }
}

/// `[longitude, latitude]` with an optional altitude that is dropped.
fn position(value: &Value) -> Result<[f64; 2], BoundaryError> {
    let numbers = value.as_array().ok_or(BoundaryError::Invalid)?;
    if !(2..=3).contains(&numbers.len()) {
        return Err(BoundaryError::Invalid);
    }
    let mut parts = numbers.iter().map(|n| n.as_f64().filter(|n| n.is_finite()));
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(longitude), Some(latitude)) if parts.all(|rest| rest.is_some()) => {
            Ok([longitude, latitude])
        }
        _ => Err(BoundaryError::Invalid),
    }
}

fn ring(value: &Value, count: &mut usize) -> Result<Ring, BoundaryError> {
    let positions = value.as_array().ok_or(BoundaryError::Invalid)?;
    if positions.len() < 4 {
        return Err(BoundaryError::Invalid);
    }
    *count += positions.len();
    if *count > MAX_POSITIONS {
        return Err(BoundaryError::TooComplex);
    }
    let ring: Ring = positions.iter().map(position).collect::<Result<_, _>>()?;
    if ring.first() != ring.last() {
        return Err(BoundaryError::Invalid);
    }
    Ok(ring)
}

fn polygon(value: &Value, count: &mut usize) -> Result<Vec<Ring>, BoundaryError> {
    let rings = value.as_array().ok_or(BoundaryError::Invalid)?;
    if rings.is_empty() {
        return Err(BoundaryError::Invalid);
    }
    rings.iter().map(|r| ring(r, count)).collect()
}

fn round6(value: f64) -> f64 {
    (value * 1e6).round() / 1e6
}

fn rounded_ring(ring: &Ring) -> Value {
    Value::Array(
        ring.iter()
            .map(|[longitude, latitude]| {
                Value::Array(vec![round6(*longitude).into(), round6(*latitude).into()])
            })
            .collect(),
    )
}

fn rounded_polygon(rings: &[Ring]) -> Value {
    Value::Array(rings.iter().map(rounded_ring).collect())
}

/// Normalise the input into `{"type", "coordinates"}`: a Polygon or a
/// `MultiPolygon` taken from a geometry, a Feature or a one-Feature
/// collection, every ring closed, altitude dropped and coordinates rounded to
/// 6 decimals.
///
/// # Errors
/// See [`BoundaryError`].
pub fn normalise(input: &Value) -> Result<Value, BoundaryError> {
    let geometry = geometry_of(input)?;
    let coordinates = geometry.get("coordinates").ok_or(BoundaryError::Invalid)?;
    let mut count = 0;
    let (kind, polygons) = if geometry.get("type").and_then(Value::as_str) == Some("Polygon") {
        ("Polygon", vec![polygon(coordinates, &mut count)?])
    } else {
        let parts = coordinates.as_array().ok_or(BoundaryError::Invalid)?;
        if parts.is_empty() {
            return Err(BoundaryError::Invalid);
        }
        let polygons: Vec<Vec<Ring>> = parts
            .iter()
            .map(|part| polygon(part, &mut count))
            .collect::<Result<_, _>>()?;
        ("MultiPolygon", polygons)
    };
    let inside = polygons
        .iter()
        .flatten()
        .flatten()
        .all(|[longitude, latitude]| inside_indonesia(*latitude, *longitude));
    if !inside {
        return Err(BoundaryError::OutsideIndonesia);
    }
    let coordinates = if kind == "Polygon" {
        rounded_polygon(&polygons[0])
    } else {
        Value::Array(polygons.iter().map(|p| rounded_polygon(p)).collect())
    };
    Ok(serde_json::json!({"type": kind, "coordinates": coordinates}))
}

/// How many positions a stored geometry holds.
#[must_use]
pub fn position_count(geometry: &Value) -> usize {
    fn walk(value: &Value) -> usize {
        match value.as_array() {
            Some(items) if items.first().is_some_and(Value::is_number) => 1,
            Some(items) => items.iter().map(walk).sum(),
            None => 0,
        }
    }
    geometry.get("coordinates").map_or(0, walk)
}

#[cfg(test)]
#[allow(clippy::unreadable_literal)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ring() -> Value {
        json!([[101.0, 0.0], [101.1, 0.0], [101.1, 0.1], [101.0, 0.0]])
    }

    fn polygon() -> Value {
        json!({"type": "Polygon", "coordinates": [ring()]})
    }

    #[test]
    fn a_feature_and_a_single_feature_collection_give_the_same_geometry() {
        let feature = json!({"type": "Feature", "properties": {"a": 1}, "geometry": polygon()});
        let collection = json!({"type": "FeatureCollection", "features": [feature.clone()]});
        let plain = normalise(&polygon()).unwrap();
        assert_eq!(normalise(&feature).unwrap(), plain);
        assert_eq!(normalise(&collection).unwrap(), plain);
        assert_eq!(plain["type"], "Polygon");
    }

    #[test]
    fn a_collection_needs_exactly_one_feature() {
        let feature = json!({"type": "Feature", "geometry": polygon()});
        for features in [json!([]), json!([feature.clone(), feature])] {
            let collection = json!({"type": "FeatureCollection", "features": features});
            assert_eq!(normalise(&collection), Err(BoundaryError::Invalid));
        }
    }

    #[test]
    fn multipolygons_are_accepted() {
        let multi = json!({"type": "MultiPolygon", "coordinates": [[ring()], [ring()]]});
        assert_eq!(normalise(&multi).unwrap()["type"], "MultiPolygon");
    }

    #[test]
    fn an_open_ring_is_invalid() {
        let open = json!({"type": "Polygon", "coordinates": [[[101.0, 0.0], [101.1, 0.0], [101.1, 0.1], [101.0, 0.1]]]});
        assert_eq!(normalise(&open), Err(BoundaryError::Invalid));
    }

    #[test]
    fn a_short_ring_is_invalid() {
        let short =
            json!({"type": "Polygon", "coordinates": [[[101.0, 0.0], [101.1, 0.0], [101.0, 0.0]]]});
        assert_eq!(normalise(&short), Err(BoundaryError::Invalid));
    }

    #[test]
    fn other_geometries_are_invalid() {
        let line = json!({"type": "LineString", "coordinates": [[101.0, 0.0], [101.1, 0.1]]});
        let point = json!({"type": "Point", "coordinates": [101.0, 0.0]});
        for input in [
            line,
            point,
            json!({"type": "Feature", "geometry": null}),
            json!([]),
            json!("x"),
        ] {
            assert_eq!(normalise(&input), Err(BoundaryError::Invalid), "{input}");
        }
    }

    #[test]
    fn a_position_must_be_two_or_three_finite_numbers() {
        for position in [json!([101.0]), json!(["101", "0"]), json!(null)] {
            let polygon = json!({"type": "Polygon", "coordinates": [[position.clone(), [101.1, 0.0], [101.1, 0.1], position]]});
            assert_eq!(normalise(&polygon), Err(BoundaryError::Invalid));
        }
    }

    #[test]
    fn altitude_is_dropped() {
        let with_altitude = json!({"type": "Polygon", "coordinates": [[
            [101.0, 0.0, 12.5], [101.1, 0.0, 13.0], [101.1, 0.1, 14.0], [101.0, 0.0, 12.5]
        ]]});
        assert_eq!(normalise(&with_altitude).unwrap(), polygon());
    }

    #[test]
    fn coordinates_round_to_six_decimals() {
        let precise = json!({"type": "Polygon", "coordinates": [[
            [101.12345678, 0.1234564], [101.1, 0.0], [101.1, 0.1], [101.12345678, 0.1234564]
        ]]});
        let out = normalise(&precise).unwrap();
        assert_eq!(out["coordinates"][0][0], json!([101.123457, 0.123456]));
    }

    #[test]
    fn positions_outside_indonesia_are_refused() {
        let utm = json!({"type": "Polygon", "coordinates": [[
            [812345.2, 9876543.1], [812400.0, 9876543.1], [812400.0, 9876600.0], [812345.2, 9876543.1]
        ]]});
        assert_eq!(normalise(&utm), Err(BoundaryError::OutsideIndonesia));
        // Latitude first (swapped axes) is outside the box as well.
        let swapped = json!({"type": "Polygon", "coordinates": [[
            [-0.5, 101.0], [-0.5, 101.1], [-0.4, 101.1], [-0.5, 101.0]
        ]]});
        assert_eq!(normalise(&swapped), Err(BoundaryError::OutsideIndonesia));
    }

    #[test]
    fn the_box_edges_are_inside() {
        let edge = json!({"type": "Polygon", "coordinates": [[[94.0, -12.0], [142.0, -12.0], [142.0, 7.0], [94.0, -12.0]]]});
        assert!(normalise(&edge).is_ok());
    }

    fn big(positions: usize) -> Value {
        let mut ring: Vec<Value> = (0..positions - 1)
            .map(|i| {
                json!([
                    101.0 + f64::from(u32::try_from(i % 1000).unwrap()) * 1e-4,
                    0.1
                ])
            })
            .collect();
        ring.push(ring[0].clone());
        json!({"type": "Polygon", "coordinates": [ring]})
    }

    #[test]
    fn fifty_thousand_positions_are_the_limit() {
        assert!(normalise(&big(50_000)).is_ok());
        assert_eq!(normalise(&big(50_001)), Err(BoundaryError::TooComplex));
    }

    #[test]
    fn it_counts_positions() {
        let multi = json!({"type": "MultiPolygon", "coordinates": [[ring()], [ring(), ring()]]});
        assert_eq!(position_count(&multi), 12);
        assert_eq!(position_count(&polygon()), 4);
    }
}
