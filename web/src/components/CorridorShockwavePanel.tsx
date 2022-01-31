import React, { useState } from "react";
import { runCtmSimulation } from "../api";
import type { CtmSimulationSummary } from "../types";
import { buildAreaUnderCurve, buildPolylinePath, defaultChartViewport } from "../utils/chartGeometry";

export const CorridorShockwavePanel: React.FC = () => {
  const [demandVph, setDemandVph] = useState(3200);
  const [capFactor, setCapFactor] = useState(0.45);
  const [incSteps, setIncSteps] = useState(10);
  const [summary, setSummary] = useState<CtmSimulationSummary | null>(null);
  const [loading, setLoading] = useState(false);

  const simulate = async () => {
    setLoading(true);
    try {
      const res = await runCtmSimulation({
        inflow_demand_vph: demandVph,
        incident_capacity_factor: capFactor,
        incident_steps: incSteps,
      });
      setSummary(res);
    } finally {
      setLoading(false);
    }
  };

  const vp = defaultChartViewport(320, 145);
  const pts: [number, number][] = summary
    ? summary.step_travel_times_sec.map((v, i) => [i, v])
    : [];
  const maxT = pts.length > 0 ? Math.max(...pts.map((p) => p[1]), 220) : 300;
  const minT = pts.length > 0 ? Math.min(...pts.map((p) => p[1]), 120) : 100;
  const linePath = pts.length > 0 ? buildPolylinePath(pts, [0, pts.length - 1], [minT, maxT], vp) : "";
  const areaPath = pts.length > 0 ? buildAreaUnderCurve(pts, [0, pts.length - 1], [minT, maxT], vp) : "";

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Kinematic Wave Shockwave Simulator</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Daganzo Cell Transmission Model on SR 520 floating bridge bottleneck
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void simulate()}
        >
          {loading ? "Simulating..." : "Run CTM Wave"}
        </button>
      </div>

      <div className="grid-2" style={{ marginTop: 8 }}>
        <label className="muted" style={{ fontSize: 11 }}>
          Demand: {demandVph} veh/hr
          <input
            type="range"
            min={1200}
            max={4400}
            step={100}
            value={demandVph}
            onChange={(e) => setDemandVph(Number(e.target.value))}
          />
        </label>
        <label className="muted" style={{ fontSize: 11 }}>
          Incident Capacity: {(capFactor * 100).toFixed(0)}%
          <input
            type="range"
            min={0.2}
            max={0.95}
            step={0.05}
            value={capFactor}
            onChange={(e) => setCapFactor(Number(e.target.value))}
          />
        </label>
      </div>
      <div style={{ marginTop: 4 }}>
        <label className="muted" style={{ fontSize: 11 }}>
          Closure Duration: {(incSteps * 0.5).toFixed(1)} min
          <input
            type="range"
            min={2}
            max={20}
            step={1}
            value={incSteps}
            onChange={(e) => setIncSteps(Number(e.target.value))}
          />
        </label>
      </div>

      {summary && (
        <div style={{ marginTop: 8 }}>
          <div className="kpi-grid">
            <div className="kpi-box">
              <div className="kpi-label">T0 -&gt; Peak Traversal</div>
              <div className="kpi-val">
                {(summary.corridor_traversal_sec_t0 / 60).toFixed(1)}m -&gt; {(summary.corridor_traversal_sec_peak / 60).toFixed(1)}m
              </div>
            </div>
            <div className="kpi-box">
              <div className="kpi-label">Peak Queue Vehicles</div>
              <div className="kpi-val">{Math.round(summary.peak_total_queue_vehicles)} veh</div>
            </div>
          </div>

          <svg
            viewBox={`0 0 ${vp.width} ${vp.height}`}
            style={{
              width: "100%",
              height: 145,
              marginTop: 8,
              background: "#0d1520",
              borderRadius: 6,
              border: "1px solid var(--border)",
            }}
          >
            <path d={areaPath} fill="rgba(245, 158, 11, 0.16)" />
            <path d={linePath} stroke="#f59e0b" fill="none" strokeWidth={2} />
            <text x={42} y={24} fill="#fcd34d" fontSize="10">
              Corridor delay shockwave (s) across {summary.ticks_simulated} x {summary.dt_sec}s ticks
            </text>
          </svg>
        </div>
      )}
    </section>
  );
};
