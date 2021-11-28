use std::fmt::Write as _;

use df_core::{BoundingBox, LatLon};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_search::RouteAlternative;

/// Renders an attributed standalone SVG vector map snapshot of the road network,
/// active overlays, and candidate routes for CLI/evidence inspection.
pub fn render_route_map_svg(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    alternatives: &[RouteAlternative],
    bbox: BoundingBox,
    width: u32,
    height: u32,
) -> String {
    let w = width.max(400) as f64;
    let h = height.max(300) as f64;
    let pad = 28.0;
    let lon_span = (bbox.max_lon - bbox.min_lon).max(0.01);
    let lat_span = (bbox.max_lat - bbox.min_lat).max(0.01);

    let proj = |pt: LatLon| -> (f64, f64) {
        let nx = (pt.lon - bbox.min_lon) / lon_span;
        let ny = 1.0 - (pt.lat - bbox.min_lat) / lat_span;
        (pad + nx * (w - 2.0 * pad), pad + ny * (h - 2.0 * pad))
    };

    let mut svg = String::with_capacity(8192);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{width}\" height=\"{height}\">"
    );
    let _ = writeln!(
        svg,
        "  <rect width=\"100%\" height=\"100%\" fill=\"#0b1118\"/>"
    );

    // Draw base roads.
    for edge in &graph.edges {
        if edge.geometry.len() < 2 {
            continue;
        }
        let pts: String = edge
            .geometry
            .iter()
            .map(|p| {
                let (x, y) = proj(*p);
                format!("{x:.1},{y:.1}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        let stroke = if edge.toll_facility_id.is_some() {
            "#785c27"
        } else {
            "#243547"
        };
        let _ = writeln!(
            svg,
            "  <polyline fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\" points=\"{pts}\"/>"
        );
    }

    // Draw alternative routes in reverse order so primary is on top.
    for (idx, alt) in alternatives.iter().enumerate().rev() {
        if alt.polyline.len() < 2 {
            continue;
        }
        let pts: String = alt
            .polyline
            .iter()
            .map(|p| {
                let (x, y) = proj(*p);
                format!("{x:.1},{y:.1}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        let color = if idx == 0 { "#38bdf8" } else { "#94a3b8" };
        let width_px = if idx == 0 { "4.5" } else { "2.5" };
        let _ = writeln!(
            svg,
            "  <polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"{width_px}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" points=\"{pts}\"/>"
        );
    }

    // Draw active incident markers.
    for ov in &overlays.active_overlays {
        if let Some(edge) = graph.edges.get(ov.edge_id as usize)
            && !edge.geometry.is_empty()
        {
            let mid = edge.geometry[edge.geometry.len() / 2];
            let (cx, cy) = proj(mid);
            let fill = if ov.effect.is_closed {
                "#f43f5e"
            } else {
                "#f59e0b"
            };
            let _ = writeln!(
                svg,
                "  <circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"6\" fill=\"{fill}\" stroke=\"#0b1118\" stroke-width=\"1.5\"/>"
            );
        }
    }

    // Footer attribution & legend.
    let _ = writeln!(
        svg,
        "  <text x=\"16\" y=\"{:.1}\" fill=\"#8ea3bc\" font-family=\"monospace\" font-size=\"11\">Detour Field | Map data copyright OpenStreetMap contributors (ODbL) | WSDOT WZDx (CC0)</text>",
        h - 10.0
    );
    let _ = writeln!(svg, "</svg>");
    svg
}
