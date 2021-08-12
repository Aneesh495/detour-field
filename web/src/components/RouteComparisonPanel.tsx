import React from "react";
import type { NavCueBundle, RouteAlternative } from "../types";

interface RouteComparisonPanelProps {
  alternatives: RouteAlternative[];
  baseline: RouteAlternative | null;
  selectedRouteId: string | null;
  onSelectRoute: (routeId: string) => void;
  navCues: NavCueBundle | null;
}

export const RouteComparisonPanel: React.FC<RouteComparisonPanelProps> = ({
  alternatives,
  baseline,
  selectedRouteId,
  onSelectRoute,
  navCues,
}) => {
  const maxRefSec = Math.max(
    1200,
    ...alternatives.map((a) => a.distribution.p95_sec),
    baseline?.distribution.p95_sec ?? 0
  );

  const selected =
    alternatives.find((a) => a.route_id === selectedRouteId) ?? alternatives[0] ?? null;

  return (
    <>
      <div className="card">
        <h3>Route Alternatives ({alternatives.length})</h3>
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          {alternatives.map((alt) => {
            const isSel = selected?.route_id === alt.route_id;
            const leftPct = (alt.distribution.p10_sec / maxRefSec) * 100;
            const widthPct = Math.max(
              4,
              ((alt.distribution.p90_sec - alt.distribution.p10_sec) / maxRefSec) * 100
            );
            const riskPct = Math.round(alt.distribution.missed_arrival_prob * 100);
            return (
              <div
                key={alt.route_id}
                className={`route-card ${isSel ? "selected" : ""}`}
                onClick={() => onSelectRoute(alt.route_id)}
              >
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <strong>{alt.label}</strong>
                  <span className={`pill ${riskPct > 25 ? "danger" : riskPct > 10 ? "warn" : "ok"}`}>
                    Risk {riskPct}%
                  </span>
                </div>
                <div className="metric-row">
                  <span>
                    {(alt.distribution.p50_sec / 60).toFixed(1)} min (P10-P90:{" "}
                    {(alt.distribution.p10_sec / 60).toFixed(1)}-
                    {(alt.distribution.p90_sec / 60).toFixed(1)})
                  </span>
                  <span>${(alt.total_toll_cents / 100).toFixed(2)} toll</span>
                </div>
                <div className="range-bar">
                  <div
                    className="range-fill"
                    style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
                  />
                </div>
                <div className="metric-row muted">
                  <span>{(alt.distance_m / 1000).toFixed(1)} km</span>
                  <span>{(alt.total_energy_wh / 1000).toFixed(2)} kWh</span>
                  <span>wait {alt.total_wait_sec}s</span>
                </div>
                <div style={{ fontSize: 11, color: "#cbd5e1", marginTop: 6 }}>{alt.explanation}</div>
              </div>
            );
          })}
        </div>

        {baseline && (
          <div style={{ marginTop: 10, paddingTop: 8, borderTop: "1px solid #253447", fontSize: 11 }}>
            <div className="muted">Point-Estimate Baseline (No Tail Risk):</div>
            <div className="mono">
              {baseline.road_summary.slice(0, 3).join(" -> ")} | P90{" "}
              {(baseline.distribution.p90_sec / 60).toFixed(1)} min | Miss risk{" "}
              {(baseline.distribution.missed_arrival_prob * 100).toFixed(0)}%
            </div>
          </div>
        )}
      </div>

      {selected && (
        <div className="card">
          <h3>Toll &amp; Incident Evidence</h3>
          {selected.toll_breakdown.length === 0 ? (
            <div className="muted">No tolls on selected route ($0.00).</div>
          ) : (
            selected.toll_breakdown.map((t) => (
              <div key={`${t.edge_id}-${t.facility_id}`} style={{ marginBottom: 6 }}>
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <strong>{t.facility_name}</strong>
                  <span className="mono">${(t.amount_cents / 100).toFixed(2)}</span>
                </div>
                <div className="muted" style={{ fontSize: 11 }}>
                  {t.source_reference}
                </div>
              </div>
            ))
          )}
          {selected.incidents.length > 0 && (
            <div style={{ marginTop: 8 }}>
              <div className="muted" style={{ fontSize: 11, marginBottom: 4 }}>
                Verified Public Incidents on Corridor:
              </div>
              {selected.incidents.map((inc) => (
                <div key={inc.event_id} style={{ fontSize: 11, marginBottom: 4, color: "#fcd34d" }}>
                  {inc.title} ({inc.publisher}, conf {Math.round(inc.confidence * 100)}%)
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {navCues && (
        <div className="card">
          <h3>
            Turn Cues {navCues.high_speed_hud_mode ? "(High-Speed Filtered)" : `(${navCues.cues.length})`}
          </h3>
          {navCues.cues.map((c) => (
            <div key={c.step_index} className="metric-row" style={{ padding: "3px 0" }}>
              <span>
                {c.step_index}. {c.maneuver}
              </span>
              <span className="muted">{Math.round(c.distance_m)}m</span>
            </div>
          ))}
        </div>
      )}
    </>
  );
};
