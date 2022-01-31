import React, { useState } from "react";
import { fetchJunctionAudit } from "../api";
import type { NetworkJunctionSummary } from "../types";

export const JunctionSweptPathPanel: React.FC = () => {
  const [heavyMode, setHeavyMode] = useState(false);
  const [summary, setSummary] = useState<NetworkJunctionSummary | null>(null);
  const [loading, setLoading] = useState(false);

  const runCheck = async (heavy: boolean) => {
    setLoading(true);
    try {
      const res = await fetchJunctionAudit({ heavy_vehicle: heavy });
      setSummary(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Junction Geometry & Swept-Path Audit</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Curb turning radius, sharp-deflection warnings & ADA staging nodes
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void runCheck(heavyMode)}
        >
          {loading ? "Auditing..." : "Audit Junctions"}
        </button>
      </div>

      <label className="row muted" style={{ marginTop: 6, fontSize: 11 }}>
        <input
          type="checkbox"
          checked={heavyMode}
          onChange={(e) => {
            setHeavyMode(e.target.checked);
            void runCheck(e.target.checked);
          }}
        />
        Evaluate Freight Box Truck (10.5m minimum curb fillet radius)
      </label>

      {summary && (
        <div className="kpi-grid" style={{ marginTop: 8 }}>
          <div className="kpi-box">
            <div className="kpi-label">Junctions Checked</div>
            <div className="kpi-val">{summary.evaluated_junctions}</div>
          </div>
          <div className="kpi-box">
            <div className="kpi-label">Mean Curb Radius</div>
            <div className="kpi-val">{summary.mean_curb_radius_m.toFixed(1)} m</div>
          </div>
          <div className="kpi-box">
            <div className="kpi-label">Signalized / ADA Ready</div>
            <div className="kpi-val">
              {summary.signalized_junctions} / {summary.ada_ready_junctions}
            </div>
          </div>
          <div className="kpi-box">
            <div className="kpi-label">Geometry Warnings</div>
            <div className="kpi-val">{summary.sharp_geometry_warnings}</div>
          </div>
        </div>
      )}
    </section>
  );
};
