import React, { useState } from "react";
import { queryIsochrone } from "../api";
import type { IsochroneResult, TravelConstraints } from "../types";
import { formatDurationMin } from "../utils/formatting";

interface IsochroneOverlayPanelProps {
  originNode: number;
  constraints: TravelConstraints;
  onIsochroneComputed: (iso: IsochroneResult | null) => void;
}

export const IsochroneOverlayPanel: React.FC<IsochroneOverlayPanelProps> = ({
  originNode,
  constraints,
  onIsochroneComputed,
}) => {
  const [budgetMin, setBudgetMin] = useState(20);
  const [iso, setIso] = useState<IsochroneResult | null>(null);
  const [loading, setLoading] = useState(false);

  const compute = async () => {
    setLoading(true);
    try {
      const res = await queryIsochrone({
        origin_node: originNode,
        max_budget_sec: budgetMin * 60,
        band_step_sec: 300,
        constraints,
      });
      setIso(res);
      onIsochroneComputed(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="card">
      <div className="row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
        <h3 style={{ margin: 0 }}>P90 Reachability Isochrone</h3>
        {iso && (
          <button
            onClick={() => {
              setIso(null);
              onIsochroneComputed(null);
            }}
          >
            Clear
          </button>
        )}
      </div>

      <label>Time Budget ({budgetMin} min at P90 arrival)</label>
      <input
        type="range"
        min={5}
        max={45}
        step={5}
        value={budgetMin}
        onChange={(e) => setBudgetMin(Number(e.target.value))}
      />

      <div className="row" style={{ marginTop: 8, justifyContent: "space-between" }}>
        <button className="primary" onClick={() => void compute()} disabled={loading}>
          {loading ? "Computing..." : "Render Isochrone"}
        </button>
        {iso && <span className="mono muted">{iso.reachable_edges.length} edges reachable</span>}
      </div>

      {iso && iso.reachable_edges.length > 0 && (
        <div style={{ marginTop: 8, maxHeight: 140, overflowY: "auto", fontSize: 11 }}>
          {iso.reachable_edges.slice(0, 8).map((re) => (
            <div key={re.edge_id} className="metric-row">
              <span>{re.edge_name}</span>
              <span className="mono">
                P50 {formatDurationMin(re.p50_arrival_sec)} / P90 {formatDurationMin(re.p90_arrival_sec)}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
