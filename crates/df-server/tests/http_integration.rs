use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use df_core::EngineConfig;
use df_server::{AppState, build_router};
use df_sim::build_seattle_region_pack;

async fn spawn_test_server() -> String {
    let pack = build_seattle_region_pack(None, None, 1_768_488_900).unwrap();
    let cfg = EngineConfig::default();
    let state = AppState::new(pack, cfg, None).unwrap();
    let app = build_router(Arc::clone(&state));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("{}:{}", addr.ip(), addr.port())
}

async fn send_http(addr: &str, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let req = if let Some(b) = body {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
            b.len()
        )
    } else {
        format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
    };
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, payload) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status_line = head.lines().next().unwrap_or("");
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);
    (code, payload.to_string())
}

#[tokio::test]
async fn live_http_server_routes_alternation_and_enforces_policy_rejections() {
    let addr = spawn_test_server().await;

    let (code, body) = send_http(&addr, "GET", "/api/v1/health", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("detour-field") || body.contains("ok"));

    let (code, body) = send_http(&addr, "GET", "/api/v1/region", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("SR 520"));

    let (code, body) = send_http(&addr, "GET", "/api/v1/demo/alternation", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("closure_never_traversed"));

    let (code, body) = send_http(&addr, "GET", "/api/v1/presets", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("boundary-alternation") || body.contains("preset_id"));

    let route_req = r#"{
      "origin_node": 0,
      "dest_node": 3,
      "constraints": {
        "departure_epoch": 1768488900,
        "desired_arrival_epoch": 1768490000,
        "max_toll_cents": 1500,
        "avoid_ferries": false,
        "avoid_unpaved": true,
        "time_weight": 1.0,
        "toll_weight": 0.35,
        "risk_weight": 1.8,
        "energy_weight": 0.05,
        "risk_quantile": 0.90,
        "enable_non_fifo_waiting": true,
        "max_wait_sec": 900,
        "vehicle": {
          "id": "ev",
          "class": "passenger2_axle",
          "drivetrain": "battery_ev",
          "height_m": 1.55,
          "width_m": 1.9,
          "weight_tons": 2.1,
          "mass_kg": 1950.0,
          "drag_area_m2": 0.68,
          "rolling_coeff": 0.011,
          "powertrain_efficiency": 0.88,
          "regen_efficiency": 0.62,
          "has_toll_transponder": true,
          "has_hov_eligibility": false,
          "carries_hazmat": false,
          "wheelchair_accessible_required": false,
          "max_grade_percent": 20.0
        }
      }
    }"#;
    let (code, body) = send_http(&addr, "POST", "/api/v1/route", Some(route_req)).await;
    assert_eq!(code, 200, "route response: {body}");
    assert!(body.contains("alternatives"));

    let (code, body) = send_http(
        &addr,
        "POST",
        "/api/v1/accessibility/audit",
        Some(route_req),
    )
    .await;
    assert_eq!(code, 200, "a11y response: {body}");
    assert!(body.contains("compliant_for_vehicle"));

    let (code, body) = send_http(&addr, "POST", "/api/v1/explain/factors", Some(route_req)).await;
    assert_eq!(code, 200, "explain response: {body}");

    let (code, body) = send_http(&addr, "POST", "/api/v1/export/geojson", Some(route_req)).await;
    assert_eq!(code, 200, "geojson response: {body}");
    assert!(body.contains("FeatureCollection"));

    let res_req = r#"{"origin_node":0,"dest_node":3,"eval_epoch":1768488900}"#;
    let (code, body) = send_http(&addr, "POST", "/api/v1/resilience/matrix", Some(res_req)).await;
    assert_eq!(code, 200, "resilience response: {body}");
    assert!(body.contains("SR 520 Full Closure"));

    // Reject enforcement speed-trap attribute cleanly with HTTP 422!
    let enf_payload = r#"{
      "source_id": "wsdot-wzdx",
      "eval_epoch": 1768488900,
      "wzdx_geojson": {
        "type": "FeatureCollection",
        "features": [{
          "id": "bad-enf",
          "properties": { "police_location": "I-5 North" },
          "geometry": { "type": "Point", "coordinates": [-122.33, 47.62] }
        }]
      }
    }"#;
    let (code, body) = send_http(&addr, "POST", "/api/v1/overlays/ingest", Some(enf_payload)).await;
    assert_eq!(
        code, 422,
        "expected 422 policy rejection, got {code}: {body}"
    );
    assert!(body.contains("policy_rejected_enforcement"));

    // Test privacy GPS buffer write & purge
    let gps_req = r#"{"lat":47.6205,"lon":-122.3301,"epoch_sec":1768488900,"speed_mps":15.0,"heading_deg":90.0}"#;
    let (code, _) = send_http(&addr, "POST", "/api/v1/privacy/gps", Some(gps_req)).await;
    assert_eq!(code, 200);
    let (code, body) = send_http(&addr, "POST", "/api/v1/privacy/purge", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("gps_ring_len_after"));

    let (code, body) = send_http(&addr, "GET", "/api/v1/corridors/los", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("corridor_name"));

    let (code, body) = send_http(&addr, "GET", "/api/v1/diagnostics/benchmark", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("warm_cache_speedup"));

    let (code, body) = send_http(&addr, "GET", "/api/v1/audit/attestation", None).await;
    assert_eq!(code, 200);
    assert!(body.contains("attestation_sha256"));

    let ctm_req =
        r#"{"inflow_demand_vph":3200,"incident_capacity_factor":0.45,"incident_steps":8}"#;
    let (code, body) = send_http(&addr, "POST", "/api/v1/sim/ctm", Some(ctm_req)).await;
    assert_eq!(code, 200);
    assert!(body.contains("peak_total_queue_vehicles"));

    let (code, body) = send_http(&addr, "POST", "/api/v1/route/diversity", Some(route_req)).await;
    assert_eq!(code, 200);
    assert!(body.contains("mean_edge_jaccard"));
}
