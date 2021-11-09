import React, { useState } from "react";
import { queryElasticity } from "../api";
import type { ElasticitySweepReport, TravelConstraints } from "../types";
import { formatCurrencyCents, formatDurationMin, formatPercent } from "../utils/formatting";

interface ElasticityCurvePanelProps {
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
}

export const ElasticityCurvePanel: React.FC<ElasticityCurvePanelProps> = ({
  originNode,
  destNode,
  constraints,
}) => {
  const [report, setReport] = useState<ElasticitySweepReport | null>(null);
  const [loading, setLoading] = useState(false);

  const runSweep = async () => {
    setLoading(true);
    try {
      const rep = await queryElasticity({
        origin_node: originNode,
        dest_node: destNode,
        base_constraints: constraints,
      });
      setReport(rep);
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="card">
      <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
        <h3 style={{ margin: 0 }}>Toll-Weight Elasticity</h3>
        <button className="primary" onClick={() => void runSweep()} disabled={loading}>
          {loading ? "Sweeping..." : "Run Sweep"}
        </button>
      </div>

      {report ? (
        <>
          <div className="metric-row" style={{ marginBottom: 6 }}>
            <span>Points: {report.points.length}</span>
            <span className="pill ok">
              Inflection:{" "}
              {report.inflection_toll_weight !== null
                ? `w=${report.inflection_toll_weight.toFixed(2)}`
                : "No flip"}
            </span>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4, maxHeight: 170, overflowY: "auto" }}>
            {report.points.map((pt) => (
              <div
                key={pt.toll_weight}
                className="metric-row"
                style={{ padding: 4, background: "#0e151f", borderRadius: 4 }}
              >
                <span>
                  w={pt.toll_weight.toFixed(2)} ({pt.primary_corridor})
                </span>
                <span>
                  {formatDurationMin(pt.p90_sec)} | {formatCurrencyCents(pt.toll_cents)} |{" "}
                  {formatPercent(pt.missed_arrival_prob)}
                </span>
              </div>
            ))}
          </div>
        </>
      ) : (
        <div className="muted">
          Sweeps toll sensitivity from 0.0 to 2.0 to identify exact bridge-crossover inflection weights.
        </div>
      )}
    </div>
  );
};
