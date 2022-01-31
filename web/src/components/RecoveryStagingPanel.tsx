import React, { useState } from "react";
import { fetchRecoveryStaging } from "../api";
import type { DiversionStagingPlan, LatLon, TravelConstraints } from "../types";
import { formatDurationMin } from "../utils/formatting";

interface RecoveryStagingPanelProps {
  destNode: number;
  constraints: TravelConstraints;
  currentPos: LatLon | null;
}

export const RecoveryStagingPanel: React.FC<RecoveryStagingPanelProps> = ({
  destNode,
  constraints,
  currentPos,
}) => {
  const [plan, setPlan] = useState<DiversionStagingPlan | null>(null);
  const [loading, setLoading] = useState(false);

  const probeStaging = async () => {
    setLoading(true);
    try {
      const p = currentPos ?? { lat: 47.6245, lon: -122.318 };
      const res = await fetchRecoveryStaging({
        lat: p.lat,
        lon: p.lon,
        dest_node: destNode,
        constraints,
        max_refuges: 4,
      });
      setPlan(res);
    } finally {
      setLoading(false);
    }
  };

  return (
    <section className="card">
      <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <div>
          <h3 style={{ margin: 0 }}>Safe-Harbor Diversion Staging</h3>
          <div className="muted" style={{ fontSize: 11 }}>
            Nearest verified waiting refuges & legal recovery routing on sudden closures
          </div>
        </div>
        <button
          className="btn-secondary"
          type="button"
          disabled={loading}
          onClick={() => void probeStaging()}
        >
          {loading ? "Locating..." : "Find Staging"}
        </button>
      </div>

      {plan && (
        <div style={{ marginTop: 8, display: "grid", gap: 6 }}>
          {plan.best_recovery && (
            <div className="subcard" style={{ borderColor: "#10b981" }}>
              <div className="row" style={{ justifyContent: "space-between", fontSize: 11 }}>
                <strong>Recommended Node #{plan.best_recovery.staging_node_id}</strong>
                <span className="pill ok">
                  {Math.round(plan.best_recovery.distance_from_driver_m)}m away
                </span>
              </div>
              {plan.best_recovery.recovery_route && (
                <div className="muted" style={{ fontSize: 11, marginTop: 2 }}>
                  Recovery ETA: {formatDurationMin(plan.best_recovery.recovery_route.distribution.p50_sec)} via {plan.best_recovery.recovery_route.label}
                </div>
              )}
            </div>
          )}

          {plan.options.map((opt) => (
            <div key={opt.staging_node_id} className="metric-row muted">
              <span>Refuge Node #{opt.staging_node_id} ({Math.round(opt.distance_from_driver_m)}m)</span>
              <span>
                {opt.legal_recovery_found && opt.recovery_route
                  ? `${formatDurationMin(opt.recovery_route.distribution.p50_sec)}`
                  : "No legal exit"}
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
};
