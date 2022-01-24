use std::collections::HashMap;

use df_core::{BoundingBox, DfError, DfResult, ErrorCode, TimeZoneRule};
use df_osm::{OsmRawNode, OsmRawWay, ParsedOsmBundle, RoadGraph, SpatialClip};

/// Generates a configurable rectangular bidirectional arterial grid network inside the Puget Sound domain
/// for scaling benchmarks, oracle cross-checks, and stress-testing turn/lane topologies.
pub fn build_synthetic_grid_graph(
    rows: usize,
    cols: usize,
    step_lat_deg: f64,
    step_lon_deg: f64,
) -> DfResult<RoadGraph> {
    if !(2..=24).contains(&rows) || !(2..=24).contains(&cols) {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "synthetic grid rows/cols must be in 2..=24",
        ));
    }

    let base_lat = 47.550;
    let base_lon = -122.360;
    let mut nodes = Vec::with_capacity(rows * cols);
    let mut ways = Vec::new();

    for r in 0..rows {
        for c in 0..cols {
            let nid = (r * cols + c + 1) as i64;
            let mut tags = HashMap::new();
            if (r + c) % 2 == 0 {
                tags.insert("highway".to_string(), "traffic_signals".to_string());
            }
            nodes.push(OsmRawNode {
                id: nid,
                lat: base_lat + (r as f64) * step_lat_deg,
                lon: base_lon + (c as f64) * step_lon_deg,
                elevation_m: Some(15.0 + ((r * 3 + c * 5) % 40) as f64),
                tags,
            });
        }
    }

    let mut way_id = 1_000_i64;
    for r in 0..rows {
        for c in 0..cols {
            let cur = (r * cols + c + 1) as i64;
            if c + 1 < cols {
                let right = (r * cols + (c + 1) + 1) as i64;
                let mut tags = HashMap::new();
                tags.insert(
                    "highway".to_string(),
                    if r == 0 || r == rows - 1 {
                        "primary".to_string()
                    } else {
                        "secondary".to_string()
                    },
                );
                tags.insert("name".to_string(), format!("Grid EW Ave {r}"));
                tags.insert(
                    "maxspeed".to_string(),
                    if r == 0 { "45 mph" } else { "35 mph" }.to_string(),
                );
                ways.push(OsmRawWay {
                    id: way_id,
                    nodes: vec![cur, right],
                    tags,
                });
                way_id += 1;
            }
            if r + 1 < rows {
                let up = ((r + 1) * cols + c + 1) as i64;
                let mut tags = HashMap::new();
                tags.insert(
                    "highway".to_string(),
                    if c == 0 || c == cols - 1 {
                        "primary".to_string()
                    } else {
                        "tertiary".to_string()
                    },
                );
                tags.insert("name".to_string(), format!("Grid NS St {c}"));
                tags.insert("maxspeed".to_string(), "30 mph".to_string());
                ways.push(OsmRawWay {
                    id: way_id,
                    nodes: vec![cur, up],
                    tags,
                });
                way_id += 1;
            }
        }
    }

    let max_lat = base_lat + (rows as f64) * step_lat_deg + 0.01;
    let max_lon = base_lon + (cols as f64) * step_lon_deg + 0.01;
    let bbox = BoundingBox::new(base_lat - 0.01, base_lon - 0.01, max_lat, max_lon)?;
    let bundle = ParsedOsmBundle {
        nodes,
        ways,
        relations: Vec::new(),
    };
    let clip = SpatialClip::build(
        format!("synth-grid-{rows}x{cols}"),
        format!("Synthetic Grid {rows}x{cols}"),
        "2026-12-30",
        bbox,
        bundle,
    )?;
    RoadGraph::compile(&clip, TimeZoneRule::UsPacific, Vec::new(), Vec::new())
}
