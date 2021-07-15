use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};

const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// Supported coordinate reference frames prior to normalization into WGS84 / local ENU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordFrame {
    Wgs84,
    WebMercatorMeters,
    LocalEnuMeters,
}

/// Geographic coordinate in WGS84 decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    pub fn new(lat: f64, lon: f64) -> DfResult<Self> {
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            return Err(DfError::new(
                ErrorCode::CoordinateOutOfBounds,
                format!("invalid WGS84 coordinate ({lat}, {lon})"),
            ));
        }
        Ok(Self { lat, lon })
    }

    /// Quantizes the coordinate to an approximate grid step in meters for privacy minimization.
    pub fn quantize(self, meters: f64) -> Self {
        let step = meters.max(1.0);
        let lat_deg_per_m = 1.0 / 111_320.0;
        let lon_scale = (self.lat.to_radians().cos()).abs().max(0.1);
        let lon_deg_per_m = 1.0 / (111_320.0 * lon_scale);
        let q_lat = (self.lat / (step * lat_deg_per_m)).round() * (step * lat_deg_per_m);
        let q_lon = (self.lon / (step * lon_deg_per_m)).round() * (step * lon_deg_per_m);
        Self {
            lat: q_lat.clamp(-90.0, 90.0),
            lon: q_lon.clamp(-180.0, 180.0),
        }
    }

    /// Computes spherical Haversine distance in meters.
    pub fn haversine_meters(self, other: Self) -> f64 {
        let lat1 = self.lat.to_radians();
        let lat2 = other.lat.to_radians();
        let dlat = (other.lat - self.lat).to_radians();
        let dlon = (other.lon - self.lon).to_radians();
        let a = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
        let c = 2.0 * a.sqrt().atan2((1.0 - a).max(0.0).sqrt());
        EARTH_RADIUS_M * c
    }

    /// Computes initial forward bearing in degrees [0, 360).
    pub fn bearing_deg(self, other: Self) -> f64 {
        let lat1 = self.lat.to_radians();
        let lat2 = other.lat.to_radians();
        let dlon = (other.lon - self.lon).to_radians();
        let y = dlon.sin() * lat2.cos();
        let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * dlon.cos();
        let deg = y.atan2(x).to_degrees();
        (deg + 360.0) % 360.0
    }
}

/// Signed turn angle in degrees in [-180, 180], positive for right turns, negative for left.
pub fn signed_turn_angle_deg(in_bearing: f64, out_bearing: f64) -> f64 {
    let mut diff = (out_bearing - in_bearing) % 360.0;
    if diff > 180.0 {
        diff -= 360.0;
    } else if diff < -180.0 {
        diff += 360.0;
    }
    diff
}

/// Local East-North-Up tangent plane coordinate in meters relative to a clip origin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LocalEnu {
    pub east_m: f64,
    pub north_m: f64,
    pub up_m: f64,
}

impl LocalEnu {
    pub fn distance_2d(self, other: Self) -> f64 {
        let de = self.east_m - other.east_m;
        let dn = self.north_m - other.north_m;
        (de * de + dn * dn).sqrt()
    }
}

/// Tangent-plane projector anchored at a spatial clip center.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TangentProjector {
    pub origin: LatLon,
    cos_lat0: f64,
}

impl TangentProjector {
    pub fn new(origin: LatLon) -> Self {
        Self {
            origin,
            cos_lat0: origin.lat.to_radians().cos().max(0.05),
        }
    }

    pub fn to_enu(&self, point: LatLon, elevation_m: f64) -> LocalEnu {
        let dlat = (point.lat - self.origin.lat).to_radians();
        let dlon = (point.lon - self.origin.lon).to_radians();
        LocalEnu {
            east_m: dlon * EARTH_RADIUS_M * self.cos_lat0,
            north_m: dlat * EARTH_RADIUS_M,
            up_m: elevation_m,
        }
    }

    pub fn to_latlon(&self, enu: LocalEnu) -> DfResult<LatLon> {
        let dlat = (enu.north_m / EARTH_RADIUS_M).to_degrees();
        let dlon = (enu.east_m / (EARTH_RADIUS_M * self.cos_lat0)).to_degrees();
        LatLon::new(self.origin.lat + dlat, self.origin.lon + dlon)
    }

    /// Normalizes a raw coordinate from an external feed into WGS84.
    pub fn normalize_coord(&self, frame: CoordFrame, x: f64, y: f64) -> DfResult<LatLon> {
        if !x.is_finite() || !y.is_finite() {
            return Err(DfError::new(
                ErrorCode::CoordinateOutOfBounds,
                "non-finite input coordinate",
            ));
        }
        match frame {
            CoordFrame::Wgs84 => LatLon::new(y, x),
            CoordFrame::WebMercatorMeters => {
                let r = 6_378_137.0;
                let lon = (x / r).to_degrees();
                let lat = (2.0 * (y / r).exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees();
                LatLon::new(lat, lon)
            }
            CoordFrame::LocalEnuMeters => self.to_latlon(LocalEnu {
                east_m: x,
                north_m: y,
                up_m: 0.0,
            }),
        }
    }
}

/// Axis-aligned geographic bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub min_lat: f64,
    pub min_lon: f64,
    pub max_lat: f64,
    pub max_lon: f64,
}

impl BoundingBox {
    pub fn new(min_lat: f64, min_lon: f64, max_lat: f64, max_lon: f64) -> DfResult<Self> {
        let sw = LatLon::new(min_lat, min_lon)?;
        let ne = LatLon::new(max_lat, max_lon)?;
        if sw.lat >= ne.lat || sw.lon >= ne.lon {
            return Err(DfError::new(
                ErrorCode::CoordinateOutOfBounds,
                "bounding box min must be strictly less than max",
            ));
        }
        Ok(Self {
            min_lat,
            min_lon,
            max_lat,
            max_lon,
        })
    }

    pub fn contains(&self, pt: LatLon) -> bool {
        pt.lat >= self.min_lat
            && pt.lat <= self.max_lat
            && pt.lon >= self.min_lon
            && pt.lon <= self.max_lon
    }

    pub fn center(&self) -> LatLon {
        LatLon {
            lat: (self.min_lat + self.max_lat) * 0.5,
            lon: (self.min_lon + self.max_lon) * 0.5,
        }
    }
}

/// Result of snapping a point to a directed road polyline segment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnapResult {
    pub distance_m: f64,
    pub fraction_along: f64,
    pub projected: LatLon,
    pub segment_bearing_deg: f64,
}

/// Projects `point` onto the polyline `coords` using the given tangent projector.
pub fn snap_to_polyline(
    projector: &TangentProjector,
    point: LatLon,
    coords: &[LatLon],
) -> Option<SnapResult> {
    if coords.len() < 2 {
        return None;
    }
    let p_enu = projector.to_enu(point, 0.0);
    let mut best: Option<(f64, usize, f64, LocalEnu, f64)> = None;
    let mut seg_lengths = Vec::with_capacity(coords.len() - 1);
    let mut total_len = 0.0;

    for win in coords.windows(2) {
        let len = win[0].haversine_meters(win[1]);
        seg_lengths.push(len);
        total_len += len;
    }

    let mut acc_len = 0.0;
    for (idx, win) in coords.windows(2).enumerate() {
        let a = projector.to_enu(win[0], 0.0);
        let b = projector.to_enu(win[1], 0.0);
        let vx = b.east_m - a.east_m;
        let vy = b.north_m - a.north_m;
        let len_sq = vx * vx + vy * vy;
        let t = if len_sq <= 1e-9 {
            0.0
        } else {
            (((p_enu.east_m - a.east_m) * vx + (p_enu.north_m - a.north_m) * vy) / len_sq)
                .clamp(0.0, 1.0)
        };
        let proj = LocalEnu {
            east_m: a.east_m + t * vx,
            north_m: a.north_m + t * vy,
            up_m: 0.0,
        };
        let dist = p_enu.distance_2d(proj);
        let frac = if total_len > 1e-6 {
            (acc_len + t * seg_lengths[idx]) / total_len
        } else {
            0.0
        };
        let bearing = win[0].bearing_deg(win[1]);
        match best {
            Some((best_d, ..)) if dist >= best_d => {}
            _ => best = Some((dist, idx, frac, proj, bearing)),
        }
        acc_len += seg_lengths[idx];
    }

    best.and_then(|(dist, _, frac, proj_enu, bearing)| {
        projector
            .to_latlon(proj_enu)
            .ok()
            .map(|projected| SnapResult {
                distance_m: dist,
                fraction_along: frac.clamp(0.0, 1.0),
                projected,
                segment_bearing_deg: bearing,
            })
    })
}
