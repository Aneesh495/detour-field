import React, { useState } from "react";
import type { MultiStopResponse, RegionalLandmark, TravelConstraints } from "../types";
import { queryWaypoints } from "../api";
import { formatCurrencyCents, formatDistanceKm, formatDurationMin, formatEnergyKwh } from "../utils/formatting";

interface WaypointPlannerPanelProps {
  landmarks: RegionalLandmark[];
  originNode: number;
  destNode: number;
  constraints: TravelConstraints;
  onWaypointsChange: (waypointNodes: number[]) => void;
}

export const WaypointPlannerPanel: React.FC<WaypointPlannerPanelProps> = ({
  landmarks,
  originNode,
  destNode,
  constraints,
  onWaypointsChange,
}) => {
  const [middleNodes, setMiddleNodes] = useState<number[]>([]);
  const [result, setResult] = useState<MultiStopResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const addStop = (nodeId: number) => {
    if (middleNodes.includes(nodeId) || nodeId === originNode || nodeId === destNode) return;
    const next = [...middleNodes, nodeId];
    setMiddleNodes(next);
    onWaypointsChange(next);
  };

  const removeStop = (idx: number) => {
    const next = middleNodes.filter((_, i) => i !== idx);
    setMiddleNodes(next);
    onWaypointsChange(next);
  };

  const runPlan = async () => {
    setLoading(true);
    setError(null);
    try {
      const stops = [originNode, ...middleNodes, destNode];
      const res = await queryWaypoints({ stops, constraints });
      setResult(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  const labelFor = (nid: number) => landmarks.find((l) => l.node_id === nid)?.label ?? `Node ${nid}`;

  return (
    <div className="card">
      <h3>Multi-Stop Waypoint Planner</h3>
      <div className="muted" style={{ fontSize: 11, marginBottom: 6 }}>
        Origin: {labelFor(originNode)} {" -> "} Dest: {labelFor(destNode)}
      </div>

      <div className="row" style={{ marginBottom: 8 }}>
        <select
          defaultValue=""
          onChange={(e) => {
            if (e.target.value !== "") {
              addStop(Number(e.target.value));
              e.target.value = "";
            }
          }}
        >
          <option value="">+ Add intermediate stop...</option>
          {landmarks
            .filter((l) => l.node_id !== originNode && l.node_id !== destNode)
            .map((lm) => (
              <option key={lm.id} value={lm.node_id}>
                {lm.label}
              </option>
            ))}
        </select>
        <button className="primary" onClick={() => void runPlan()} disabled={loading}>
          {loading ? "Solving..." : "Solve Legs"}
        </button>
      </div>

      {middleNodes.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4, marginBottom: 8 }}>
          {middleNodes.map((nid, idx) => (
            <div key={nid} className="row" style={{ justifyContent: "space-between" }}>
              <span className="mono">
                Stop {idx + 1}: {labelFor(nid)}
              </span>
              <button onClick={() => removeStop(idx)}>Remove</button>
            </div>
          ))}
        </div>
      )}

      {error && <div className="error-banner">{error}</div>}

      {result && (
        <div style={{ marginTop: 8 }}>
          <div className="metric-row">
            <span>Total P90: {formatDurationMin(result.multi_leg.total_p90_sec)}</span>
            <span>Toll: {formatCurrencyCents(result.multi_leg.total_toll_cents)}</span>
          </div>
          <div className="metric-row muted">
            <span>Distance: {formatDistanceKm(result.multi_leg.total_distance_m)}</span>
            <span>Energy: {formatEnergyKwh(result.multi_leg.total_energy_wh)}</span>
          </div>
          <div style={{ marginTop: 6, fontSize: 11 }}>
            <div className="muted">Leg Breakdown ({result.multi_leg.legs.length} legs):</div>
            {result.multi_leg.legs.map((leg, i) => (
              <div key={i} className="mono">
                Leg {i + 1}: {leg.alternatives[0]?.road_summary.slice(0, 3).join(" -> ")} (
                {formatDurationMin(leg.alternatives[0]?.distribution.p50_sec ?? 0)})
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
