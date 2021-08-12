import React from "react";
import type { BoundaryAlternationDemo, WhatIfPoint } from "../types";

interface DepartureWhatIfPanelProps {
  departureEpoch: number;
  minEpoch: number;
  maxEpoch: number;
  onChangeDeparture: (epoch: number) => void;
  sweepPoints: WhatIfPoint[];
  demo: BoundaryAlternationDemo | null;
  onRunBoundaryDemo: () => void;
}

export const DepartureWhatIfPanel: React.FC<DepartureWhatIfPanelProps> = ({
  departureEpoch,
  minEpoch,
  maxEpoch,
  onChangeDeparture,
  sweepPoints,
  demo,
  onRunBoundaryDemo,
}) => {
  const formatPacific = (epoch: number) => {
    const dt = new Date((epoch - 8 * 3600) * 1000);
    const hh = String(dt.getUTCHours()).padStart(2, "0");
    const mm = String(dt.getUTCMinutes()).padStart(2, "0");
    return `${hh}:${mm} PST`;
  };

  const maxP90 = Math.max(900, ...sweepPoints.map((p) => p.p90_sec));
  const chartW = 540;
  const chartH = 96;

  return (
    <div style={{ display: "grid", gridTemplateColumns: "1fr 1.2fr", gap: 14, alignItems: "start" }}>
      <div>
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 4 }}>
          <strong>What-If Departure Boundary Slider</strong>
          <span className="mono pill ok">{formatPacific(departureEpoch)}</span>
        </div>
        <input
          type="range"
          min={minEpoch}
          max={maxEpoch}
          step={300}
          value={departureEpoch}
          onChange={(e) => onChangeDeparture(Number(e.target.value))}
          aria-label="What-If Departure Time Slider"
        />
        <div className="metric-row muted">
          <span>{formatPacific(minEpoch)}</span>
          <span>07:00 Toll &amp; WZDX Boundary</span>
          <span>{formatPacific(maxEpoch)}</span>
        </div>

        <div className="row" style={{ marginTop: 8 }}>
          <button className="primary" onClick={onRunBoundaryDemo}>
            Run Boundary Alternation Check
          </button>
          {demo && (
            <span className="mono" style={{ fontSize: 11 }}>
              {demo.before_corridor.find((c) => c.includes("520") || c.includes("90")) ?? demo.before_chosen_route_id}
              {" -> "}
              {demo.after_corridor.find((c) => c.includes("520") || c.includes("90")) ?? demo.after_chosen_route_id}
              {" | "}Closure safe: {String(demo.closure_never_traversed)}
            </span>
          )}
        </div>
      </div>

      <div>
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 4 }}>
          <span className="muted" style={{ fontSize: 11 }}>
            Departure Sweep (P50 / P90 &amp; Rational Corridor Switch)
          </span>
          <span className="mono" style={{ fontSize: 11 }}>
            Cyan: SR-520 | Amber: I-90
          </span>
        </div>
        {sweepPoints.length > 1 ? (
          <svg
            viewBox={`0 0 ${chartW} ${chartH}`}
            style={{ width: "100%", height: 96, background: "#0b1017", borderRadius: 6, border: "1px solid #253447" }}
          >
            {sweepPoints.map((pt, idx) => {
              const x = 14 + (idx / Math.max(1, sweepPoints.length - 1)) * (chartW - 28);
              const yP90 = chartH - 14 - (pt.p90_sec / maxP90) * (chartH - 28);
              const yP50 = chartH - 14 - (pt.p50_sec / maxP90) * (chartH - 28);
              const isI90 = pt.primary_corridor.includes("I-90");
              const color = isI90 ? "#f59e0b" : "#38bdf8";
              const isCurrent = Math.abs(pt.departure_epoch - departureEpoch) < 180;
              return (
                <g key={pt.departure_epoch}>
                  <line x1={x} y1={yP90} x2={x} y2={yP50} stroke={color} strokeWidth={3} opacity={0.65} />
                  <circle cx={x} cy={yP50} r={isCurrent ? 5 : 3} fill={color} stroke={isCurrent ? "#fff" : "none"} />
                  {idx % 3 === 0 && (
                    <text x={x - 12} y={chartH - 3} fill="#8ea3bc" fontSize="8">
                      {pt.local_hhmm}
                    </text>
                  )}
                </g>
              );
            })}
          </svg>
        ) : (
          <div className="muted">Sweep loading...</div>
        )}
      </div>
    </div>
  );
};
