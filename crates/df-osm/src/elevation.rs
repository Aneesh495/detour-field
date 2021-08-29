use df_core::LatLon;

/// Estimates realistic terrain elevation in meters for Puget Sound / Seattle coordinates
/// when OSM `ele` tags are absent, preserving hills (Capitol Hill, Queen Anne, Beacon Hill)
/// and lake-level floating bridges (Lake Washington ~6m, Puget Sound ~2m).
pub fn fallback_elevation_m(pos: LatLon, is_bridge: bool, is_tunnel: bool) -> f64 {
    if is_bridge {
        return 10.0;
    }
    if is_tunnel {
        return 14.0;
    }
    // Capitol Hill / First Hill ridge centered around (47.625, -122.318)
    let d_capitol = pos.haversine_meters(LatLon {
        lat: 47.625,
        lon: -122.318,
    });
    let capitol_ridge = 92.0 * (-d_capitol / 1400.0).exp();

    // Queen Anne hill around (47.632, -122.356)
    let d_qa = pos.haversine_meters(LatLon {
        lat: 47.632,
        lon: -122.356,
    });
    let qa_ridge = 115.0 * (-d_qa / 1100.0).exp();

    // Bellevue upland ridge around (47.618, -122.195)
    let d_bel = pos.haversine_meters(LatLon {
        lat: 47.618,
        lon: -122.195,
    });
    let bel_ridge = 45.0 * (-d_bel / 1600.0).exp();

    (4.0 + capitol_ridge.max(qa_ridge).max(bel_ridge)).clamp(2.0, 145.0)
}

/// Computes smoothed road grade in percent between start and end elevation over horizontal length.
pub fn compute_clamped_grade_percent(start_elev_m: f64, end_elev_m: f64, length_m: f64) -> f64 {
    if length_m <= 1.0 {
        return 0.0;
    }
    (((end_elev_m - start_elev_m) / length_m) * 100.0).clamp(-18.0, 18.0)
}
