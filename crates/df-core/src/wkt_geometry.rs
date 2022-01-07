use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};
use crate::geo::LatLon;

/// Parsed Well-Known Text (WKT) geometric primitive in WGS84 coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WktGeometry {
    Point(LatLon),
    LineString(Vec<LatLon>),
    Polygon {
        exterior: Vec<LatLon>,
        holes: Vec<Vec<LatLon>>,
    },
    MultiLineString(Vec<Vec<LatLon>>),
}

fn parse_coord_tuple(raw: &str) -> DfResult<LatLon> {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            format!("WKT coordinate '{raw}' requires lon lat"),
        ));
    }
    let lon: f64 = parts[0].parse().map_err(|_| {
        DfError::new(
            ErrorCode::CoordinateOutOfBounds,
            format!("invalid WKT longitude '{}'", parts[0]),
        )
    })?;
    let lat: f64 = parts[1].parse().map_err(|_| {
        DfError::new(
            ErrorCode::CoordinateOutOfBounds,
            format!("invalid WKT latitude '{}'", parts[1]),
        )
    })?;
    LatLon::new(lat, lon)
}

fn parse_coord_sequence(inner: &str) -> DfResult<Vec<LatLon>> {
    let mut pts = Vec::new();
    for item in inner.split(',') {
        let t = item.trim();
        if !t.is_empty() {
            pts.push(parse_coord_tuple(t)?);
        }
    }
    if pts.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "empty coordinate sequence in WKT geometry",
        ));
    }
    Ok(pts)
}

fn split_top_level_groups(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;

    for (idx, ch) in body.char_indices() {
        match ch {
            '(' => {
                if depth == 0 {
                    start = Some(idx + 1);
                }
                depth += 1;
            }
            ')' => {
                depth -= 1;
                if depth == 0
                    && let Some(s) = start.take()
                {
                    out.push(&body[s..idx]);
                }
            }
            _ => {}
        }
    }
    out
}

impl WktGeometry {
    /// Parses standard OGC WKT (`POINT`, `LINESTRING`, `POLYGON`, `MULTILINESTRING`),
    /// stripping optional `Z` / `M` modifiers cleanly.
    pub fn parse(wkt: &str) -> DfResult<Self> {
        let trimmed = wkt.trim();
        let open_paren = trimmed.find('(').ok_or_else(|| {
            DfError::new(
                ErrorCode::InvalidInput,
                "WKT geometry missing '(' delimiter",
            )
        })?;
        if !trimmed.ends_with(')') {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "WKT geometry missing trailing ')'",
            ));
        }

        let raw_head = trimmed[..open_paren].trim().to_ascii_uppercase();
        let kind_name = raw_head
            .trim_end_matches(" ZM")
            .trim_end_matches(" Z")
            .trim_end_matches(" M")
            .trim();
        let body = &trimmed[(open_paren + 1)..(trimmed.len() - 1)].trim();

        match kind_name {
            "POINT" => Ok(Self::Point(parse_coord_tuple(body)?)),
            "LINESTRING" => {
                let pts = parse_coord_sequence(body)?;
                if pts.len() < 2 {
                    return Err(DfError::new(
                        ErrorCode::InvalidInput,
                        "WKT LINESTRING requires at least 2 points",
                    ));
                }
                Ok(Self::LineString(pts))
            }
            "POLYGON" => {
                let groups = split_top_level_groups(body);
                if groups.is_empty() {
                    return Err(DfError::new(
                        ErrorCode::InvalidInput,
                        "WKT POLYGON requires an exterior ring",
                    ));
                }
                let exterior = parse_coord_sequence(groups[0])?;
                let mut holes = Vec::with_capacity(groups.len() - 1);
                for g in &groups[1..] {
                    holes.push(parse_coord_sequence(g)?);
                }
                Ok(Self::Polygon { exterior, holes })
            }
            "MULTILINESTRING" => {
                let groups = split_top_level_groups(body);
                if groups.is_empty() {
                    return Err(DfError::new(
                        ErrorCode::InvalidInput,
                        "WKT MULTILINESTRING requires at least one line",
                    ));
                }
                let mut lines = Vec::with_capacity(groups.len());
                for g in groups {
                    lines.push(parse_coord_sequence(g)?);
                }
                Ok(Self::MultiLineString(lines))
            }
            other => Err(DfError::new(
                ErrorCode::UnsupportedVersion,
                format!("unsupported WKT geometry type '{other}'"),
            )),
        }
    }

    /// Formats this geometry into canonical OGC Well-Known Text with 6-decimal precision.
    pub fn to_wkt(&self) -> String {
        fn fmt_seq(pts: &[LatLon]) -> String {
            pts.iter()
                .map(|p| format!("{:.6} {:.6}", p.lon, p.lat))
                .collect::<Vec<_>>()
                .join(", ")
        }
        match self {
            Self::Point(p) => format!("POINT({:.6} {:.6})", p.lon, p.lat),
            Self::LineString(pts) => format!("LINESTRING({})", fmt_seq(pts)),
            Self::Polygon { exterior, holes } => {
                let mut rings = vec![format!("({})", fmt_seq(exterior))];
                for h in holes {
                    rings.push(format!("({})", fmt_seq(h)));
                }
                format!("POLYGON({})", rings.join(", "))
            }
            Self::MultiLineString(lines) => {
                let formatted: Vec<String> =
                    lines.iter().map(|l| format!("({})", fmt_seq(l))).collect();
                format!("MULTILINESTRING({})", formatted.join(", "))
            }
        }
    }
}
